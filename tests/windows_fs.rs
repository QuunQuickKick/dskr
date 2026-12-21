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
#![allow(clippy::permissions_set_readonly_false)]

use std::fs;
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Component, Path, PathBuf};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use dskr::app::{App, Mode};
use dskr::delete::{self, DeleteError};
use dskr::locale::Locale;
use dskr::metric::Metric;
use dskr::path::RootKind;
use dskr::recursive_delete;
use dskr::scan::engine::{Control, EngineConfig, Progress};
use dskr::scan::node::{FileId, IdentitySource, NodeKind};
use dskr::scan::platform;
use dskr::scan::shared::windows as shared_windows;
use dskr::scan::shared::{SharedBlockLimits, SharedBlockStatus, SharedCapability};
use dskr::scan::ScanOutcome;

use windows_sys::Win32::Foundation::{GetLastError, FILETIME, HANDLE};
use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceW, SetFileTime};
use windows_sys::Win32::System::Ioctl::{
    DUPLICATE_EXTENTS_DATA, FSCTL_DUPLICATE_EXTENTS_TO_FILE, FSCTL_SET_SPARSE,
};
use windows_sys::Win32::System::IO::DeviceIoControl;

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
    // 環境変数の申告だけで削除テストを実行しない。実際の FS 名が一致しなければ
    // 破壊的操作を行わずに失敗させる。
    let actual = platform::filesystem_name(&root)
        .unwrap_or_else(|| panic!("テストルートのファイルシステム名を取得できません"));
    assert!(
        actual.eq_ignore_ascii_case(&fs_name),
        "DSKR_TEST_FS ({fs_name}) と実際のファイルシステム ({actual}) が一致しません"
    );
    Some((root, actual))
}

/// ローカル NTFS / ReFS / exFAT / FAT32 でハンドルベース削除が許可されるか。
fn supports_local_handle_delete(root: &Path, fs_name: &str) -> bool {
    !platform::is_network_path(root)
        && (fs_name.eq_ignore_ascii_case("NTFS")
            || fs_name.eq_ignore_ascii_case("ReFS")
            || fs_name.eq_ignore_ascii_case("exFAT")
            || fs_name.eq_ignore_ascii_case("FAT32"))
}

/// ローカル NTFS / ReFS でリンク削除が許可されるか。
fn supports_local_link_delete(root: &Path, fs_name: &str) -> bool {
    !platform::is_network_path(root)
        && (fs_name.eq_ignore_ascii_case("NTFS") || fs_name.eq_ignore_ascii_case("ReFS"))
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
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    let dir = temp_dir(&root, "dskr-winf-id-");

    let file = dir.path().join("id.txt");
    fs::write(&file, b"x").unwrap();
    let md = fs::symlink_metadata(&file).unwrap();
    let first = platform::file_id(&md, &file, false);
    let second = platform::file_id(&md, &file, false);
    assert_eq!(first, second, "ファイルの FileId が呼び出しごとに変わる");
    if fs_name.eq_ignore_ascii_case("ReFS") {
        let id = first.expect("ReFS では 128-bit FileId を取得できる");
        assert_eq!(
            id.source,
            dskr::scan::node::IdentitySource::WindowsFileId128,
            "ローカル ReFS は 128-bit FileId を使う"
        );
    } else if fs_name.eq_ignore_ascii_case("exFAT") || fs_name.eq_ignore_ascii_case("FAT32") {
        let id = first.expect("exFAT / FAT32 では 64-bit FileId を取得できる");
        assert_eq!(
            id.source,
            dskr::scan::node::IdentitySource::WindowsFileIndex64,
            "ローカル exFAT / FAT32 は取得源付き 64-bit FileId を使う"
        );
    }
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

/// ReFS のネイティブ列挙でも実割当サイズ・論理サイズ・ハードリンク重複排除が
/// 従来経路と一致することを確認する。
#[test]
fn refs_native_scan_reports_cluster_rounded_allocation_and_hardlinks() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !fs_name.eq_ignore_ascii_case("ReFS") || platform::is_network_path(&root) {
        println!("スキップ: ローカル ReFS のみ対象");
        return;
    }
    let cluster = bytes_per_cluster(&root).expect("クラスタサイズを取得できる");
    let dir = temp_dir(&root, "dskr-winf-native-");
    let tiny = dir.path().join("tiny.bin");
    fs::write(&tiny, b"x").unwrap();
    let link = dir.path().join("link.bin");
    fs::hard_link(&tiny, &link).unwrap();
    let empty = dir.path().join("empty.bin");
    fs::write(&empty, b"").unwrap();
    let over_size = cluster + 1;
    fs::write(
        dir.path().join("cluster_plus_one.bin"),
        vec![0x5Au8; over_size as usize],
    )
    .unwrap();
    let sub = dir.path().join("sub");
    fs::create_dir(&sub).unwrap();
    let nested_size = 2 * cluster + 1;
    fs::write(sub.join("nested.bin"), vec![0x3Cu8; nested_size as usize]).unwrap();

    let out = scan_allocated(dir.path());
    assert_eq!(out.error_count, 0);
    // ReFS: 1 クラスタ以下は 8 byte 境界、それ以外はクラスタ境界に丸める。
    let expected_alloc = 8 + 2 * cluster + 3 * cluster;
    let expected_logical = 1 + 1 + over_size + nested_size;
    assert_eq!(out.tree.node(out.tree.root).total_alloc, expected_alloc);
    assert_eq!(out.tree.node(out.tree.root).total_logical, expected_logical);
    assert_eq!(out.tree.node(out.tree.root).file_count, 5);
    assert_eq!(out.tree.node(out.tree.root).dir_count, 1);
    assert_eq!(out.bytes_alloc, expected_alloc);
    assert_eq!(out.bytes_logical, expected_logical);
    assert!(
        out.hardlink_groups.values().any(|nodes| nodes.len() == 2),
        "ハードリンクの 2 パスが同じグループにまとまっていない"
    );
}

/// ローカル ReFS / exFAT / FAT32 のネイティブ列挙が、クラスタ丸め後の
/// 実割当サイズと論理サイズを正しく集計することを確認する。
#[test]
fn non_ntfs_native_scan_reports_cluster_rounded_allocation() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if platform::is_network_path(&root)
        || !(fs_name.eq_ignore_ascii_case("ReFS")
            || fs_name.eq_ignore_ascii_case("exFAT")
            || fs_name.eq_ignore_ascii_case("FAT32"))
    {
        println!("スキップ: ローカル ReFS / exFAT / FAT32 のみ対象");
        return;
    }
    let cluster = bytes_per_cluster(&root).expect("クラスタサイズを取得できる");
    assert!(cluster > 0);
    let dir = temp_dir(&root, "dskr-winf-native-alloc-");
    fs::write(dir.path().join("empty.bin"), b"").unwrap();
    fs::write(dir.path().join("tiny.bin"), b"x").unwrap();
    fs::write(
        dir.path().join("cluster.bin"),
        vec![0x11u8; cluster as usize],
    )
    .unwrap();
    let over_size = cluster + 1;
    fs::write(
        dir.path().join("over.bin"),
        vec![0x22u8; over_size as usize],
    )
    .unwrap();
    let sub = dir.path().join("sub");
    fs::create_dir(&sub).unwrap();
    let nested_size = 2 * cluster + 1;
    fs::write(sub.join("nested.bin"), vec![0x33u8; nested_size as usize]).unwrap();

    let out = scan_allocated(dir.path());
    assert_eq!(out.error_count, 0);
    // ReFS は 1 クラスタ以下を 8 バイト境界に丸め、exFAT / FAT32 は全ファイルを
    // クラスタ境界に丸める。
    let tiny_alloc = if fs_name.eq_ignore_ascii_case("ReFS") {
        8
    } else {
        cluster
    };
    let expected_alloc = tiny_alloc + cluster + 2 * cluster + 3 * cluster;
    let expected_logical = 1 + cluster + over_size + nested_size;
    assert_eq!(out.tree.node(out.tree.root).total_alloc, expected_alloc);
    assert_eq!(out.tree.node(out.tree.root).total_logical, expected_logical);
    assert_eq!(out.tree.node(out.tree.root).file_count, 5);
    assert_eq!(out.tree.node(out.tree.root).dir_count, 1);
    assert_eq!(out.bytes_alloc, expected_alloc);
    assert_eq!(out.bytes_logical, expected_logical);
}

/// テストボリュームの通常ファイル削除の挙動を確認する。
///
/// ローカル NTFS / ReFS / exFAT / FAT32 では成功してファイルが消える。
/// ネットワーク共有では拒否されてファイルが残る。
#[test]
fn normal_file_deletion_behavior_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    let expect_success = supports_local_handle_delete(&root, &fs_name);

    let dir = temp_dir(&root, "dskr-winf-delete-");
    let file = dir.path().join("victim.txt");
    fs::write(&file, b"x").unwrap();
    let md = fs::symlink_metadata(&file).unwrap();
    let expected = platform::file_id(&md, &file, false).unwrap_or(FileId::UNKNOWN);

    let result = delete::remove_target(&file, NodeKind::File, expected, false, false);
    if expect_success {
        result.unwrap_or_else(|e| panic!("{fs_name} の通常ファイル削除に失敗しました: {e:?}"));
        assert!(!file.exists(), "成功したのにファイルが残っています");
    } else {
        match result {
            Err(DeleteError::Refused(_)) => {}
            other => panic!("{fs_name} の通常ファイル削除が拒否されませんでした: {other:?}"),
        }
        assert!(file.exists(), "拒否されたのにファイルが消えています");
    }
}

/// 親 ID 付きの通常ファイル削除の挙動を確認する。
#[test]
fn normal_file_deletion_with_parent_behavior_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    let expect_success = supports_local_handle_delete(&root, &fs_name);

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
    if expect_success {
        result.unwrap_or_else(|e| {
            panic!("{fs_name} の親 ID 付き通常ファイル削除に失敗しました: {e:?}")
        });
        assert!(!file.exists(), "成功したのにファイルが残っています");
    } else {
        match result {
            Err(DeleteError::Refused(_)) => {}
            other => {
                panic!("{fs_name} の親 ID 付き通常ファイル削除が拒否されませんでした: {other:?}")
            }
        }
        assert!(file.exists(), "拒否されたのにファイルが消えています");
    }
}

/// ローカル NTFS / ReFS では読み取り専用ディレクトリを属性変更せず拒否する。
#[test]
fn readonly_directory_is_refused_without_changing_attributes_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !supports_local_handle_delete(&root, &fs_name) {
        println!("スキップ: ローカル NTFS / ReFS のみ対象");
        return;
    }

    let dir = temp_dir(&root, "dskr-winf-ro-dir-");
    let victim = dir.path().join("readonly-dir");
    fs::create_dir(&victim).unwrap();
    let mut permissions = fs::metadata(&victim).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&victim, permissions).unwrap();
    let md = fs::symlink_metadata(&victim).unwrap();
    let expected = platform::file_id(&md, &victim, false).expect("FileId を取得できる");

    let err = delete::remove_target(&victim, NodeKind::Dir, expected, false, false).unwrap_err();
    assert!(matches!(err, DeleteError::Refused(_)), "{err:?}");
    assert!(victim.exists());
    assert!(fs::metadata(&victim).unwrap().permissions().readonly());

    let mut permissions = fs::metadata(&victim).unwrap().permissions();
    permissions.set_readonly(false);
    fs::set_permissions(&victim, permissions).unwrap();
}

/// ローカル ReFS では 64-bit FileId 由来の削除を拒否し、対象を残す。
#[test]
fn refs_rejects_64_bit_identity_for_deletion() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !fs_name.eq_ignore_ascii_case("ReFS") || platform::is_network_path(&root) {
        println!("スキップ: ローカル ReFS のみ対象");
        return;
    }

    let dir = temp_dir(&root, "dskr-winf-id64-");
    let file = dir.path().join("victim.txt");
    fs::write(&file, b"x").unwrap();
    let md = fs::symlink_metadata(&file).unwrap();
    let id_64 = platform::file_id_with_source(
        &md,
        &file,
        false,
        dskr::scan::node::IdentitySource::WindowsFileIndex64,
    )
    .expect("64-bit FileId を取得できる");

    let err = delete::remove_target(&file, NodeKind::File, id_64, false, false).unwrap_err();
    assert_eq!(err.code(), "file_id_unavailable", "{err:?}");
    assert!(file.exists(), "拒否されたのにファイルが消えています");
}

/// ローカル NTFS / ReFS では読み取り専用ファイルを属性変更せず拒否する。
#[test]
fn readonly_file_is_refused_without_changing_attributes_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !supports_local_handle_delete(&root, &fs_name) {
        println!("スキップ: ローカル NTFS / ReFS のみ対象");
        return;
    }

    let dir = temp_dir(&root, "dskr-winf-ro-delete-");
    let file = dir.path().join("readonly.txt");
    fs::write(&file, b"x").unwrap();
    let mut permissions = fs::metadata(&file).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&file, permissions).unwrap();
    let md = fs::symlink_metadata(&file).unwrap();
    let expected = platform::file_id(&md, &file, false).expect("FileId を取得できる");

    let err = delete::remove_target(&file, NodeKind::File, expected, false, false).unwrap_err();
    assert!(err.contains("読み取り専用"), "{err}");
    assert!(file.exists());
    assert_eq!(fs::read(&file).unwrap(), b"x");
    assert!(fs::metadata(&file).unwrap().permissions().readonly());

    let mut permissions = fs::metadata(&file).unwrap().permissions();
    permissions.set_readonly(false);
    fs::set_permissions(&file, permissions).unwrap();
}

/// 空ディレクトリ削除は、成功なら消えている、拒否なら残っていることを確認する。
///
/// 非 NTFS では FileId が取得できない場合に拒否されることがあるため、
/// どちらの結果も許容し、状態の整合性だけを検証する。
#[test]
fn empty_directory_outcome_is_consistent() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    let dir = temp_dir(&root, "dskr-winf-empty-");
    let empty = dir.path().join("empty");
    fs::create_dir(&empty).unwrap();
    let md = fs::symlink_metadata(&empty).unwrap();
    let expected = platform::file_id(&md, &empty, false).unwrap_or(FileId::UNKNOWN);

    let result = delete::remove_target(&empty, NodeKind::Dir, expected, false, false);
    println!("空ディレクトリ削除の結果: {result:?}");
    if supports_local_handle_delete(&root, &fs_name) {
        assert!(
            expected.is_known(),
            "ローカル {fs_name} では FileId を取得できる"
        );
        result.unwrap_or_else(|e| panic!("{fs_name} の空ディレクトリ削除に失敗しました: {e:?}"));
        assert!(!empty.exists(), "成功したのに空ディレクトリが残っています");
    } else if expected.is_known() {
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
    if supports_local_handle_delete(&root, &fs_name) {
        assert!(expected.is_known() && parent.is_known());
        result.unwrap_or_else(|e| {
            panic!("{fs_name}: 親 ID 付き空ディレクトリ削除に失敗しました: {e:?}")
        });
        assert!(!empty.exists(), "成功したのに空ディレクトリが残っています");
    } else if expected.is_known() && parent.is_known() {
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
        index: parent.index.wrapping_add(1).max(1),
        ..parent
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
    let expect_success = !platform::is_network_path(&root)
        && (fs_name.eq_ignore_ascii_case("NTFS") || fs_name.eq_ignore_ascii_case("ReFS"));
    if expect_success {
        result.unwrap_or_else(|e| {
            panic!("{fs_name} では読み取り専用ファイルを再帰削除できる: {e:?}")
        });
        assert!(
            !victim.exists(),
            "{fs_name} なのにディレクトリが残っています"
        );
    } else if result.is_err() {
        assert!(
            readonly.exists(),
            "失敗したのに読み取り専用ファイルが消えています"
        );
    } else {
        assert!(!victim.exists(), "成功したのにディレクトリが残っています");
    }
}

fn link_id(path: &Path) -> (FileId, bool) {
    let md = fs::symlink_metadata(path).unwrap();
    let link_like = md.file_type().is_symlink() || platform::is_reparse_point(&md);
    let id = platform::file_id(&md, path, link_like).expect("リンクの FileId を取得できる");
    (id, link_like)
}

/// ローカル NTFS / ReFS で空ディレクトリの誤った FileId を拒否する。
#[test]
fn wrong_file_id_is_refused_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !supports_local_handle_delete(&root, &fs_name) {
        println!("スキップ: ローカル NTFS / ReFS のみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-wrong-id-");
    let empty = dir.path().join("empty");
    fs::create_dir(&empty).unwrap();
    let md = fs::symlink_metadata(&empty).unwrap();
    let expected = platform::file_id(&md, &empty, false).expect("FileId を取得できる");
    let wrong = FileId {
        index: expected.index.wrapping_add(1).max(1),
        ..expected
    };
    let err = delete::remove_target(&empty, NodeKind::Dir, wrong, false, false).unwrap_err();
    assert!(err.contains("置き換わ"), "{err}");
    assert!(empty.exists());
}

/// ローカル NTFS / ReFS で非空ディレクトリを拒否し、中身を残す。
#[test]
fn non_empty_directory_is_refused_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !supports_local_handle_delete(&root, &fs_name) {
        println!("スキップ: ローカル NTFS / ReFS のみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-nonempty-");
    let victim = dir.path().join("victim");
    fs::create_dir(&victim).unwrap();
    let keep = victim.join("keep.txt");
    fs::write(&keep, b"keep").unwrap();
    let md = fs::symlink_metadata(&victim).unwrap();
    let expected = platform::file_id(&md, &victim, false).expect("FileId を取得できる");
    let err = delete::remove_target(&victim, NodeKind::Dir, expected, false, false).unwrap_err();
    assert!(matches!(err, DeleteError::Refused(_)), "{err:?}");
    assert!(victim.exists());
    assert_eq!(fs::read(&keep).unwrap(), b"keep");
}

/// ローカル NTFS / ReFS でファイル / ディレクトリ symlink を削除し、リンク先を残す。
#[test]
fn symlink_deletion_keeps_target_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !supports_local_link_delete(&root, &fs_name) {
        println!("スキップ: ローカル NTFS / ReFS のみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-symlink-");

    let file_target = dir.path().join("target.txt");
    fs::write(&file_target, b"keep").unwrap();
    let file_link = dir.path().join("file-link.txt");
    if let Err(e) = std::os::windows::fs::symlink_file(&file_target, &file_link) {
        println!("スキップ: ファイル symlink を作成できない: {e}");
        return;
    }
    let (id, link_like) = link_id(&file_link);
    assert!(link_like);
    delete::remove_target(&file_link, NodeKind::Other, id, link_like, false)
        .expect("ファイル symlink を削除できる");
    assert!(fs::symlink_metadata(&file_link).is_err());
    assert_eq!(fs::read(&file_target).unwrap(), b"keep");

    // --follow-links で File として記録されたリンクも、リンク自身だけを削除する。
    let followed_link = dir.path().join("followed-link.txt");
    std::os::windows::fs::symlink_file(&file_target, &followed_link)
        .expect("2 つ目のファイル symlink を作成できる");
    let (id, link_like) = link_id(&followed_link);
    delete::remove_target(&followed_link, NodeKind::File, id, link_like, false)
        .expect("File 記録のファイル symlink を削除できる");
    assert!(fs::symlink_metadata(&followed_link).is_err());
    assert_eq!(fs::read(&file_target).unwrap(), b"keep");

    let dir_target = dir.path().join("target-dir");
    fs::create_dir(&dir_target).unwrap();
    fs::write(dir_target.join("keep.txt"), b"keep").unwrap();
    let dir_link = dir.path().join("dir-link");
    std::os::windows::fs::symlink_dir(&dir_target, &dir_link)
        .expect("ディレクトリ symlink を作成できる");
    let (id, link_like) = link_id(&dir_link);
    delete::remove_target(&dir_link, NodeKind::Dir, id, link_like, false)
        .expect("ディレクトリ symlink を削除できる");
    assert!(fs::symlink_metadata(&dir_link).is_err());
    assert!(dir_target.is_dir());
    assert_eq!(fs::read(dir_target.join("keep.txt")).unwrap(), b"keep");
}

/// ローカル NTFS / ReFS で切れた symlink を削除できる。
#[test]
fn dangling_symlink_deletion_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !supports_local_link_delete(&root, &fs_name) {
        println!("スキップ: ローカル NTFS / ReFS のみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-dangling-");
    let missing = dir.path().join("does-not-exist.txt");
    let link = dir.path().join("dangling-link.txt");
    if let Err(e) = std::os::windows::fs::symlink_file(&missing, &link) {
        println!("スキップ: 切れた symlink を作成できない: {e}");
        return;
    }
    let (id, link_like) = link_id(&link);
    delete::remove_target(&link, NodeKind::Other, id, link_like, false)
        .expect("切れた symlink を削除できる");
    assert!(fs::symlink_metadata(&link).is_err());
    assert!(!missing.exists());
}

/// ローカル NTFS / ReFS でジャンクションを削除し、リンク先を残す。
///
/// ReFS でジャンクションを作成できない環境では理由を表示してスキップする。
#[test]
fn junction_deletion_keeps_target_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !supports_local_link_delete(&root, &fs_name) {
        println!("スキップ: ローカル NTFS / ReFS のみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-junction-");
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("keep.txt"), b"keep").unwrap();
    let link = dir.path().join("junction");
    let output = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&link)
        .arg(&target)
        .output()
        .expect("mklink /J を起動できる");
    if !output.status.success() {
        println!(
            "スキップ: {fs_name} でジャンクションを作成できない (status={:?})",
            output.status.code()
        );
        return;
    }
    let (id, link_like) = link_id(&link);
    delete::remove_target(&link, NodeKind::Other, id, link_like, false)
        .expect("ジャンクションを削除できる");
    assert!(fs::symlink_metadata(&link).is_err());
    assert!(target.is_dir());
    assert_eq!(fs::read(target.join("keep.txt")).unwrap(), b"keep");
}

/// ボリュームルートは削除の事前検証で拒否される。
#[test]
fn volume_root_is_refused_by_precheck_on_test_volume() {
    let Some((root, _fs_name)) = test_root() else {
        return;
    };
    let Some(volume) = volume_root(&root) else {
        return;
    };
    let md = fs::symlink_metadata(&volume).unwrap();
    let Some(id) = platform::file_id(&md, &volume, false) else {
        println!("スキップ: ボリュームルートの FileId を取得できない");
        return;
    };
    let err = delete::check_target(&volume, NodeKind::Dir, id, false, false).unwrap_err();
    assert!(matches!(err, DeleteError::Refused(_)), "{err:?}");
    assert!(volume.is_dir());
}

fn scan_allocated(root: &Path) -> ScanOutcome {
    let cfg = EngineConfig {
        root: root.to_path_buf(),
        follow_links: false,
        one_file_system: false,
        excludes: Vec::new(),
        skip_hidden: false,
        min_size: 0,
        max_depth: None,
        max_nodes: dskr::scan::MAX_NODES_DEFAULT,
        threads: 2,
        rate_limit: 0,
        skip_cloud_placeholders: false,
        want_allocated: true,
        shared_blocks: false,
        want_identity: false,
        skip_pseudo: false,
        network: false,
        root_is_network: false,
        allow_network_delete: false,
        local_only: false,
    };
    dskr::scan::run(
        cfg,
        std::sync::Arc::new(Progress::new()),
        std::sync::Arc::new(Control::new()),
    )
}

fn scan_with_identity(root: &Path) -> ScanOutcome {
    let cfg = EngineConfig {
        root: root.to_path_buf(),
        follow_links: false,
        one_file_system: false,
        excludes: Vec::new(),
        skip_hidden: false,
        min_size: 0,
        max_depth: None,
        max_nodes: dskr::scan::MAX_NODES_DEFAULT,
        threads: 2,
        rate_limit: 0,
        skip_cloud_placeholders: false,
        want_allocated: true,
        shared_blocks: false,
        want_identity: true,
        skip_pseudo: false,
        network: false,
        root_is_network: false,
        allow_network_delete: false,
        local_only: false,
    };
    dskr::scan::run(
        cfg,
        std::sync::Arc::new(Progress::new()),
        std::sync::Arc::new(Control::new()),
    )
}

/// ローカル NTFS / ReFS でスパースファイルの割当サイズと削除を確認する。
#[test]
fn sparse_file_allocation_and_deletion_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !supports_local_link_delete(&root, &fs_name) {
        println!("スキップ: ローカル NTFS / ReFS のみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-sparse-");
    let file = dir.path().join("sparse.bin");
    fs::write(&file, b"").unwrap();
    let status = std::process::Command::new("fsutil")
        .args(["sparse", "setflag"])
        .arg(&file)
        .status();
    if !status.map(|s| s.success()).unwrap_or(false) {
        println!("スキップ: fsutil sparse setflag を実行できない");
        return;
    }
    let handle = fs::OpenOptions::new().write(true).open(&file).unwrap();
    let logical = 16 * 1024 * 1024u64;
    handle.set_len(logical).unwrap();
    drop(handle);

    let md = fs::symlink_metadata(&file).unwrap();
    let info = platform::file_size_info(&md, &file, true, true, true);
    assert!(info.alloc_exact, "スパースファイルの割当サイズが不明");
    assert!(
        info.alloc < logical / 2,
        "スパースファイルの割当が論理サイズに近すぎる: alloc={} logical={}",
        info.alloc,
        logical
    );
    assert_eq!(info.hardlink, None);
    let id = info.id.expect("削除用 FileId を取得できる");
    if fs_name.eq_ignore_ascii_case("ReFS") {
        assert_eq!(
            id.source,
            dskr::scan::node::IdentitySource::WindowsFileId128
        );
    }
    delete::remove_target(&file, NodeKind::File, id, false, false)
        .expect("スパースファイルを削除できる");
    assert!(!file.exists());
}

/// ローカル ReFS で整合性ストリームを有効にできるか (PowerShell Storage モジュール)。
fn enable_refs_integrity(path: &Path, enforce: bool) -> bool {
    let enforce_value = if enforce { "$true" } else { "$false" };
    let command = format!(
        "Set-FileIntegrity -FileName $env:DSKR_TEST_INTEGRITY_FILE -Enable $true -Enforce {enforce_value} -ErrorAction Stop; (Get-FileIntegrity -FileName $env:DSKR_TEST_INTEGRITY_FILE).Enabled"
    );
    let Ok(output) = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &command])
        .env("DSKR_TEST_INTEGRITY_FILE", path)
        .output()
    else {
        return false;
    };
    output.status.success()
        && String::from_utf8_lossy(&output.stdout)
            .trim()
            .eq_ignore_ascii_case("true")
}

/// ローカル ReFS で整合性ストリーム付きファイルの割当サイズと削除を確認する。
#[test]
fn refs_integrity_stream_allocation_and_deletion_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !fs_name.eq_ignore_ascii_case("ReFS") || platform::is_network_path(&root) {
        println!("スキップ: ローカル ReFS のみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-integrity-");
    let file = dir.path().join("integrity.bin");
    fs::write(&file, vec![0xA5u8; 8193]).unwrap();
    if !enable_refs_integrity(&file, true) {
        println!("スキップ: Set-FileIntegrity を利用できない");
        return;
    }

    let md = fs::symlink_metadata(&file).unwrap();
    let info = platform::file_size_info(&md, &file, true, true, true);
    assert!(
        info.alloc_exact,
        "整合性ストリーム付きファイルの割当サイズが不明"
    );
    assert!(info.alloc > 0);
    assert_eq!(info.hardlink, None);
    let id = info.id.expect("削除用 FileId を取得できる");
    assert_eq!(
        id.source,
        dskr::scan::node::IdentitySource::WindowsFileId128
    );
    delete::remove_target(&file, NodeKind::File, id, false, false)
        .expect("整合性ストリーム付きファイルを削除できる");
    assert!(!file.exists());

    // 読み取り専用属性は整合性ストリーム付きでも属性を変更せず拒否する。
    let readonly = dir.path().join("integrity-readonly.bin");
    fs::write(&readonly, vec![0x5Au8; 4097]).unwrap();
    if !enable_refs_integrity(&readonly, false) {
        println!("スキップ: 2 つ目の Set-FileIntegrity を利用できない");
        return;
    }
    let mut permissions = fs::metadata(&readonly).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&readonly, permissions).unwrap();
    let md = fs::symlink_metadata(&readonly).unwrap();
    let id = platform::file_id(&md, &readonly, false).expect("FileId を取得できる");
    let result = delete::remove_target(&readonly, NodeKind::File, id, false, false);
    let remained = readonly.exists();
    let still_readonly = fs::metadata(&readonly).unwrap().permissions().readonly();
    let mut permissions = fs::metadata(&readonly).unwrap().permissions();
    permissions.set_readonly(false);
    fs::set_permissions(&readonly, permissions).unwrap();
    assert!(matches!(result, Err(DeleteError::Refused(_))), "{result:?}");
    assert!(remained);
    assert!(still_readonly);
}

/// 走査で収集した FileId と親 ID を使って公開削除経路を通す。
#[test]
fn scanned_identity_delete_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !supports_local_handle_delete(&root, &fs_name) {
        println!("スキップ: ローカル NTFS / ReFS のみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-scan-delete-");
    let file = dir.path().join("victim.txt");
    fs::write(&file, b"x").unwrap();
    let sub = dir.path().join("empty");
    fs::create_dir(&sub).unwrap();

    let out = scan_with_identity(dir.path());
    assert_eq!(out.error_count, 0);
    let find = |name: &str| {
        out.tree
            .children(out.tree.root)
            .iter()
            .copied()
            .find(|&i| out.tree.name(i).to_string_lossy() == name)
            .unwrap_or_else(|| panic!("node {name} not found"))
    };

    let file_idx = find("victim.txt");
    let sub_idx = find("empty");
    let file_id = out.tree.id(file_idx);
    let sub_id = out.tree.id(sub_idx);
    assert!(file_id.is_known());
    assert!(sub_id.is_known());
    if fs_name.eq_ignore_ascii_case("ReFS") {
        assert_eq!(
            file_id.source,
            dskr::scan::node::IdentitySource::WindowsFileId128
        );
        assert_eq!(
            sub_id.source,
            dskr::scan::node::IdentitySource::WindowsFileId128
        );
    }

    // ルートディレクトリは親として照合される。
    let root_id = out.tree.id(out.tree.root);
    assert!(root_id.is_known());
    let parent = out.tree.node(file_idx).parent;
    assert_eq!(out.tree.id(parent), root_id);

    delete::remove_target_with_parent(
        &file,
        NodeKind::File,
        file_id,
        out.tree.id_link_like(file_idx),
        false,
        Some(root_id),
    )
    .expect("走査 ID でファイルを削除できる");
    assert!(!file.exists());

    delete::remove_target_with_parent(
        &sub,
        NodeKind::Dir,
        sub_id,
        out.tree.id_link_like(sub_idx),
        false,
        Some(root_id),
    )
    .expect("走査 ID で空ディレクトリを削除できる");
    assert!(!sub.exists());
}

/// TUI のキー操作経路 (App) で通常ファイルと空ディレクトリを削除する。
#[test]
fn tui_delete_flow_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !supports_local_handle_delete(&root, &fs_name) {
        println!("スキップ: ローカル NTFS / ReFS のみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-tui-");
    let file = dir.path().join("victim.txt");
    fs::write(&file, b"x").unwrap();
    let empty = dir.path().join("empty");
    fs::create_dir(&empty).unwrap();

    let out = scan_with_identity(dir.path());
    assert_eq!(out.error_count, 0);
    let mut app = App::new(
        dir.path().to_path_buf(),
        RootKind::Local,
        "local".to_string(),
        Metric::Allocated,
        true,
        true,
        std::sync::Arc::new(Progress::new()),
        std::sync::Arc::new(Control::new()),
        2,
        "{}".to_string(),
        Locale::En,
    );
    app.finish(out);

    let select = |app: &mut App, name: &str| {
        let idx = {
            let tree = app.tree().unwrap();
            let current = app.cur();
            tree.children(current)
                .iter()
                .copied()
                .find(|&i| tree.name(i).to_string_lossy() == name)
                .unwrap_or_else(|| panic!("{name} がありません"))
        };
        app.sel = app
            .listing
            .iter()
            .position(|&i| i == idx)
            .unwrap_or_else(|| panic!("{name} が一覧にありません"));
    };

    select(&mut app, "victim.txt");
    app.on_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
    assert_eq!(app.mode, Mode::ConfirmDelete);
    app.on_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert!(!file.exists(), "TUI 経由でファイルを削除できる");
    assert_eq!(app.mode, Mode::Normal);

    select(&mut app, "empty");
    app.on_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
    assert_eq!(app.mode, Mode::ConfirmDelete);
    for c in ['y', 'e', 's'] {
        app.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(!empty.exists(), "TUI 経由で空ディレクトリを削除できる");
    assert_eq!(app.mode, Mode::Normal);
}

fn scan_with_shared_blocks(root: &Path) -> ScanOutcome {
    let cfg = EngineConfig {
        root: root.to_path_buf(),
        follow_links: false,
        one_file_system: false,
        excludes: Vec::new(),
        skip_hidden: false,
        min_size: 0,
        max_depth: None,
        max_nodes: dskr::scan::MAX_NODES_DEFAULT,
        threads: 2,
        rate_limit: 0,
        skip_cloud_placeholders: false,
        want_allocated: true,
        shared_blocks: true,
        want_identity: false,
        skip_pseudo: false,
        network: false,
        root_is_network: false,
        allow_network_delete: false,
        local_only: false,
    };
    dskr::scan::run(
        cfg,
        std::sync::Arc::new(Progress::new()),
        std::sync::Arc::new(Control::new()),
    )
}

/// ReFS の block cloning で src の range を dst の同じ range へ共有する。
fn clone_extents(src: &Path, dst: &Path, offset: u64, len: u64) -> Result<(), u32> {
    let src_file = fs::File::open(src).unwrap();
    let dst_file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(dst)
        .unwrap();
    let data = DUPLICATE_EXTENTS_DATA {
        FileHandle: src_file.as_raw_handle() as HANDLE,
        SourceFileOffset: offset as i64,
        TargetFileOffset: offset as i64,
        ByteCount: len as i64,
    };
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            dst_file.as_raw_handle() as HANDLE,
            FSCTL_DUPLICATE_EXTENTS_TO_FILE,
            &data as *const DUPLICATE_EXTENTS_DATA as *const std::ffi::c_void,
            std::mem::size_of::<DUPLICATE_EXTENTS_DATA>() as u32,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(unsafe { GetLastError() });
    }
    Ok(())
}

/// ローカル ReFS で FSCTL_SET_SPARSE を有効にする。
fn enable_sparse(file: &fs::File) -> bool {
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            file.as_raw_handle() as HANDLE,
            FSCTL_SET_SPARSE,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    ok != 0
}

fn find_child(tree: &dskr::scan::node::Tree, parent: u32, name: &str) -> u32 {
    tree.children(parent)
        .iter()
        .copied()
        .find(|&idx| tree.name(idx).to_string_lossy() == name)
        .unwrap_or_else(|| panic!("node {name} not found"))
}

/// 各ファイルシステムの共有ブロック分類 (ReFS は共有なしの単一ファイルでも exact)。
#[test]
fn shared_blocks_classification_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if platform::is_network_path(&root) {
        println!("スキップ: ローカルボリュームのみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-shared-classify-");
    let file = dir.path().join("single.bin");
    {
        let mut file = fs::File::create(&file).unwrap();
        std::io::Write::write_all(&mut file, &vec![0x5Au8; 8192]).unwrap();
        file.sync_all().unwrap();
    }

    let out = scan_with_shared_blocks(dir.path());
    assert_eq!(out.error_count, 0, "scan errors: {:?}", out.errors);
    let root_node = out.tree.node(out.tree.root);
    let summary = &out.tree.shared_blocks;
    assert!(summary.applied, "shared-block accounting not applied");
    assert!(
        summary.published,
        "shared-block value not published: {:?}",
        summary.statuses
    );
    assert_eq!(summary.shared_blocks_once, Some(root_node.total_alloc));
    if fs_name.eq_ignore_ascii_case("NTFS") {
        assert!(summary.baseline);
        assert!(!summary.exact);
        assert!(summary
            .statuses
            .contains(&dskr::scan::shared::SharedBlockStatus::UnverifiedAddressSpace));
    } else {
        assert!(!summary.baseline, "{:?}", summary.statuses);
        assert!(summary.exact, "{:?}", summary.statuses);
        assert!(summary
            .statuses
            .contains(&dskr::scan::shared::SharedBlockStatus::Exact));
    }
}

/// ローカル ReFS で block clone したファイルが 1 回だけ計上される。
#[test]
fn refs_block_clone_is_counted_once_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !fs_name.eq_ignore_ascii_case("ReFS") || platform::is_network_path(&root) {
        println!("スキップ: ローカル ReFS のみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-shared-clone-");
    let original = dir.path().join("original.bin");
    let clone = dir.path().join("clone.bin");
    let len = 1024 * 1024u64;
    {
        let mut file = fs::File::create(&original).unwrap();
        std::io::Write::write_all(&mut file, &vec![0x5Au8; len as usize]).unwrap();
        file.sync_all().unwrap();
    }
    fs::File::create(&clone).unwrap().set_len(len).unwrap();
    clone_extents(&original, &clone, 0, len).expect("ReFS block clone failed");

    let out = scan_with_shared_blocks(dir.path());
    assert_eq!(out.error_count, 0, "scan errors: {:?}", out.errors);
    let root_node = out.tree.node(out.tree.root);
    let summary = &out.tree.shared_blocks;
    assert!(
        summary.applied && summary.published,
        "{:?}",
        summary.statuses
    );
    assert!(summary.exact, "{:?}", summary.statuses);
    assert!(!summary.baseline);
    assert_eq!(summary.shared_blocks_once, Some(len));
    assert!(summary.shared_blocks_once.unwrap() < root_node.total_alloc);

    let original_idx = find_child(&out.tree, out.tree.root, "original.bin");
    let clone_idx = find_child(&out.tree, out.tree.root, "clone.bin");
    let values = out.tree.shared_once.as_ref().expect("per-node shared_once");
    assert_eq!(
        values[original_idx as usize] + values[clone_idx as usize],
        len
    );
    assert!(out.tree.shared_nodes.contains(&original_idx));
    assert!(out.tree.shared_nodes.contains(&clone_idx));
    assert_eq!(values[out.tree.root as usize], len);
}

/// ローカル ReFS で clone の一部を書き換えると、そのクラスタだけが private になる。
#[test]
fn refs_partial_clone_rewrite_keeps_private_bytes_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !fs_name.eq_ignore_ascii_case("ReFS") || platform::is_network_path(&root) {
        println!("スキップ: ローカル ReFS のみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-shared-rewrite-");
    let original = dir.path().join("original.bin");
    let clone = dir.path().join("clone.bin");
    let len = 1024 * 1024u64;
    {
        let mut file = fs::File::create(&original).unwrap();
        std::io::Write::write_all(&mut file, &vec![0x5Au8; len as usize]).unwrap();
        file.sync_all().unwrap();
    }
    fs::File::create(&clone).unwrap().set_len(len).unwrap();
    clone_extents(&original, &clone, 0, len).expect("ReFS block clone failed");
    {
        use std::io::{Seek, SeekFrom, Write};
        let mut file = fs::OpenOptions::new().write(true).open(&clone).unwrap();
        file.seek(SeekFrom::Start(64 * 1024)).unwrap();
        file.write_all(&[0u8; 4096]).unwrap();
        file.sync_all().unwrap();
    }

    let out = scan_with_shared_blocks(dir.path());
    assert_eq!(out.error_count, 0, "scan errors: {:?}", out.errors);
    let summary = &out.tree.shared_blocks;
    assert!(
        summary.applied && summary.published,
        "{:?}",
        summary.statuses
    );
    assert!(summary.exact, "{:?}", summary.statuses);
    assert!(!summary.baseline);
    let shared_once = summary.shared_blocks_once.unwrap();
    let cluster = bytes_per_cluster(dir.path()).expect("cluster size");
    assert_eq!(shared_once, len + cluster, "unexpected COW accounting");
    assert_eq!(out.tree.shared_nodes.len(), 2);
}

/// ローカル ReFS のスパース extent と resident ファイルの fail-closed 動作。
#[test]
fn refs_sparse_and_resident_shared_blocks_behavior_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !fs_name.eq_ignore_ascii_case("ReFS") || platform::is_network_path(&root) {
        println!("スキップ: ローカル ReFS のみ対象");
        return;
    }

    // スパース: LCN=-1 の穴を無視し、実割当と一致すれば exact。
    let sparse_dir = temp_dir(&root, "dskr-winf-shared-sparse-");
    let sparse = sparse_dir.path().join("sparse.bin");
    {
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&sparse)
            .unwrap();
        if !enable_sparse(&file) {
            println!("スキップ: FSCTL_SET_SPARSE を利用できない");
            return;
        }
        file.set_len(1024 * 1024).unwrap();
    }
    {
        use std::io::{Seek, SeekFrom, Write};
        let mut file = fs::OpenOptions::new().write(true).open(&sparse).unwrap();
        file.write_all(&[0x44u8; 4096]).unwrap();
        file.seek(SeekFrom::Start(512 * 1024)).unwrap();
        file.write_all(&[0x33u8; 4096]).unwrap();
        file.sync_all().unwrap();
    }
    let out = scan_with_shared_blocks(sparse_dir.path());
    assert_eq!(out.error_count, 0, "scan errors: {:?}", out.errors);
    let root_node = out.tree.node(out.tree.root);
    let summary = &out.tree.shared_blocks;
    assert!(summary.published, "{:?}", summary.statuses);
    assert!(summary.exact, "{:?}", summary.statuses);
    assert!(!summary.baseline);
    assert_eq!(summary.shared_blocks_once, Some(root_node.total_alloc));

    // resident (1 KiB 以下): extent を持たないため baseline に戻る。
    let resident_dir = temp_dir(&root, "dskr-winf-shared-resident-");
    fs::write(resident_dir.path().join("tiny.txt"), vec![0x11u8; 100]).unwrap();
    let out = scan_with_shared_blocks(resident_dir.path());
    assert_eq!(out.error_count, 0, "scan errors: {:?}", out.errors);
    let root_node = out.tree.node(out.tree.root);
    let summary = &out.tree.shared_blocks;
    assert!(summary.published, "{:?}", summary.statuses);
    assert!(summary.baseline);
    assert!(!summary.exact);
    assert_eq!(summary.shared_blocks_once, Some(root_node.total_alloc));
    assert!(summary
        .statuses
        .contains(&dskr::scan::shared::SharedBlockStatus::UnsupportedExtent));
}

/// ローカル ReFS / NTFS のハードリンクは 1 件のファイルとして共有ブロック集計される。
#[test]
fn shared_blocks_hardlink_is_counted_once_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if platform::is_network_path(&root)
        || !(fs_name.eq_ignore_ascii_case("ReFS") || fs_name.eq_ignore_ascii_case("NTFS"))
    {
        println!("スキップ: ローカル NTFS / ReFS のみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-shared-hardlink-");
    let original = dir.path().join("a-original.bin");
    let link = dir.path().join("b-link.bin");
    {
        let mut file = fs::File::create(&original).unwrap();
        std::io::Write::write_all(&mut file, &vec![0x77u8; 1024 * 1024]).unwrap();
        file.sync_all().unwrap();
    }
    fs::hard_link(&original, &link).expect("hard link creation failed");

    let out = scan_with_shared_blocks(dir.path());
    assert_eq!(out.error_count, 0, "scan errors: {:?}", out.errors);
    let root_node = out.tree.node(out.tree.root);
    let summary = &out.tree.shared_blocks;
    assert!(
        summary.applied && summary.published,
        "{:?}",
        summary.statuses
    );
    if fs_name.eq_ignore_ascii_case("NTFS") {
        assert!(summary.baseline);
        assert!(!summary.exact);
        assert!(summary
            .statuses
            .contains(&dskr::scan::shared::SharedBlockStatus::UnverifiedAddressSpace));
    } else {
        assert!(summary.exact, "{:?}", summary.statuses);
        assert!(!summary.baseline);
    }
    assert_eq!(summary.shared_blocks_once, Some(root_node.total_alloc));
    let values = out.tree.shared_once.as_ref().expect("per-node shared_once");
    assert_eq!(values[out.tree.root as usize], root_node.total_alloc);
}

/// ローカル ReFS で CLI の `--metric shared-once` が exact な値を返す。
#[test]
fn refs_cli_shared_once_metric_is_exact_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !fs_name.eq_ignore_ascii_case("ReFS") || platform::is_network_path(&root) {
        println!("スキップ: ローカル ReFS のみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-shared-cli-");
    let original = dir.path().join("original.bin");
    let clone = dir.path().join("clone.bin");
    let len = 1024 * 1024u64;
    {
        let mut file = fs::File::create(&original).unwrap();
        std::io::Write::write_all(&mut file, &vec![0x5Au8; len as usize]).unwrap();
        file.sync_all().unwrap();
    }
    fs::File::create(&clone).unwrap().set_len(len).unwrap();
    clone_extents(&original, &clone, 0, len).expect("ReFS block clone failed");

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_dskr"))
        .arg(dir.path())
        .args([
            "--no-config",
            "--no-tui",
            "--shared-blocks",
            "--metric",
            "shared-once",
            "--format",
            "json",
            "--color",
            "never",
        ])
        .output()
        .expect("run dskr");
    assert!(
        output.status.success(),
        "dskr failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).expect("parse dskr JSON");
    assert_eq!(json["metric"], "shared-once");
    assert_eq!(json["shared_blocks_exact"], true);
    assert_eq!(json["shared_blocks_baseline"], false);
    let shared_once = json["shared_blocks_once"]
        .as_u64()
        .expect("published shared_blocks_once");
    let allocated = json["tree"]["allocated"].as_u64().unwrap();
    assert!(
        shared_once < allocated,
        "clone was not deduplicated: shared_once={shared_once} allocated={allocated}"
    );
    assert_eq!(json["tree"]["shared_once"].as_u64(), Some(shared_once));
}

/// 置き換え後のファイルが同じメタデータでも、走査時と FileId が異なれば採用しない。
#[test]
fn refs_shared_blocks_rejects_replaced_file_with_same_metadata_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !fs_name.eq_ignore_ascii_case("ReFS") || platform::is_network_path(&root) {
        println!("スキップ: ローカル ReFS のみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-shared-replace-");
    let path = dir.path().join("target.bin");
    let replacement = dir.path().join("replacement.bin");
    let len = 1024 * 1024u64;
    {
        let mut file = fs::File::create(&path).unwrap();
        std::io::Write::write_all(&mut file, &vec![0x5Au8; len as usize]).unwrap();
        file.sync_all().unwrap();
    }
    let old_md = fs::symlink_metadata(&path).unwrap();
    let old_info = platform::file_size_info(&old_md, &path, true, true, true);
    assert!(old_info.alloc_exact, "走査時の割当サイズが不明");
    let old_id = old_info.id.expect("ReFS の走査時 FileId を取得できる");
    assert_eq!(old_id.source, IdentitySource::WindowsFileId128);

    // 置き換え後のファイルに同じサイズ・属性・作成 / 更新時刻を持たせる。
    {
        let mut file = fs::File::create(&replacement).unwrap();
        std::io::Write::write_all(&mut file, &vec![0xA5u8; len as usize]).unwrap();
        file.sync_all().unwrap();
    }
    set_creation_and_write_time(
        &replacement,
        old_md.creation_time(),
        old_md.last_write_time(),
    );
    let new_md = fs::symlink_metadata(&replacement).unwrap();
    assert_eq!(new_md.len(), old_md.len());
    assert_eq!(new_md.file_attributes(), old_md.file_attributes());
    assert_eq!(new_md.creation_time(), old_md.creation_time());
    assert_eq!(new_md.last_write_time(), old_md.last_write_time());
    let new_id = platform::file_id(&new_md, &replacement, false).expect("置き換え後の FileId");
    assert_ne!(new_id, old_id, "置き換え後の FileId が同じ");

    fs::remove_file(&path).unwrap();
    fs::rename(&replacement, &path).unwrap();

    let limits = SharedBlockLimits::default();
    let collected = shared_windows::collect_shared_file(
        &path,
        &old_md,
        Some(old_id),
        old_info.alloc,
        limits.max_ranges_per_file,
    );
    assert_eq!(collected.capability, SharedCapability::CanShare);
    assert_eq!(collected.status, Some(SharedBlockStatus::ChangedDuringScan));
    assert!(collected.ranges.is_empty(), "置き換え後の範囲を採用した");

    // 同じ走査時 FileId なら従来どおり計測できる。
    let current_md = fs::symlink_metadata(&path).unwrap();
    let current_info = platform::file_size_info(&current_md, &path, true, true, true);
    let current_id = platform::file_id(&current_md, &path, false).expect("現在の FileId");
    let collected = shared_windows::collect_shared_file(
        &path,
        &current_md,
        Some(current_id),
        current_info.alloc,
        limits.max_ranges_per_file,
    );
    assert_eq!(collected.status, None);
    assert!(!collected.ranges.is_empty());
}

/// 走査時 FileId を取得できない場合は共有ブロック計測に採用しない。
#[test]
fn refs_shared_blocks_rejects_missing_scan_file_id_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if !fs_name.eq_ignore_ascii_case("ReFS") || platform::is_network_path(&root) {
        println!("スキップ: ローカル ReFS のみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-shared-noid-");
    let file = dir.path().join("noid.bin");
    fs::write(&file, vec![0x33u8; 64 * 1024]).unwrap();
    let md = fs::symlink_metadata(&file).unwrap();
    let info = platform::file_size_info(&md, &file, true, true, true);
    assert!(info.alloc_exact);
    assert!(info.id.is_some());

    let limits = SharedBlockLimits::default();
    let collected = shared_windows::collect_shared_file(
        &file,
        &md,
        None,
        info.alloc,
        limits.max_ranges_per_file,
    );
    assert_eq!(collected.capability, SharedCapability::CanShare);
    assert_eq!(collected.status, Some(SharedBlockStatus::QueryFailed));
    assert!(collected.ranges.is_empty());
}

/// ReFS 以外の共有ブロック分類と既存の計測経路に影響しない。
#[test]
fn shared_blocks_scan_identity_does_not_change_non_refs_classification_on_test_volume() {
    let Some((root, fs_name)) = test_root() else {
        return;
    };
    if platform::is_network_path(&root) {
        println!("スキップ: ローカルボリュームのみ対象");
        return;
    }
    let dir = temp_dir(&root, "dskr-winf-shared-nonrefs-");
    let file = dir.path().join("file.bin");
    fs::write(&file, vec![0x77u8; 64 * 1024]).unwrap();
    let md = fs::symlink_metadata(&file).unwrap();
    let info = platform::file_size_info(&md, &file, true, true, true);
    assert!(info.alloc_exact);

    let limits = SharedBlockLimits::default();
    let collected = shared_windows::collect_shared_file(
        &file,
        &md,
        None,
        info.alloc,
        limits.max_ranges_per_file,
    );
    if fs_name.eq_ignore_ascii_case("NTFS") {
        assert_eq!(collected.capability, SharedCapability::Optional);
        assert_eq!(
            collected.status,
            Some(SharedBlockStatus::UnverifiedAddressSpace)
        );
    } else if fs_name.eq_ignore_ascii_case("exFAT") || fs_name.eq_ignore_ascii_case("FAT32") {
        assert_eq!(collected.capability, SharedCapability::CannotShare);
        assert_eq!(collected.status, None);
    } else if fs_name.eq_ignore_ascii_case("ReFS") {
        assert_eq!(collected.capability, SharedCapability::CanShare);
        assert_eq!(collected.status, Some(SharedBlockStatus::QueryFailed));
    } else {
        println!("スキップ: 未対応のファイルシステム {fs_name}");
        return;
    }
    assert!(collected.ranges.is_empty());
}

/// テスト用に作成 / 最終書き込み時刻を指定値へ設定する。
fn set_creation_and_write_time(path: &Path, creation: u64, last_write: u64) {
    let file = fs::OpenOptions::new().write(true).open(path).unwrap();
    let filetime = |ticks: u64| FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let creation = filetime(creation);
    let last_write = filetime(last_write);
    let ok = unsafe {
        SetFileTime(
            file.as_raw_handle() as HANDLE,
            &creation,
            std::ptr::null(),
            &last_write,
        )
    };
    assert_ne!(
        ok,
        0,
        "SetFileTime failed: {}",
        std::io::Error::last_os_error()
    );
}
