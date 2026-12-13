//! 表示・ソートに使うサイズ指標。
//!
//! `allocated` と `logical` は Node の集計値、`shared_once` は
//! `Tree.shared_once` のノード値を使う。

use crate::scan::node::Tree;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metric {
    Allocated,
    Logical,
    SharedOnce,
}

impl Metric {
    /// 機械処理用の値。
    pub fn code(self) -> &'static str {
        match self {
            Metric::Allocated => "allocated",
            Metric::Logical => "logical",
            Metric::SharedOnce => "shared-once",
        }
    }
}

/// 指定ノードの指標値を返す。
///
/// `SharedOnce` は `--shared-blocks` が公開できた場合だけ意味を持つ。
/// 未適用・未公開の場合は 0 を返す。
pub fn node_size(tree: &Tree, idx: u32, metric: Metric) -> u64 {
    match metric {
        Metric::Allocated => tree.node(idx).total_alloc,
        Metric::Logical => tree.node(idx).total_logical,
        Metric::SharedOnce => tree
            .shared_once
            .as_ref()
            .and_then(|values| values.get(idx as usize))
            .copied()
            .unwrap_or(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::node::{Node, Tree};
    use std::ffi::OsStr;

    #[test]
    fn shared_once_uses_the_parallel_tree_values() {
        let mut tree = Tree::with_root(OsStr::new("root"), 0);
        let child = tree
            .push_child_capped(0, OsStr::new("a"), Node::file(0, 1, 10, 20, 0), 100)
            .unwrap();
        assert_eq!(node_size(&tree, child, Metric::Allocated), 10);
        assert_eq!(node_size(&tree, child, Metric::Logical), 20);
        assert_eq!(node_size(&tree, child, Metric::SharedOnce), 0);
        tree.shared_once = Some(vec![0, 5]);
        assert_eq!(node_size(&tree, child, Metric::SharedOnce), 5);
    }

    #[test]
    fn codes_are_stable() {
        assert_eq!(Metric::Allocated.code(), "allocated");
        assert_eq!(Metric::Logical.code(), "logical");
        assert_eq!(Metric::SharedOnce.code(), "shared-once");
    }
}
