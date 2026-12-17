//! 読み取り専用ボリューム上のハンドルベース削除拒否を検証する統合テスト。
//!
//! `DSKR_READONLY_TEST_ROOT` が指す、事前に読み取り専用へ切り替えられた
//! テストボリューム上のフィクスチャに対して実行する。通常の `cargo test`
//! では環境変数が未設定のため何もしない。
#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};

use dskr::delete::{self, DeleteError};
use dskr::scan::node::NodeKind;
use dskr::scan::platform;

fn readonly_fixture_root() -> Option<PathBuf> {
    let root = std::env::var_os("DSKR_READONLY_TEST_ROOT").map(PathBuf::from)?;
    if !root.is_dir() {
        eprintln!("DSKR_READONLY_TEST_ROOT がディレクトリではありません");
        return None;
    }
    Some(root)
}

fn assert_readonly_refusal(result: Result<(), DeleteError>, what: &str) {
    match result {
        Err(err) => {
            assert!(
                matches!(err, DeleteError::Refused(_)),
                "{what}: 拒否ではなく失敗として扱われました: {err:?}"
            );
            assert_eq!(err.code(), "read_only_filesystem", "{what}: {err:?}");
        }
        Ok(()) => panic!("{what}: 読み取り専用ボリューム上で削除が成功しました"),
    }
}

fn id_of(path: &Path) -> (dskr::scan::node::FileId, bool) {
    let md = fs::symlink_metadata(path).expect("fixture metadata");
    let link_like = md.file_type().is_symlink() || platform::is_reparse_point(&md);
    let id = platform::file_id(&md, path, link_like).expect("fixture FileId");
    (id, link_like)
}

#[test]
fn readonly_volume_refuses_handle_based_deletions() {
    let Some(root) = readonly_fixture_root() else {
        return;
    };
    assert!(
        platform::is_read_only_fs(&root),
        "テストボリュームが読み取り専用として検出されません"
    );

    let file = root.join("file.txt");
    let empty = root.join("empty-dir");
    let link = root.join("junction-link");
    let target = root.join("target");

    assert!(file.is_file(), "フィクスチャのファイルがありません");
    assert!(empty.is_dir(), "フィクスチャの空ディレクトリがありません");
    let has_link = fs::symlink_metadata(&link).is_ok();
    if has_link {
        assert!(
            target.join("keep.txt").is_file(),
            "フィクスチャのリンク先がありません"
        );
    } else {
        println!("スキップ: ジャンクションのフィクスチャがありません");
    }

    let (id, link_like) = id_of(&file);
    assert!(!link_like);
    let result = delete::remove_target(&file, NodeKind::File, id, false, false);
    assert_readonly_refusal(result, "通常ファイル");
    assert!(file.is_file(), "拒否された通常ファイルが消えています");

    let (id, link_like) = id_of(&empty);
    assert!(!link_like);
    let result = delete::remove_target(&empty, NodeKind::Dir, id, false, false);
    assert_readonly_refusal(result, "空ディレクトリ");
    assert!(empty.is_dir(), "拒否された空ディレクトリが消えています");

    if has_link {
        let (id, link_like) = id_of(&link);
        assert!(link_like);
        let result = delete::remove_target(&link, NodeKind::Other, id, link_like, false);
        assert_readonly_refusal(result, "ジャンクション");
        assert!(
            fs::symlink_metadata(&link).is_ok(),
            "拒否されたジャンクションが消えています"
        );
        assert!(
            target.join("keep.txt").is_file(),
            "拒否されたのにリンク先のファイルが消えています"
        );
    }
}
