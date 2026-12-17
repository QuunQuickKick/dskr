//! VHDX 上の非 NTFS を検証する統合テスト。
//!
//! `DSKR_TEST_ROOT` と `DSKR_TEST_FS` が設定されたときだけ実行する。
//! 通常の `cargo test` では何もせず、Windows 以外ではコンパイルされない。
//!
//! 例:
//! ```text
//! $env:DSKR_TEST_ROOT = "X:\dskr-test"
//! $env:DSKR_TEST_FS = "exFAT"
//! cargo test --release --test windows_fs -- --nocapture
//! ```
#![cfg(windows)]

use std::fs;
use std::path::{Component, Path, PathBuf};

use dskr::delete::{self, DeleteError};
use dskr::recursive_delete;
use dskr::scan::node::{FileId, NodeKind};
use dskr::scan::platform;

use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceW;

/// テスト対象のルートとファイルシステム名。未設定なら None。
fn test_root() -> Option<(PathBuf, String)> {
    let root = std::env::var_os("DSKR_TEST_ROOT").map(PathBuf::from)?;
    let fs_name = std::env::var("DSKR_TEST_FS").ok()?;
    if fs_name.trim().is_empty() {
        return None;
    }
    if !root.is_dir() {
        eprintln!(
            "DSKR_TEST_ROOT がディレクトリではありません: {}",
            root.display()
        );
        return None;
    }
    Some((root, fs_name))
}

/// `X:\dir` から `X:\` を取り出す。
fn volume_root(path: &Path) -> Option<PathBuf> {
    for component in path.components() {
        if let Component::Prefix(prefix) = component {
            let mut text = prefix.as_os_str().to_string_lossy().into_owned();
            if !text.ends_with('\\') {
                text.push('\\');
            }
            return Some(PathBuf::from(text));
        }
    }
    None
}

/// GetDiskFreeSpaceW でクラスタサイズ (bytes) を取得する。
fn bytes_per_cluster(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;

    let root = volume_root(path)?;
    let wide: Vec<u16> = root
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut sectors_per_cluster = 0u32;
    let mut bytes_per_sector = 0u32;
    let mut free_clusters = 0u32;
    let mut total_clusters = 0u32;
    let ok = unsafe {
        GetDiskFreeSpaceW(
            wide.as_ptr(),
            &mut sectors_per_cluster,
            &mut bytes_per_sector,
            &mut free_clusters,
            &mut total_clusters,
        )
    };
    if ok == 0 {
        return None;
    }
    Some(sectors_per_cluster as u64 * bytes_per_sector as u64)
}

fn temp_dir(root: &Path, prefix: &str) -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in(root)
        .expect("テスト用一時ディレクトリを作成できる")
}

/// 非 NTFS の割当サイズがファイルシステムの割当単位に丸められていることを確認する。
///
/// exFAT / FAT32 はスパースも圧縮もないため、論理サイズからクラスタ丸めの
/// 期待値を独立に計算できる。ReFS は 1 クラスタ以下では 8 バイト境界、
/// クラスタを超える場合はクラスタ境界に丸められる (Windows 11 build 26300 /
/// 4096 bytes/cluster で確認)。GetCompressedFileSizeW が論理サイズを
/// 返している場合はここで失敗する。
#[test]
fn allocation_matches_cluster_rounding_for_non_ntfs() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if fs_name.eq_ignore_ascii_case("NTFS") {
        println!("スキップ: NTFS ではクラスタ丸めを前提にしない");
        return;
    }

    let cluster = bytes_per_cluster(&root).expect("クラスタサイズを取得できる");
    assert!(cluster > 0, "クラスタサイズが 0");
    println!("ファイルシステム: {fs_name} / {cluster} bytes/cluster");

    let dir = temp_dir(&root, "dskr-winf-alloc-");
    let cases = [
        ("empty.bin", 0u64),
        ("tiny.bin", 1u64),
        ("cluster.bin", cluster),
        ("over.bin", cluster + 1),
    ];
    for (name, size) in cases {
        let path = dir.path().join(name);
        if size == 0 {
            fs::File::create(&path).unwrap();
        } else {
            fs::write(&path, vec![0xA5u8; size as usize]).unwrap();
        }
        let md = fs::symlink_metadata(&path).unwrap();
        let info = platform::file_size_info(&md, &path, true, true, true);
        let expected = if size == 0 {
            0
        } else if fs_name.eq_ignore_ascii_case("ReFS") && size <= cluster {
            size.div_ceil(8) * 8
        } else {
            size.div_ceil(cluster) * cluster
        };
        assert!(info.alloc_exact, "{name}: alloc_exact が false");
        assert_eq!(info.alloc, expected, "{name}: allocated が不一致");
        assert_eq!(
            info.hardlink, None,
            "{name}: 非 NTFS でハードリンクキーが設定された"
        );
        match info.id {
            Some(_) => println!("{name}: FileId あり"),
            None => println!("{name}: FileId なし (削除は安全側で拒否される)"),
        }
    }
}

/// FileId が取得できる場合、同じ対象に対して安定していることを確認する。
#[test]
fn file_id_is_stable_when_available() {
    let Some((root, _fs_name)) = test_root() else {
        return;
    };
    let dir = temp_dir(&root, "dskr-winf-id-");

    let file = dir.path().join("id.txt");
    fs::write(&file, b"x").unwrap();
    let md = fs::symlink_metadata(&file).unwrap();
    let first = platform::file_id(&md, &file, false);
    let second = platform::file_id(&md, &file, false);
    assert_eq!(first, second, "ファイルの FileId が呼び出しごとに変わる");
    println!("file id: {first:?}");

    let sub = dir.path().join("sub");
    fs::create_dir(&sub).unwrap();
    let md = fs::symlink_metadata(&sub).unwrap();
    let first = platform::file_id(&md, &sub, false);
    let second = platform::file_id(&md, &sub, false);
    assert_eq!(
        first, second,
        "ディレクトリの FileId が呼び出しごとに変わる"
    );
    println!("dir id: {first:?}");
}

/// 非 NTFS では通常ファイル削除が拒否され、ファイルが残ることを確認する。
#[test]
fn normal_file_deletion_is_refused_on_non_ntfs() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if fs_name.eq_ignore_ascii_case("NTFS") {
        println!("スキップ: NTFS の通常削除は対象外");
        return;
    }

    let dir = temp_dir(&root, "dskr-winf-delete-");
    let file = dir.path().join("victim.txt");
    fs::write(&file, b"x").unwrap();
    let md = fs::symlink_metadata(&file).unwrap();
    let expected = platform::file_id(&md, &file, false).unwrap_or(FileId::UNKNOWN);

    let result = delete::remove_target(&file, NodeKind::File, expected, false, false);
    match result {
        Err(DeleteError::Refused(_)) => {}
        other => panic!("非 NTFS の通常ファイル削除が拒否されませんでした: {other:?}"),
    }
    assert!(file.exists(), "拒否されたのにファイルが消えています");
}

/// 非 NTFS では親 ID を渡しても通常ファイル削除を拒否する。
#[test]
fn normal_file_deletion_with_parent_is_refused_on_non_ntfs() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if fs_name.eq_ignore_ascii_case("NTFS") {
        println!("スキップ: NTFS の通常削除は対象外");
        return;
    }

    let dir = temp_dir(&root, "dskr-winf-parent-delete-");
    let file = dir.path().join("victim.txt");
    fs::write(&file, b"x").unwrap();
    let md = fs::symlink_metadata(&file).unwrap();
    let expected = platform::file_id(&md, &file, false).unwrap_or(FileId::UNKNOWN);
    let parent_md = fs::symlink_metadata(dir.path()).unwrap();
    let parent = platform::file_id(&parent_md, dir.path(), false).unwrap_or(FileId::UNKNOWN);

    let result = delete::remove_target_with_parent(
        &file,
        NodeKind::File,
        expected,
        false,
        false,
        Some(parent),
    );
    match result {
        Err(DeleteError::Refused(_)) => {}
        other => panic!("非 NTFS の親 ID 付き通常ファイル削除が拒否されませんでした: {other:?}"),
    }
    assert!(file.exists(), "拒否されたのにファイルが消えています");
}

/// 空ディレクトリ削除は、成功なら消えている、拒否なら残っていることを確認する。
///
/// 非 NTFS では FileId が取得できない場合に拒否されることがあるため、
/// どちらの結果も許容し、状態の整合性だけを検証する。
#[test]
fn empty_directory_outcome_is_consistent() {
    let Some((root, _fs_name)) = test_root() else {
        return;
    };
    let dir = temp_dir(&root, "dskr-winf-empty-");
    let empty = dir.path().join("empty");
    fs::create_dir(&empty).unwrap();
    let md = fs::symlink_metadata(&empty).unwrap();
    let expected = platform::file_id(&md, &empty, false).unwrap_or(FileId::UNKNOWN);

    let result = delete::remove_target(&empty, NodeKind::Dir, expected, false, false);
    println!("空ディレクトリ削除の結果: {result:?}");
    if expected.is_known() {
        result
            .unwrap_or_else(|e| panic!("FileId があるのに空ディレクトリ削除が失敗しました: {e:?}"));
        assert!(!empty.exists(), "成功したのに空ディレクトリが残っています");
    } else {
        match result {
            Ok(()) => assert!(!empty.exists(), "成功したのに空ディレクトリが残っています"),
            Err(DeleteError::Refused(_)) => {
                assert!(empty.exists(), "拒否されたのに空ディレクトリが消えています")
            }
            other => panic!("空ディレクトリ削除が想定外の結果です: {other:?}"),
        }
    }
}

/// 親ディレクトリの FileId を含めた空ディレクトリ削除の状態を確認する。
///
/// 非 NTFS では親 / 子の FileId が取得できない場合がある。取得できない場合は
/// fail-closed で拒否され、取得できる場合は状態の整合性だけを検証する。
#[test]
fn empty_directory_with_parent_identity_is_consistent() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    let dir = temp_dir(&root, "dskr-winf-parent-");
    let empty = dir.path().join("empty");
    fs::create_dir(&empty).unwrap();
    let md = fs::symlink_metadata(&empty).unwrap();
    let expected = platform::file_id(&md, &empty, false).unwrap_or(FileId::UNKNOWN);
    let parent_md = fs::symlink_metadata(dir.path()).unwrap();
    let parent = platform::file_id(&parent_md, dir.path(), false).unwrap_or(FileId::UNKNOWN);

    let result = delete::remove_target_with_parent(
        &empty,
        NodeKind::Dir,
        expected,
        false,
        false,
        Some(parent),
    );
    println!("{fs_name}: 親 ID 付き空ディレクトリ削除: {result:?}");
    if expected.is_known() && parent.is_known() {
        result.unwrap_or_else(|e| {
            panic!("{fs_name}: FileId があるのに親 ID 付き空ディレクトリ削除が失敗しました: {e:?}")
        });
        assert!(!empty.exists(), "成功したのに空ディレクトリが残っています");
    } else {
        match result {
            Ok(()) => assert!(!empty.exists(), "成功したのに空ディレクトリが残っています"),
            Err(DeleteError::Refused(_)) => {
                assert!(empty.exists(), "拒否されたのに空ディレクトリが消えています")
            }
            other => panic!("親 ID 付き空ディレクトリ削除が想定外の結果です: {other:?}"),
        }
    }
}

/// 親 ID が一致しない場合は、対象を削除しない。
#[test]
fn wrong_parent_identity_is_refused_on_test_volume() {
    let Some((root, _fs_name)) = test_root() else {
        return;
    };
    let dir = temp_dir(&root, "dskr-winf-wrong-parent-");
    let empty = dir.path().join("empty");
    fs::create_dir(&empty).unwrap();
    let md = fs::symlink_metadata(&empty).unwrap();
    let expected = platform::file_id(&md, &empty, false).unwrap_or(FileId::UNKNOWN);
    let parent_md = fs::symlink_metadata(dir.path()).unwrap();
    let parent = platform::file_id(&parent_md, dir.path(), false).unwrap_or(FileId::UNKNOWN);
    let wrong = FileId {
        volume: parent.volume,
        index: parent.index.wrapping_add(1).max(1),
    };

    let result = delete::remove_target_with_parent(
        &empty,
        NodeKind::Dir,
        expected,
        false,
        false,
        Some(wrong),
    );
    match result {
        Err(DeleteError::Refused(_)) => {}
        other => panic!("親 ID 不一致が拒否されませんでした: {other:?}"),
    }
    assert!(empty.exists(), "拒否されたのに空ディレクトリが消えています");
}

/// OS 標準の再帰削除が VHDX 上でも通常の入れ子を削除できることを確認する。
#[test]
fn remove_tree_deletes_nested_directory_on_test_volume() {
    let Some((root, _fs_name)) = test_root() else {
        return;
    };
    let dir = temp_dir(&root, "dskr-winf-rec-");

    let victim = dir.path().join("victim");
    let nested = victim.join("nested");
    fs::create_dir_all(&nested).unwrap();
    fs::write(nested.join("file.txt"), b"x").unwrap();
    recursive_delete::remove_tree(&victim).unwrap();
    assert!(!victim.exists(), "入れ子ディレクトリが残っています");
    assert!(
        dir.path().exists(),
        "テスト用の親ディレクトリまで消えています"
    );
}

/// 読み取り専用ファイルを含む再帰削除の挙動を記録する。
///
/// ローカル NTFS / ReFS では削除できる。exFAT / FAT32 では `remove_dir_all` が
/// アクセス拒否で失敗し、読み取り専用ファイルが残ることを許容する
/// (0.7.0 の既知の制限)。SMB 共有上の NTFS でも失敗する場合があるため、
/// 成功を要求するのはローカル NTFS だけにする。SMB 上の挙動は
/// `tests/network_delete_probe.rs` の再帰削除プローブで確認する。
#[test]
fn remove_tree_read_only_file_behavior_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    let dir = temp_dir(&root, "dskr-winf-rec-ro-");

    let victim = dir.path().join("victim-readonly");
    fs::create_dir(&victim).unwrap();
    let readonly = victim.join("readonly.txt");
    fs::write(&readonly, b"x").unwrap();
    let mut permissions = fs::metadata(&readonly).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&readonly, permissions).unwrap();

    let result = recursive_delete::remove_tree(&victim);
    println!("読み取り専用ファイルを含む再帰削除 ({fs_name}): {result:?}");
    if fs_name.eq_ignore_ascii_case("NTFS") && !platform::is_network_path(&victim) {
        result.expect("NTFS では読み取り専用ファイルを再帰削除できる");
        assert!(!victim.exists(), "NTFS なのにディレクトリが残っています");
    } else if result.is_err() {
        assert!(
            readonly.exists(),
            "失敗したのに読み取り専用ファイルが消えています"
        );
    } else {
        assert!(!victim.exists(), "成功したのにディレクトリが残っています");
    }
}
