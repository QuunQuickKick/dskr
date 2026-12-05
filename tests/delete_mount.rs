//! マウント境界を越えて削除しないことの実機テスト。
//!
//! CI が tmpfs / bind mount を準備したときだけ実行する。環境変数が
//! ない通常の `cargo test` では何もしない。

#![cfg(target_os = "linux")]

use std::path::PathBuf;
use std::time::Duration;

use dskr::delete::{remove_target, DeleteError};
use dskr::recursive_delete::{assess, remove_tree, RecursiveDeleteBlock, RecursiveDeleteOptions};
use dskr::scan::node::NodeKind;
use dskr::scan::platform;
use dskr::scan::{Node, ScanOutcome, Tree};

fn id_of(path: &std::path::Path) -> dskr::scan::node::FileId {
    let md = std::fs::symlink_metadata(path).expect("メタデータを取得できる");
    platform::file_id(&md, path, false).expect("ファイル ID を取得できる")
}

#[test]
fn mount_boundaries_are_not_crossed() {
    let Some(root) = std::env::var_os("DSKR_MOUNT_TEST_ROOT") else {
        return;
    };
    let root = PathBuf::from(root);
    let parent = root.join("parent");
    if !parent.exists() {
        return;
    }

    // マウントポイントを含むディレクトリは非空なので、再帰削除しない。
    let err = remove_target(&parent, NodeKind::Dir, id_of(&parent), false, false).unwrap_err();
    assert!(matches!(err, DeleteError::Refused(_)), "{err:?}");
    assert!(
        parent.join("with_file").join("keep.txt").exists(),
        "tmpfs 上のファイルが削除された"
    );
    assert!(
        parent.join("bind_mnt").join("keep.txt").exists(),
        "bind mount 上のファイルが削除された"
    );

    // 空のマウントポイント自体も削除しない。
    let empty = parent.join("empty_mount");
    if empty.exists() {
        let err = remove_target(&empty, NodeKind::Dir, id_of(&empty), false, false).unwrap_err();
        assert!(
            err.contains("マウントポイント") || err.contains("空ではない"),
            "{err}"
        );
        assert!(empty.exists(), "マウントポイントが削除された");
    }
}

#[test]
fn recursive_delete_crosses_mount_and_reports_failure() {
    let Some(root) = std::env::var_os("DSKR_MOUNT_TEST_ROOT") else {
        return;
    };
    let root = PathBuf::from(root);
    let victim = root.join("recursive_victim");
    let mounted = victim.join("mnt");
    if !mounted.exists() {
        return;
    }

    // Unix の C: マウント先の内容は削除され、マウントポイント自体は残る。
    let result = remove_tree(&victim);

    assert!(result.is_err(), "マウントポイントを含む削除が成功した");
    // マウント先の内容は削除されるが、同じ階層の通常ファイルが残ることは
    // ある (走査順によってはマウントポイントで中断する)。
    assert!(victim.exists(), "削除ルートが消えている");
    assert!(mounted.exists(), "マウントポイントが消えている");
    assert!(
        !mounted.join("keep.txt").exists(),
        "マウント先の内容が削除されていない"
    );
}

#[test]
fn bind_mount_root_is_refused_by_recursive_delete() {
    let Some(root) = std::env::var_os("DSKR_MOUNT_TEST_ROOT") else {
        return;
    };
    let root = PathBuf::from(root);
    let bind = root.join("parent").join("bind_mnt");
    if !bind.exists() {
        return;
    }

    let mut tree = Tree::with_root(bind.as_os_str().to_owned(), 0);
    tree.push_child_capped(0, Node::dir("victim".into(), 0, 1, 0), 100)
        .unwrap();
    tree.aggregate();
    let outcome = ScanOutcome {
        tree,
        errors: Vec::new(),
        hardlink_groups: Default::default(),
        truncated: false,
        cancelled: false,
        entries: 1,
        dirs: 1,
        error_count: 0,
        bytes_alloc: 0,
        bytes_logical: 0,
        elapsed: Duration::from_millis(1),
        root: bind.clone(),
    };
    let victim = outcome.tree.node(outcome.tree.root).children[0];

    let assessment = assess(
        &bind,
        victim,
        &outcome.tree,
        &outcome,
        RecursiveDeleteOptions::default(),
        false,
        false,
    );
    assert_eq!(
        assessment.block,
        Some(RecursiveDeleteBlock::MountPointTarget)
    );
}
