#![cfg(target_os = "linux")]

use std::path::Path;
use std::sync::Arc;

use dskr::scan::engine::{run, Control, EngineConfig, Progress, ScanOutcome, MAX_NODES_DEFAULT};
use dskr::scan::node::Tree;
use dskr::scan::shared::SharedBlockSummary;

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
        allow_network_delete: false,
        local_only: false,
    }
}

fn reflink_root() -> std::ffi::OsString {
    std::env::var_os("DSKR_REFLINK_DIR")
        .expect("DSKR_REFLINK_DIR is not set; use scripts/test-shared-blocks.sh")
}

fn tempdir_on_btrfs() -> tempfile::TempDir {
    tempfile::Builder::new()
        .tempdir_in(reflink_root())
        .expect("create temp dir on Btrfs")
}

fn clone_file(src: &Path, dst: &Path) {
    let status = std::process::Command::new("cp")
        .arg("--reflink=always")
        .arg(src)
        .arg(dst)
        .status()
        .expect("run cp");
    assert!(
        status.success(),
        "cp --reflink=always failed; DSKR_REFLINK_DIR must be Btrfs"
    );
}

fn scan(dir: &Path) -> ScanOutcome {
    run(
        cfg(dir),
        Arc::new(Progress::new()),
        Arc::new(Control::new()),
    )
}

fn find_child(tree: &Tree, parent: u32, name: &str) -> Option<u32> {
    tree.children(parent)
        .iter()
        .copied()
        .find(|&idx| tree.name(idx).to_string_lossy() == name)
}

fn find_path(tree: &Tree, parts: &[&str]) -> u32 {
    let mut cur = tree.root;
    for part in parts {
        cur = find_child(tree, cur, part)
            .unwrap_or_else(|| panic!("missing path component {part:?}"));
    }
    cur
}

fn assert_no_unsupported(summary: &SharedBlockSummary) {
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
}

fn assert_dedup(out: &ScanOutcome, paths: &[&[&str]]) {
    let summary = &out.tree.shared_blocks;
    assert!(summary.applied, "shared-block accounting was not applied");
    assert!(
        summary.published,
        "shared-block value was not published: {:?}",
        summary.statuses
    );
    assert_no_unsupported(summary);
    assert!(
        summary.exact,
        "verified Btrfs profile must report exact=true: {:?}",
        summary.statuses
    );

    let root_total = out.tree.node(out.tree.root).total_alloc;
    let shared_once = summary.shared_blocks_once.unwrap();
    assert!(
        shared_once < root_total,
        "clone was not deduplicated: shared_once={shared_once} total={root_total}"
    );
    assert!(
        out.tree.shared_nodes.len() >= paths.len(),
        "clone participants must be recorded: {:?}",
        out.tree.shared_nodes
    );

    let values = out.tree.shared_once.as_ref().expect("per-node values");
    let mut sum = 0u64;
    for path in paths {
        let idx = find_path(&out.tree, path);
        sum = sum.checked_add(values[idx as usize]).unwrap();
    }
    assert_eq!(sum, shared_once, "per-node shared_once must match total");
    assert!(
        paths
            .iter()
            .any(|path| values[find_path(&out.tree, path) as usize] > 0),
        "at least one participant must own the shared blocks"
    );
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs DSKR_REFLINK_DIR on a mounted Btrfs single-device"]
fn btrfs_full_clone_is_counted_once() {
    let dir = tempdir_on_btrfs();
    let original = dir.path().join("original.bin");
    let clone = dir.path().join("clone.bin");
    std::fs::write(&original, vec![0x5au8; 1024 * 1024]).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&original)
        .unwrap()
        .sync_all()
        .unwrap();
    clone_file(&original, &clone);

    let out = scan(dir.path());
    assert_dedup(&out, &[&["original.bin"], &["clone.bin"]]);
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs DSKR_REFLINK_DIR on a mounted Btrfs single-device"]
fn btrfs_partial_rewrite_keeps_private_bytes() {
    use std::io::{Seek, SeekFrom, Write};

    let dir = tempdir_on_btrfs();
    let original = dir.path().join("original.bin");
    let clone = dir.path().join("clone.bin");
    let partial = dir.path().join("partial.bin");
    std::fs::write(&original, vec![0x5au8; 1024 * 1024]).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&original)
        .unwrap()
        .sync_all()
        .unwrap();
    clone_file(&original, &clone);
    clone_file(&original, &partial);

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(&partial)
        .unwrap();
    file.seek(SeekFrom::Start(64 * 1024)).unwrap();
    file.write_all(&[9u8; 4096]).unwrap();
    file.sync_all().unwrap();

    let out = scan(dir.path());
    assert_dedup(&out, &[&["original.bin"], &["clone.bin"], &["partial.bin"]]);
    let summary = &out.tree.shared_blocks;
    let shared_once = summary.shared_blocks_once.unwrap();
    assert!(
        (1024 * 1024..2 * 1024 * 1024).contains(&shared_once),
        "partial rewrite should leave about one file shared: shared_once={shared_once}"
    );
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs DSKR_REFLINK_DIR on a mounted Btrfs single-device"]
fn btrfs_reflink_across_subvolumes_is_counted_once() {
    let dir = tempdir_on_btrfs();
    let sub = dir.path().join("sub");
    let status = std::process::Command::new("btrfs")
        .args(["subvolume", "create"])
        .arg(&sub)
        .status()
        .expect("run btrfs subvolume create");
    assert!(status.success(), "btrfs subvolume create failed");

    let original = sub.join("original.bin");
    let clone = dir.path().join("clone.bin");
    std::fs::write(&original, vec![0x5au8; 1024 * 1024]).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&original)
        .unwrap()
        .sync_all()
        .unwrap();
    clone_file(&original, &clone);

    let out = scan(dir.path());
    assert_dedup(&out, &[&["sub", "original.bin"], &["clone.bin"]]);
}

/// CLI の `--metric shared-once` が実 Btrfs 上でも exact な dedup 値を返すこと。
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs DSKR_REFLINK_DIR on a mounted Btrfs single-device"]
fn btrfs_cli_shared_once_metric_is_exact() {
    let dir = tempdir_on_btrfs();
    let original = dir.path().join("original.bin");
    let clone = dir.path().join("clone.bin");
    std::fs::write(&original, vec![0x5au8; 1024 * 1024]).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&original)
        .unwrap()
        .sync_all()
        .unwrap();
    clone_file(&original, &clone);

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
