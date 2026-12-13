use std::sync::Arc;

use dskr::scan::engine::{run, Control, EngineConfig, Progress, MAX_NODES_DEFAULT};

fn cfg(root: &std::path::Path) -> EngineConfig {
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

#[test]
fn shared_blocks_outputs_consistent_summary() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.bin"), vec![1u8; 1024]).unwrap();
    std::fs::write(dir.path().join("b.bin"), vec![2u8; 2048]).unwrap();

    let out = run(
        cfg(dir.path()),
        Arc::new(Progress::new()),
        Arc::new(Control::new()),
    );
    let root = out.tree.node(out.tree.root);
    let summary = &out.tree.shared_blocks;

    if !cfg!(target_os = "linux") {
        assert!(!summary.published);
        assert_eq!(summary.shared_blocks_once, None);
        assert!(summary
            .statuses
            .contains(&dskr::scan::shared::SharedBlockStatus::UnsupportedPlatform));
        return;
    }

    assert!(summary.applied);
    if summary.published {
        let value = summary.shared_blocks_once.unwrap();
        assert!(value <= root.total_alloc);
        let values = out.tree.shared_once.as_ref().unwrap();
        assert_eq!(values[out.tree.root as usize], value);
    }
    if summary.exact {
        assert_eq!(summary.shared_blocks_once, Some(root.total_alloc));
        assert!(!summary.baseline);
    }
}

/// ハードリンクは allocated と同じく1回だけ計上されること。
#[cfg(unix)]
#[test]
fn hardlinks_are_not_double_counted_in_shared_once() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("a.bin");
    std::fs::write(&original, vec![0x5au8; 4096]).unwrap();
    std::fs::hard_link(&original, dir.path().join("b.bin")).unwrap();

    let out = run(
        cfg(dir.path()),
        Arc::new(Progress::new()),
        Arc::new(Control::new()),
    );
    let root = out.tree.node(out.tree.root);
    if let Some(value) = out.tree.shared_blocks.shared_blocks_once {
        assert_eq!(value, root.total_alloc, "hardlink must be counted once");
        assert_eq!(
            out.tree
                .shared_once
                .as_ref()
                .map(|values| values[out.tree.root as usize]),
            Some(value)
        );
        let values = out.tree.shared_once.as_ref().unwrap();
        let child = |name: &str| {
            out.tree
                .children(out.tree.root)
                .iter()
                .copied()
                .find(|&idx| out.tree.name(idx) == std::ffi::OsStr::new(name))
                .unwrap()
        };
        // 共有値はパス順の代表 (a.bin) に付き、追加リンク側は 0。
        assert!(values[child("a.bin") as usize] > 0);
        assert_eq!(values[child("b.bin") as usize], 0);
    }
}
