//! `probe` feature 限定の SMB 通常ファイル削除テスト。
//!
//! `DSKR_DELETE_PROBE_DIR` に指定した専用テストフォルダ内で、一意な
//! 一時ファイルを作成し、ハンドルベースの削除だけを試す。通常ビルドには
//! 公開されず、ネットワーク削除も有効化しない。

#![cfg(all(windows, feature = "probe", debug_assertions))]

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use dskr::delete::{remove_file_for_probe, DeleteError};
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
