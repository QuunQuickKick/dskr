use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use dskr::scan::engine::{run, Control, EngineConfig, Progress, MAX_NODES_DEFAULT};
use dskr::scan::node::Tree;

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
        allow_network_delete: false,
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

    if !cfg!(any(target_os = "linux", windows)) {
        assert!(!summary.published);
        assert_eq!(summary.shared_blocks_once, None);
        assert!(summary
            .statuses
            .contains(&dskr::scan::shared::SharedBlockStatus::UnsupportedPlatform));
        return;
    }

    assert!(summary.applied);
    #[cfg(windows)]
    if dskr::scan::platform::filesystem_name(dir.path())
        .is_some_and(|name| name.eq_ignore_ascii_case("NTFS"))
    {
        assert!(summary.published);
        assert!(summary.baseline);
        assert!(!summary.exact);
        assert_eq!(summary.shared_blocks_once, Some(root.total_alloc));
        assert!(summary
            .statuses
            .contains(&dskr::scan::shared::SharedBlockStatus::UnverifiedAddressSpace));
    }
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

/// ルートからの相対パスごとに `(total_alloc, total_logical)` を集計する。
///
/// `Tree::nodes` の並び順は、並列ワーカーが子ディレクトリを処理する順序に
/// 依存して走査ごとに変わり得る。2 回の走査を添字で zip 比較すると
/// 別ノード同士を比べてしまうため、パスをキーにして比較する。
fn node_totals(tree: &Tree) -> BTreeMap<PathBuf, (u64, u64)> {
    fn walk(tree: &Tree, idx: u32, path: &mut PathBuf, out: &mut BTreeMap<PathBuf, (u64, u64)>) {
        let node = tree.node(idx);
        out.insert(path.clone(), (node.total_alloc, node.total_logical));
        for &child in tree.children(idx) {
            path.push(tree.name(child));
            walk(tree, child, path, out);
            path.pop();
        }
    }

    let mut out = BTreeMap::new();
    let mut path = PathBuf::new();
    walk(tree, tree.root, &mut path, &mut out);
    out
}

/// `--shared-blocks` は allocated / logical を変えないこと。
#[test]
fn shared_blocks_do_not_change_allocated_or_logical() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.bin"), vec![0x5au8; 8192]).unwrap();
    std::fs::write(dir.path().join("b.bin"), vec![0xa5u8; 4096]).unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/c.bin"), vec![0x11u8; 16384]).unwrap();

    let mut plain_cfg = cfg(dir.path());
    plain_cfg.shared_blocks = false;
    let plain = run(
        plain_cfg,
        Arc::new(Progress::new()),
        Arc::new(Control::new()),
    );
    let shared = run(
        cfg(dir.path()),
        Arc::new(Progress::new()),
        Arc::new(Control::new()),
    );

    assert_eq!(
        plain.tree.node(plain.tree.root).total_alloc,
        shared.tree.node(shared.tree.root).total_alloc
    );
    assert_eq!(
        plain.tree.node(plain.tree.root).total_logical,
        shared.tree.node(shared.tree.root).total_logical
    );
    let plain_totals = node_totals(&plain.tree);
    let shared_totals = node_totals(&shared.tree);
    // 子ディレクトリの走査完了とルートのバッチ登録は並列に進むため、
    // `Tree::nodes` の並び順は 2 回の走査で一致するとは限らない。
    // パス単位で比較し、走査順に依存しないことを確認する。
    assert_eq!(plain_totals, shared_totals);

    // 比較が空振りしていないことを、フィクスチャのノードと logical 値で確認する。
    let expected = [
        (PathBuf::new(), 8192 + 4096 + 16384),
        (PathBuf::from("a.bin"), 8192),
        (PathBuf::from("b.bin"), 4096),
        (PathBuf::from("sub"), 16384),
        (PathBuf::from("sub").join("c.bin"), 16384),
    ];
    assert_eq!(plain_totals.len(), expected.len());
    for (path, logical) in expected {
        let (_, actual_logical) = plain_totals
            .get(&path)
            .unwrap_or_else(|| panic!("missing fixture node: {path:?}"));
        assert_eq!(*actual_logical, logical, "{path:?}");
    }
    // `--shared-blocks` の有効・無効で allocated / logical の値が変わらないことは、
    // 同じパス集合の `(total_alloc, total_logical)` を上で比較している。
}
