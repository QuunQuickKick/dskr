//! マウント境界を越えて削除しないことの実機テスト。
//!
//! CI が tmpfs / bind mount を準備したときだけ実行する。環境変数が
//! ない通常の `cargo test` では何もしない。

#![cfg(target_os = "linux")]

use std::path::PathBuf;
use std::time::Duration;

use dskr::delete::{remove_target, DeleteError, DeleteReason};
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
fn read_only_mount_is_refused_for_normal_delete() {
    let Some(root) = std::env::var_os("DSKR_MOUNT_TEST_ROOT") else {
        return;
    };
    let root = PathBuf::from(root);
    for name in ["read_only", "ro_bind"] {
        let file = root.join(name).join("keep.txt");
        if !file.exists() {
            continue;
        }
        let err = remove_target(&file, NodeKind::File, id_of(&file), false, false).unwrap_err();
        assert!(
            matches!(err, DeleteError::Refused(DeleteReason::ReadOnlyFilesystem)),
            "{name}: {err:?}"
        );
        assert!(
            file.exists(),
            "{name}: 読み取り専用マウントのファイルが削除された"
        );
    }
}

#[test]
fn read_only_mount_is_refused_for_recursive_delete() {
    let Some(root) = std::env::var_os("DSKR_MOUNT_TEST_ROOT") else {
        return;
    };
    let root = PathBuf::from(root);
    for name in ["read_only", "ro_bind"] {
        let ro = root.join(name);
        let sub = ro.join("sub");
        if !sub.exists() {
            continue;
        }

        let outcome = dir_outcome(&ro, "sub");
        let child = outcome.tree.node(outcome.tree.root).children[0];
        let assessment = assess(
            &sub,
            child,
            &outcome.tree,
            &outcome,
            RecursiveDeleteOptions::default(),
            false,
            false,
        );
        assert_eq!(
            assessment.block,
            Some(RecursiveDeleteBlock::ReadOnlyFilesystem),
            "{name}"
        );
    }
}

#[test]
fn mount_point_under_unwritable_parent_is_refused_as_mount_point() {
    let Some(root) = std::env::var_os("DSKR_MOUNT_TEST_ROOT") else {
        return;
    };
    let root = PathBuf::from(root);
    let mounted = root.join("locked").join("empty_mount");
    if !mounted.exists() {
        return;
    }

    let err = remove_target(&mounted, NodeKind::Dir, id_of(&mounted), false, false).unwrap_err();
    assert!(
        matches!(err, DeleteError::Refused(DeleteReason::MountBusy)),
        "親の権限不足がマウントポイント判定より先に返った: {err:?}"
    );
    assert!(mounted.exists(), "マウントポイントが削除された");
}

fn dir_outcome(root: &std::path::Path, name: &str) -> ScanOutcome {
    let mut tree = Tree::with_root(root.as_os_str().to_owned(), 0);
    tree.push_child_capped(0, Node::dir(name.into(), 0, 1, 0), 100)
        .unwrap();
    tree.aggregate();
    ScanOutcome {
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
        root: root.to_path_buf(),
    }
}

#[test]
fn recursive_delete_reports_mount_point_failure() {
    let Some(root) = std::env::var_os("DSKR_MOUNT_TEST_ROOT") else {
        return;
    };
    let root = PathBuf::from(root);
    let victim = root.join("recursive_victim");
    let mounted = victim.join("mnt");
    if !mounted.exists() {
        return;
    }

    // Unix の C 相当: マウント先の内容が削除される場合があるが、走査順に
    // よってはマウントポイントの削除失敗で中断し、内容が残る。
    let result = remove_tree(&victim);

    assert!(result.is_err(), "マウントポイントを含む削除が成功した");
    assert!(victim.exists(), "削除ルートが消えている");
    assert!(mounted.exists(), "マウントポイントが消えている");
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
