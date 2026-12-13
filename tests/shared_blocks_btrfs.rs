use std::path::Path;
use std::sync::Arc;

use dskr::scan::engine::{run, Control, EngineConfig, Progress, MAX_NODES_DEFAULT};
use dskr::scan::node::{NodeKind, Tree};

fn cfg(root: &Path) -> EngineConfig {
    EngineConfig {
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
        shared_blocks: true,
        want_identity: false,
        skip_pseudo: false,
        network: false,
        root_is_network: false,
        local_only: false,
    }
}

fn find_child(tree: &Tree, parent: u32, name: &str) -> Option<u32> {
    tree.children(parent)
        .iter()
        .copied()
        .find(|&idx| tree.name(idx).to_string_lossy() == name)
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs DSKR_REFLINK_DIR on a mounted Btrfs single-device"]
fn btrfs_full_clone_is_counted_once() {
    let root = std::env::var_os("DSKR_REFLINK_DIR")
        .expect("DSKR_REFLINK_DIR is not set; use scripts/test-shared-blocks.sh");
    let dir = tempfile::Builder::new()
        .tempdir_in(&root)
        .expect("create temp dir on Btrfs");

    let original = dir.path().join("original.bin");
    let clone = dir.path().join("clone.bin");
    let data = vec![0x5au8; 1024 * 1024];
    std::fs::write(&original, &data).unwrap();
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(&original)
        .unwrap();
    file.sync_all().unwrap();
    drop(file);

    let status = std::process::Command::new("cp")
        .arg("--reflink=always")
        .arg(&original)
        .arg(&clone)
        .status()
        .expect("run cp");
    assert!(
        status.success(),
        "cp --reflink=always failed; DSKR_REFLINK_DIR must be Btrfs"
    );

    let out = run(
        cfg(dir.path()),
        Arc::new(Progress::new()),
        Arc::new(Control::new()),
    );
    let summary = &out.tree.shared_blocks;
    assert!(summary.applied, "shared-block accounting was not applied");
    assert!(
        summary.published,
        "shared-block value was not published: {:?}",
        summary.statuses
    );
    assert!(
        !summary.statuses.iter().any(|status| matches!(
            status,
            dskr::scan::shared::SharedBlockStatus::UnsupportedFilesystem
                | dskr::scan::shared::SharedBlockStatus::UnverifiedAddressSpace
                | dskr::scan::shared::SharedBlockStatus::QueryFailed
                | dskr::scan::shared::SharedBlockStatus::UnsupportedExtent
        )),
        "Btrfs profile / FIEMAP failed: {:?}",
        summary.statuses
    );
    assert!(
        !summary.exact,
        "the Btrfs verification gate must keep exact=false until real verification"
    );

    let root_node = out.tree.root;
    let root_total = out.tree.node(root_node).total_alloc;
    let shared_once = summary.shared_blocks_once.unwrap();
    assert!(
        shared_once < root_total,
        "clone was not deduplicated: shared_once={shared_once} total={root_total}"
    );
    assert!(
        out.tree.shared_nodes.len() >= 2,
        "both clone participants must be recorded: {:?}",
        out.tree.shared_nodes
    );

    let values = out.tree.shared_once.as_ref().expect("per-node values");
    let original_idx = find_child(&out.tree, root_node, "original.bin").unwrap();
    let clone_idx = find_child(&out.tree, root_node, "clone.bin").unwrap();
    assert_eq!(
        values[original_idx as usize] + values[clone_idx as usize],
        shared_once
    );
    assert!(
        values[original_idx as usize] > 0 || values[clone_idx as usize] > 0,
        "one clone participant must own the shared blocks"
    );
    assert_eq!(out.tree.node(root_node).kind, NodeKind::Dir, "sanity check");
}
