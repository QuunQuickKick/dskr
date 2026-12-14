//! `probe` feature 限定の SMB 通常ファイル削除テスト。
//!
//! `DSKR_DELETE_PROBE_DIR` に指定した専用テストフォルダ内で、一意な
//! 一時ファイルを作成し、ハンドルベースの削除だけを試す。通常ビルドには
//! 公開されず、ネットワーク削除も有効化しない。

#![cfg(all(windows, feature = "probe", debug_assertions))]
#![allow(clippy::permissions_set_readonly_false)]

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::windows::fs::MetadataExt;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use dskr::delete::{remove_empty_dir_for_probe, remove_file_for_probe, DeleteError};
use dskr::scan::node::FileId;
use dskr::scan::platform;

fn probe_dir() -> Option<PathBuf> {
    let dir = std::env::var_os("DSKR_DELETE_PROBE_DIR").map(PathBuf::from)?;
    dir.is_dir().then_some(dir)
}

fn unique_name() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("dskr-delete-probe-{}-{nanos}.txt", std::process::id())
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
    println!("SMB normal-file delete probe: {result:?}");

    match result {
        Ok(()) => assert!(!file.exists(), "成功したのにファイルが残っています"),
        Err(e) => {
            let _ = fs::remove_file(&file);
            panic!("SMB normal-file delete probe failed: {e:?}");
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
    println!("SMB empty-dir delete probe: {result:?}");

    match result {
        Ok(()) => assert!(!victim.exists(), "成功したのに空ディレクトリが残っています"),
        Err(e) => {
            let _ = fs::remove_dir(&victim);
            panic!("SMB empty-dir delete probe failed: {e:?}");
        }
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
    println!("SMB non-empty-dir delete probe: {result:?}");

    match result {
        Err(DeleteError::Refused(_)) => {
            assert!(victim.exists(), "拒否されたのにディレクトリが消えています");
            assert!(child.exists(), "拒否されたのに子ファイルが消えています");
        }
        other => panic!("非空ディレクトリが拒否されませんでした: {other:?}"),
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
    println!("SMB read-only file delete probe: {result:?}");

    match result {
        Err(DeleteError::Refused(_)) => {
            assert!(
                file.exists(),
                "拒否されたのに読み取り専用ファイルが消えています"
            );
        }
        other => panic!("読み取り専用ファイルが拒否されませんでした: {other:?}"),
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
        "存在しないファイルは拒否される: {result:?}"
    );
    assert!(!file.exists());
}
