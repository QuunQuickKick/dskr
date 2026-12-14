//! ntfs-3g の FUSE 分類と削除可否の実機テスト。
//!
//! `DSKR_FUSE_BLOCK` と `DSKR_FUSE_IMAGE` が設定されているときだけ実行する。
//! block は `/dev/*` 上の ntfs-3g (Local)、image はイメージファイル直マウント
//! (Unknown) を指す。未設定の通常の `cargo test` では何もしない。

#![cfg(target_os = "linux")]

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use dskr::delete::{remove_target, DeleteError, DeleteReason};
use dskr::recursive_delete::{assess, RecursiveDeleteOptions, RecursiveDeleteRisk};
use dskr::scan::engine::{Control, EngineConfig, Progress};
use dskr::scan::node::FileId;
use dskr::scan::platform::{self, FsClass};
use dskr::scan::{run, NodeKind, ScanOutcome, MAX_NODES_DEFAULT};

fn paths() -> Option<(PathBuf, PathBuf)> {
    let block = std::env::var_os("DSKR_FUSE_BLOCK")?;
    let image = std::env::var_os("DSKR_FUSE_IMAGE")?;
    Some((PathBuf::from(block), PathBuf::from(image)))
}

fn scan(root: &std::path::Path) -> ScanOutcome {
    let cfg = EngineConfig {
        root: root.to_path_buf(),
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
        want_allocated: true,
        shared_blocks: false,
        want_identity: true,
        skip_pseudo: false,
        network: false,
        root_is_network: false,
        allow_network_delete: false,
        local_only: false,
    };
    run(cfg, Arc::new(Progress::new()), Arc::new(Control::new()))
}

fn child(out: &ScanOutcome, name: &str) -> u32 {
    out.tree
        .children(out.tree.root)
        .iter()
        .copied()
        .find(|&i| out.tree.name(i) == std::ffi::OsStr::new(name))
        .expect("子ノードがある")
}

#[test]
fn block_backed_fuse_is_local_and_deletable() {
    let Some((block, _)) = paths() else {
        return;
    };
    if !block.exists() {
        return;
    }

    assert_eq!(platform::classify_fs(&block).class, FsClass::Local);
    assert!(!platform::classify_fs(&block).local_only_network);

    let file = block.join("linux-fuse-test.txt");
    fs::write(&file, b"x").unwrap();
    let out = scan(&block);
    let idx = child(&out, "linux-fuse-test.txt");
    assert!(out.tree.id(idx).is_known(), "Local では ID を収集する");

    remove_target(&file, NodeKind::File, out.tree.id(idx), false, false)
        .expect("block-backed ntfs-3g の通常削除に成功する");
    assert!(!file.exists());
}

#[test]
fn image_backed_fuse_is_unknown_and_refused() {
    let Some((_, image)) = paths() else {
        return;
    };
    if !image.exists() {
        return;
    }

    let info = platform::classify_fs(&image);
    assert_eq!(info.class, FsClass::Unknown);
    assert!(info.local_only_network);

    let file = image.join("linux-fuse-test.txt");
    let sub = image.join("linux-fuse-sub");
    fs::write(&file, b"x").unwrap();
    fs::create_dir_all(&sub).unwrap();

    let out = scan(&image);
    let idx = child(&out, "linux-fuse-test.txt");
    assert!(!out.tree.id(idx).is_known(), "Unknown では ID を収集しない");

    let err = remove_target(&file, NodeKind::File, FileId::UNKNOWN, false, false).unwrap_err();
    assert!(
        matches!(err, DeleteError::Refused(DeleteReason::ScanFileIdMissing)),
        "{err:?}"
    );
    assert!(file.exists());

    let sub_idx = child(&out, "linux-fuse-sub");
    let assessment = assess(
        &sub,
        sub_idx,
        &out.tree,
        &out,
        RecursiveDeleteOptions::default(),
        false,
        false,
    );
    assert!(assessment.block.is_none(), "{:?}", assessment.block);
    assert!(assessment
        .risks
        .contains(&RecursiveDeleteRisk::NetworkOrUnknown));

    let _ = fs::remove_file(&file);
    let _ = fs::remove_dir(&sub);
}
