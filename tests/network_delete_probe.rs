//! `probe` feature 限定の SMB 通常ファイル削除テスト。
//!
//! `DSKR_DELETE_PROBE_DIR` に指定した専用テストフォルダ内で、一意な
//! 一時ファイルを作成し、ハンドルベースの削除だけを試す。通常ビルドには
//! 公開されない。opt-in なし / ありの公開削除経路も同じフォルダで検証する。
//! 共有違反と pending delete（別ハンドルが開いている状態）も確認する。
//! ReFS 共有ではハンドルベース削除が `unsupported_fs` で拒否され、対象が
//! 残ることを明示的に確認する。出力には共有パスや FileId の実値を含めない。

#![cfg(all(windows, feature = "probe", debug_assertions))]
#![allow(clippy::permissions_set_readonly_false)]

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use dskr::delete::{
    remove_empty_dir_for_probe, remove_file_for_probe, remove_target_with_options, DeleteError,
    DeleteState,
};
use dskr::recursive_delete::remove_tree;
use dskr::scan::engine::{Control, EngineConfig, Progress};
use dskr::scan::node::{FileId, NodeKind};
use dskr::scan::{platform, run, MAX_NODES_DEFAULT};

const FILE_SHARE_READ: u32 = 0x1;
const FILE_SHARE_WRITE: u32 = 0x2;
const FILE_SHARE_DELETE: u32 = 0x4;

fn probe_dir() -> Option<PathBuf> {
    let dir = std::env::var_os("DSKR_DELETE_PROBE_DIR").map(PathBuf::from)?;
    if !dir.is_dir() {
        return None;
    }
    // ローカルパスを指定した場合、opt-in なしの削除テストがローカルファイルを
    // 消してしまう。ネットワークパスだけを対象にする。
    if !platform::is_network_path(&dir) {
        println!("skip: DSKR_DELETE_PROBE_DIR is not a network path");
        return None;
    }
    Some(dir)
}

fn unique_name() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("dskr-delete-probe-{}-{nanos}.txt", std::process::id())
}

/// 対象が ReFS 共有か。FS 名を取得できない場合は ReFS とみなさない。
fn is_refs_target(path: &Path) -> bool {
    platform::filesystem_name(path).is_some_and(|name| name.eq_ignore_ascii_case("ReFS"))
}

/// 削除エラーを状態と reason code だけで要約する。
fn describe_error(e: &DeleteError) -> String {
    format!("Err(state={:?}, code={})", e.state(), e.code())
}

/// ログに共有パスや FileId を出さないための要約。
///
/// `DeleteError` の Debug には `NotFound { path }` などで実パスが含まれ得る。
/// 状態と reason code だけを表示する。
fn describe(result: &Result<(), DeleteError>) -> String {
    match result {
        Ok(()) => "Ok(())".to_string(),
        Err(e) => describe_error(e),
    }
}

/// `remove_tree` の結果をパスを含めず要約する。
fn describe_io(result: &std::io::Result<()>) -> String {
    match result {
        Ok(()) => "Ok(())".to_string(),
        Err(e) => format!(
            "Err(kind={:?}, raw_os_error={:?})",
            e.kind(),
            e.raw_os_error()
        ),
    }
}

#[test]
fn handle_based_normal_file_delete_on_probe_volume() {
    let Some(dir) = probe_dir() else {
        return;
    };
    let file = dir.join(unique_name());
    let mut handle = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
        .expect("create probe file without overwriting");
    handle.write_all(b"dskr").expect("write probe file");
    drop(handle);

    let md = fs::symlink_metadata(&file).expect("metadata");
    let link_like = md.file_type().is_symlink() || platform::is_reparse_point(&md);
    let id = platform::file_id(&md, &file, link_like).unwrap_or(FileId::UNKNOWN);
    let result = remove_file_for_probe(&file, id);
    println!("SMB normal-file delete probe: {}", describe(&result));

    if is_refs_target(&file) {
        match result {
            Err(e) if e.code() == "unsupported_fs" => {
                assert!(file.exists(), "拒否されたのにファイルが消えています");
            }
            other => {
                let _ = fs::remove_file(&file);
                panic!(
                    "ReFS の通常ファイル削除は unsupported_fs で拒否されるべきです: {}",
                    describe(&other)
                );
            }
        }
        let _ = fs::remove_file(&file);
    } else {
        match result {
            Ok(()) => assert!(!file.exists(), "成功したのにファイルが残っています"),
            Err(e) => {
                let _ = fs::remove_file(&file);
                panic!(
                    "SMB normal-file delete probe failed: {}",
                    describe_error(&e)
                );
            }
        }
    }
}

#[test]
fn handle_based_empty_directory_delete_on_probe_volume() {
    let Some(dir) = probe_dir() else {
        return;
    };
    let victim = dir.join(format!("{}-dir", unique_name()));
    fs::create_dir(&victim).expect("create probe directory");

    let md = fs::symlink_metadata(&victim).expect("metadata");
    let link_like = md.file_type().is_symlink() || platform::is_reparse_point(&md);
    let id = platform::file_id(&md, &victim, link_like).unwrap_or(FileId::UNKNOWN);
    let result = remove_empty_dir_for_probe(&victim, id);
    println!("SMB empty-dir delete probe: {}", describe(&result));

    if is_refs_target(&victim) {
        match result {
            Err(e) if e.code() == "unsupported_fs" => {
                assert!(
                    victim.exists(),
                    "拒否されたのに空ディレクトリが消えています"
                );
            }
            other => {
                let _ = fs::remove_dir(&victim);
                panic!(
                    "ReFS の空ディレクトリ削除は unsupported_fs で拒否されるべきです: {}",
                    describe(&other)
                );
            }
        }
        let _ = fs::remove_dir(&victim);
    } else {
        match result {
            Ok(()) => assert!(!victim.exists(), "成功したのに空ディレクトリが残っています"),
            Err(e) => {
                let _ = fs::remove_dir(&victim);
                panic!("SMB empty-dir delete probe failed: {}", describe_error(&e));
            }
        }
    }
}

#[test]
fn public_empty_directory_delete_on_probe_volume() {
    let Some(dir) = probe_dir() else {
        return;
    };
    let victim = dir.join(format!("{}-public-dir", unique_name()));
    fs::create_dir(&victim).expect("create probe directory");

    let md = fs::symlink_metadata(&victim).expect("metadata");
    let link_like = md.file_type().is_symlink() || platform::is_reparse_point(&md);
    let id = platform::file_id(&md, &victim, link_like).unwrap_or(FileId::UNKNOWN);
    let fs_name = platform::filesystem_name(&victim);
    let result =
        remove_target_with_options(&victim, NodeKind::Dir, id, link_like, false, None, true);
    println!(
        "SMB public empty-dir delete probe (fs={}): {}",
        fs_name.as_deref().unwrap_or(""),
        describe(&result)
    );

    let is_ntfs = fs_name
        .as_deref()
        .is_some_and(|name| name.eq_ignore_ascii_case("NTFS"));
    if is_ntfs {
        match result {
            Ok(()) => assert!(!victim.exists(), "成功したのに空ディレクトリが残っています"),
            Err(e) => {
                let _ = fs::remove_dir(&victim);
                panic!(
                    "SMB public empty-dir delete probe failed: {}",
                    describe_error(&e)
                );
            }
        }
    } else {
        match result {
            Err(e) if e.code() == "unsupported_fs" => {
                assert_eq!(e.state(), DeleteState::Refused, "{}", describe_error(&e));
                assert!(
                    victim.exists(),
                    "拒否されたのに空ディレクトリが消えています"
                );
            }
            Err(e) if fs_name.is_none() && e.code() == "capability_unavailable" => {
                assert_eq!(e.state(), DeleteState::Refused, "{}", describe_error(&e));
                assert!(
                    victim.exists(),
                    "拒否されたのに空ディレクトリが消えています"
                );
            }
            other => {
                let _ = fs::remove_dir(&victim);
                panic!(
                    "非 NTFS の公開空ディレクトリ削除は拒否されるべきです: {}",
                    describe(&other)
                );
            }
        }
        let _ = fs::remove_dir(&victim);
    }
}

#[test]
fn non_empty_directory_is_not_deleted_by_probe() {
    let Some(dir) = probe_dir() else {
        return;
    };
    let victim = dir.join(format!("{}-nonempty", unique_name()));
    fs::create_dir(&victim).expect("create probe directory");
    let child = victim.join("child.txt");
    fs::write(&child, b"x").expect("create child");

    let md = fs::symlink_metadata(&victim).expect("metadata");
    let link_like = md.file_type().is_symlink() || platform::is_reparse_point(&md);
    let id = platform::file_id(&md, &victim, link_like).unwrap_or(FileId::UNKNOWN);
    let result = remove_empty_dir_for_probe(&victim, id);
    println!("SMB non-empty-dir delete probe: {}", describe(&result));

    match result {
        Err(DeleteError::Refused(_)) => {
            assert!(victim.exists(), "拒否されたのにディレクトリが消えています");
            assert!(child.exists(), "拒否されたのに子ファイルが消えています");
        }
        other => panic!(
            "非空ディレクトリが拒否されませんでした: {}",
            describe(&other)
        ),
    }

    let _ = fs::remove_file(&child);
    let _ = fs::remove_dir(&victim);
}

#[test]
fn read_only_file_is_not_deleted_by_probe() {
    let Some(dir) = probe_dir() else {
        return;
    };
    let file = dir.join(unique_name());
    let mut handle = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
        .expect("create probe file");
    handle.write_all(b"dskr").expect("write probe file");
    drop(handle);

    let mut permissions = fs::metadata(&file).expect("metadata").permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&file, permissions).expect("set read-only");

    // Samba 共有では Windows の DOS read-only 属性が設定されないことがある。
    // 実際に属性が付いた場合だけ、削除拒否を要求する。
    let attributes = fs::symlink_metadata(&file)
        .expect("metadata")
        .file_attributes();
    if attributes & 0x1 == 0 {
        println!("skip: read-only attribute was not applied on this share");
        let mut permissions = fs::metadata(&file).expect("metadata").permissions();
        permissions.set_readonly(false);
        let _ = fs::set_permissions(&file, permissions);
        let _ = fs::remove_file(&file);
        return;
    }

    let md = fs::symlink_metadata(&file).expect("metadata");
    let link_like = md.file_type().is_symlink() || platform::is_reparse_point(&md);
    let id = platform::file_id(&md, &file, link_like).unwrap_or(FileId::UNKNOWN);
    let result = remove_file_for_probe(&file, id);
    println!("SMB read-only file delete probe: {}", describe(&result));

    match result {
        Err(DeleteError::Refused(_)) => {
            assert!(
                file.exists(),
                "拒否されたのに読み取り専用ファイルが消えています"
            );
        }
        other => panic!(
            "読み取り専用ファイルが拒否されませんでした: {}",
            describe(&other)
        ),
    }

    let mut permissions = fs::metadata(&file).expect("metadata").permissions();
    permissions.set_readonly(false);
    let _ = fs::set_permissions(&file, permissions);
    let _ = fs::remove_file(&file);
}

#[test]
fn missing_file_is_not_deleted_by_probe() {
    let Some(dir) = probe_dir() else {
        return;
    };
    let file = dir.join(unique_name());
    let result = remove_file_for_probe(&file, FileId::UNKNOWN);
    assert!(
        matches!(result, Err(DeleteError::Refused(_))),
        "存在しないファイルは拒否される: {}",
        describe(&result)
    );
    assert!(!file.exists());
}

/// 公開削除経路 (`--allow-network-delete` 相当) が SMB 共有で動くことを確認する。
#[test]
fn opt_in_normal_file_delete_on_probe_volume() {
    let Some(dir) = probe_dir() else {
        return;
    };
    let file = dir.join(unique_name());
    let mut handle = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
        .expect("create probe file without overwriting");
    handle.write_all(b"dskr").expect("write probe file");
    drop(handle);

    let md = fs::symlink_metadata(&file).expect("metadata");
    let link_like = md.file_type().is_symlink() || platform::is_reparse_point(&md);
    let id = platform::file_id(&md, &file, link_like).unwrap_or(FileId::UNKNOWN);
    let result =
        remove_target_with_options(&file, NodeKind::File, id, link_like, false, None, true);
    println!("SMB opt-in normal-file delete probe: {}", describe(&result));

    if is_refs_target(&file) {
        match result {
            Err(e) if e.code() == "unsupported_fs" => {
                assert!(file.exists(), "拒否されたのにファイルが消えています");
            }
            other => {
                let _ = fs::remove_file(&file);
                panic!(
                    "ReFS の opt-in 通常ファイル削除は unsupported_fs で拒否されるべきです: {}",
                    describe(&other)
                );
            }
        }
        let _ = fs::remove_file(&file);
    } else {
        match result {
            Ok(()) => assert!(!file.exists(), "成功したのにファイルが残っています"),
            Err(e) => {
                let _ = fs::remove_file(&file);
                panic!(
                    "SMB opt-in normal-file delete probe failed: {}",
                    describe_error(&e)
                );
            }
        }
    }
}

/// サーバー再起動・共有設定変更の最中に公開削除経路を確認する手動プローブ。
///
/// 協調スクリプトが `DSKR_PROBE_INFLIGHT_FILE` に共有上の通常ファイル、
/// `DSKR_PROBE_PAUSE_STAGE` と `DSKR_PROBE_PAUSE_FILE` を指定する。
/// 結果はサーバー側の操作で変わり得るため、ここでは状態と reason code だけを
/// 出力し、最終的なパスの有無と偽成功の判定は協調スクリプトが行う。
#[test]
fn inflight_delete_on_probe_path() {
    let Some(file) = std::env::var_os("DSKR_PROBE_INFLIGHT_FILE").map(PathBuf::from) else {
        return;
    };
    assert!(
        platform::is_network_path(&file),
        "DSKR_PROBE_INFLIGHT_FILE must be a network path"
    );
    let md = fs::symlink_metadata(&file).expect("metadata");
    assert!(md.is_file(), "DSKR_PROBE_INFLIGHT_FILE must be a file");
    let link_like = md.file_type().is_symlink() || platform::is_reparse_point(&md);
    let id = platform::file_id(&md, &file, link_like).unwrap_or(FileId::UNKNOWN);
    let result =
        remove_target_with_options(&file, NodeKind::File, id, link_like, false, None, true);
    println!("SMB inflight delete probe: {}", describe(&result));
}

/// opt-in がない公開削除経路が、ネットワークアクセスより前に拒否することを確認する。
#[test]
fn network_delete_without_opt_in_is_refused() {
    let Some(dir) = probe_dir() else {
        return;
    };
    let file = dir.join(unique_name());
    fs::write(&file, b"dskr").expect("create probe file");

    let md = fs::symlink_metadata(&file).expect("metadata");
    let link_like = md.file_type().is_symlink() || platform::is_reparse_point(&md);
    let id = platform::file_id(&md, &file, link_like).unwrap_or(FileId::UNKNOWN);
    let result =
        remove_target_with_options(&file, NodeKind::File, id, link_like, false, None, false);
    println!(
        "SMB no-opt-in normal-file delete probe: {}",
        describe(&result)
    );

    match result {
        Err(e) if e.code() == "network_delete_disabled" => {
            assert!(file.exists(), "拒否されたのにファイルが消えています");
        }
        other => panic!(
            "opt-in なしのネットワーク削除が拒否されませんでした: {}",
            describe(&other)
        ),
    }

    let _ = fs::remove_file(&file);
}

/// 走査で収集した FileId と親 FileId を使って公開削除経路を実行する。
///
/// TUI と同じ「走査 → ID 収集 → 削除時の照合」を通す。ネットワークルートで
/// ID が収集できなければ削除できないため、その回帰を防ぐ。
#[test]
fn scanned_identity_deletes_on_probe_volume() {
    let Some(dir) = probe_dir() else {
        return;
    };
    let file = dir.join(unique_name());
    fs::write(&file, b"dskr").expect("create probe file");
    let name = file.file_name().expect("file name").to_os_string();

    let cfg = EngineConfig {
        root: dir.clone(),
        follow_links: false,
        one_file_system: false,
        excludes: Vec::new(),
        skip_hidden: false,
        min_size: 0,
        max_depth: None,
        max_nodes: MAX_NODES_DEFAULT,
        threads: 2,
        rate_limit: 0,
        skip_cloud_placeholders: false,
        want_allocated: false,
        shared_blocks: false,
        want_identity: true,
        skip_pseudo: false,
        network: false,
        root_is_network: true,
        allow_network_delete: true,
        local_only: false,
    };
    let out = run(cfg, Arc::new(Progress::new()), Arc::new(Control::new()));
    let idx = out
        .tree
        .children(out.tree.root)
        .iter()
        .copied()
        .find(|&i| out.tree.name(i) == name)
        .expect("probe file in the scan tree");
    let id = out.tree.id(idx);
    assert!(id.is_known(), "走査で FileId を収集できませんでした");
    let parent = out.tree.node(idx).parent;
    let parent_id = out.tree.id(parent);
    assert!(
        parent_id.is_known(),
        "走査で親ディレクトリの FileId を収集できませんでした"
    );

    let kind = out.tree.node(idx).kind;
    let link_like = out.tree.id_link_like(idx);
    let result =
        remove_target_with_options(&file, kind, id, link_like, false, Some(parent_id), true);
    println!("SMB scanned-identity delete probe: {}", describe(&result));

    if is_refs_target(&file) {
        match result {
            Err(e) if e.code() == "unsupported_fs" => {
                assert!(file.exists(), "拒否されたのにファイルが消えています");
            }
            other => {
                let _ = fs::remove_file(&file);
                panic!(
                    "ReFS の走査 ID 削除は unsupported_fs で拒否されるべきです: {}",
                    describe(&other)
                );
            }
        }
        let _ = fs::remove_file(&file);
    } else {
        match result {
            Ok(()) => assert!(!file.exists(), "成功したのにファイルが残っています"),
            Err(e) => {
                let _ = fs::remove_file(&file);
                panic!(
                    "SMB scanned-identity delete probe failed: {}",
                    describe_error(&e)
                );
            }
        }
    }
}

/// 別ハンドルが削除を許可しない共有モードで開いているとき、削除を拒否する。
#[test]
fn sharing_violation_refuses_delete_and_keeps_file() {
    let Some(dir) = probe_dir() else {
        return;
    };
    let file = dir.join(unique_name());
    fs::write(&file, b"dskr").expect("create probe file");

    let holder = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(&file)
        .expect("open probe file without delete sharing");

    let md = fs::symlink_metadata(&file).expect("metadata");
    let link_like = md.file_type().is_symlink() || platform::is_reparse_point(&md);
    let id = platform::file_id(&md, &file, link_like).unwrap_or(FileId::UNKNOWN);
    let result =
        remove_target_with_options(&file, NodeKind::File, id, link_like, false, None, true);
    println!("SMB sharing-violation delete probe: {}", describe(&result));

    match &result {
        Err(e) => assert_eq!(
            e.state(),
            DeleteState::Refused,
            "共有違反は拒否される: {}",
            describe(&result)
        ),
        Ok(()) => panic!("共有違反のファイルが削除されました"),
    }
    assert!(file.exists(), "拒否されたのにファイルが消えています");

    drop(holder);
    let _ = fs::remove_file(&file);
}

/// 別ハンドルが削除を許可して開いているとき、パスが残っているのに成功と
/// 扱わない。ハンドルを閉じた後に削除が完了することを確認する。
///
/// サーバーが名前を即時に外すセマンティクスでは、成功かつパス不在になる。
/// どちらの場合も「成功なのにパスが残る」状態を許さない。
#[test]
fn pending_delete_is_not_reported_while_path_remains() {
    let Some(dir) = probe_dir() else {
        return;
    };
    let file = dir.join(unique_name());
    fs::write(&file, b"dskr").expect("create probe file");

    let holder = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .open(&file)
        .expect("open probe file with delete sharing");

    let md = fs::symlink_metadata(&file).expect("metadata");
    let link_like = md.file_type().is_symlink() || platform::is_reparse_point(&md);
    let id = platform::file_id(&md, &file, link_like).unwrap_or(FileId::UNKNOWN);
    let result =
        remove_target_with_options(&file, NodeKind::File, id, link_like, false, None, true);
    println!("SMB pending-delete probe: {}", describe(&result));

    if is_refs_target(&file) {
        match result {
            Err(e) if e.code() == "unsupported_fs" => {
                assert!(file.exists(), "拒否されたのにファイルが消えています");
            }
            other => {
                drop(holder);
                let _ = fs::remove_file(&file);
                panic!(
                    "ReFS の pending-delete プローブは unsupported_fs で拒否されるべきです: {}",
                    describe(&other)
                );
            }
        }
        drop(holder);
        let _ = fs::remove_file(&file);
        assert!(
            !file.exists(),
            "拒否後の後始末でプローブファイルが消えませんでした"
        );
        return;
    }

    match &result {
        Ok(()) => assert!(
            !file.exists(),
            "成功を返したのに削除保留中のパスが残っています"
        ),
        Err(e) => assert!(
            matches!(e.state(), DeleteState::PendingDelete | DeleteState::Unknown),
            "pending delete は成功扱いせず Unknown 側にする: {}",
            describe(&result)
        ),
    }

    drop(holder);
    let mut gone = false;
    for _ in 0..100 {
        if !file.exists() {
            gone = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if !gone {
        let _ = fs::remove_file(&file);
    }
    assert!(gone, "ハンドル解放後に pending delete が完了しませんでした");
}

/// SMB 共有上の入れ子ディレクトリを OS 標準の再帰削除で削除できることを
/// 確認する。対象外の兄弟ファイルは残る。
#[test]
fn recursive_delete_nested_directory_on_probe_volume() {
    let Some(dir) = probe_dir() else {
        return;
    };
    let victim = dir.join(format!("{}-recursive", unique_name()));
    let nested = victim.join("a").join("b");
    fs::create_dir_all(&nested).expect("create nested probe directory");
    fs::write(victim.join("root.txt"), b"x").expect("create root file");
    fs::write(nested.join("deep.txt"), b"y").expect("create deep file");
    let sibling = dir.join(format!("{}-sibling.txt", unique_name()));
    fs::write(&sibling, b"s").expect("create sibling file");

    let result = remove_tree(&victim);
    println!(
        "SMB recursive nested-dir delete probe: {}",
        describe_io(&result)
    );
    match result {
        Ok(()) => assert!(!victim.exists(), "成功したのにディレクトリが残っています"),
        Err(_) => {
            let _ = remove_tree(&victim);
            let _ = fs::remove_file(&sibling);
            panic!("SMB recursive nested-dir delete failed");
        }
    }
    assert!(sibling.exists(), "対象外の兄弟ファイルが消えています");
    let _ = fs::remove_file(&sibling);
}

/// 読み取り専用ファイルを含むディレクトリの再帰削除を確認する。
///
/// ローカル NTFS / ReFS では削除できるが、検証した SMB NTFS / ReFS 共有では
/// アクセス拒否 (os error 5) で失敗し、内容が残る。どちらの結果でも
/// 「成功を返したのにパスが残る」状態を許さず、失敗時は読み取り専用ファイルと
/// ディレクトリが残ることを確認する。
#[test]
fn recursive_delete_with_read_only_file_on_probe_volume() {
    let Some(dir) = probe_dir() else {
        return;
    };
    let victim = dir.join(format!("{}-recursive-ro", unique_name()));
    let sub = victim.join("sub");
    fs::create_dir_all(&sub).expect("create read-only probe directory");
    let readonly = sub.join("readonly.txt");
    fs::write(&readonly, b"x").expect("create read-only file");
    let mut permissions = fs::metadata(&readonly).expect("metadata").permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&readonly, permissions).expect("set read-only");

    // Samba 共有では DOS read-only 属性が設定されないことがある。
    let attributes = fs::symlink_metadata(&readonly)
        .expect("metadata")
        .file_attributes();
    if attributes & 0x1 == 0 {
        println!("skip: read-only attribute was not applied on this share");
        let _ = remove_tree(&victim);
        assert!(!victim.exists(), "後始末でディレクトリが残っています");
        return;
    }

    let result = remove_tree(&victim);
    println!(
        "SMB recursive read-only delete probe: {}",
        describe_io(&result)
    );
    match &result {
        Ok(()) => assert!(!victim.exists(), "成功したのにディレクトリが残っています"),
        Err(_) => {
            assert!(victim.exists(), "失敗したのにディレクトリが消えています");
            assert!(
                readonly.exists(),
                "失敗したのに読み取り専用ファイルが消えています"
            );
        }
    }

    let mut permissions = fs::metadata(&readonly).expect("metadata").permissions();
    permissions.set_readonly(false);
    let _ = fs::set_permissions(&readonly, permissions);
    let cleanup = remove_tree(&victim);
    assert!(
        cleanup.is_ok(),
        "再帰削除プローブの後始末に失敗しました: {}",
        describe_io(&cleanup)
    );
    assert!(!victim.exists(), "後始末でディレクトリが残っています");
}
