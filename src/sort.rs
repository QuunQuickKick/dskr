use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

use crate::scan::node::Tree;

/// ソート指定のエラー。
///
/// reason code とパラメータだけを持ち、正本 (日本語) の文言は `message()` が
/// 生成する。Locale 別の表示は l10n (`crate::l10n`) が担当する。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SortError {
    /// 未知のソートキー。
    UnknownKey { input: String },
    /// 未知のソート方向。
    UnknownDirection { input: String },
}

impl SortError {
    /// 安定した reason code (英語のスネークケース)。
    pub fn code(&self) -> &'static str {
        match self {
            SortError::UnknownKey { .. } => "unknown_sort_key",
            SortError::UnknownDirection { .. } => "unknown_sort_direction",
        }
    }

    /// 正本 (日本語) の文言。Locale に依存しない固定文言。
    pub fn message(&self) -> String {
        match self {
            SortError::UnknownKey { input } => {
                format!("未知のソートキーです: {input} (size|name|count|mtime)")
            }
            SortError::UnknownDirection { input } => {
                format!("未知のソート方向です: {input} (asc|desc)")
            }
        }
    }
}

impl fmt::Display for SortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for SortError {}

/// 並び替えのキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortField {
    Size,
    Name,
    Count,
    Mtime,
}

impl SortField {
    pub fn next(self) -> Self {
        match self {
            SortField::Size => SortField::Name,
            SortField::Name => SortField::Count,
            SortField::Count => SortField::Mtime,
            SortField::Mtime => SortField::Size,
        }
    }

    /// TUI 用の短いラベル。
    pub fn label(self) -> &'static str {
        match self {
            SortField::Size => "サイズ",
            SortField::Name => "名前",
            SortField::Count => "ファイル数",
            SortField::Mtime => "更新日時",
        }
    }

    /// CLI/JSON 用の識別子。
    pub fn as_str(self) -> &'static str {
        match self {
            SortField::Size => "size",
            SortField::Name => "name",
            SortField::Count => "count",
            SortField::Mtime => "mtime",
        }
    }
}

impl FromStr for SortField {
    type Err = SortError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "size" => Ok(SortField::Size),
            "name" => Ok(SortField::Name),
            "count" | "files" => Ok(SortField::Count),
            "mtime" | "time" => Ok(SortField::Mtime),
            _ => Err(SortError::UnknownKey {
                input: s.to_owned(),
            }),
        }
    }
}

/// 並び替えの方向。Desc = 大きい順/新しい順/Z→A。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDir {
    Asc,
    Desc,
}

impl SortDir {
    pub fn toggled(self) -> Self {
        match self {
            SortDir::Asc => SortDir::Desc,
            SortDir::Desc => SortDir::Asc,
        }
    }

    /// 並び順の記号。日本語フォントで全角になり得る `↑` / `↓` は使わない。
    pub fn arrow(self) -> &'static str {
        match self {
            SortDir::Asc => "^",
            SortDir::Desc => "v",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            SortDir::Asc => "asc",
            SortDir::Desc => "desc",
        }
    }
}

impl FromStr for SortDir {
    type Err = SortError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "asc" | "ascending" => Ok(SortDir::Asc),
            "desc" | "descending" => Ok(SortDir::Desc),
            _ => Err(SortError::UnknownDirection {
                input: s.to_owned(),
            }),
        }
    }
}

/// `size:desc` / `name:asc` / `size` のような指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortSpec {
    pub field: SortField,
    pub dir: SortDir,
}

impl FromStr for SortSpec {
    type Err = SortError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut parts = s.splitn(2, ':');
        let field = parts.next().unwrap_or("size").parse::<SortField>()?;
        let dir = match parts.next() {
            Some(d) => d.parse::<SortDir>()?,
            None => SortDir::Desc,
        };
        Ok(SortSpec { field, dir })
    }
}

/// 名前を大小文字を無視して比較する (通常はアロケートしない)。
/// Unicode の大文字小文字は 1 文字が複数文字へ展開され得るため、
/// `char::to_lowercase` を遅延評価で比較する。
/// `str::to_lowercase` だけが持つ文脈依存の語末 Σ → ς の変換に対応するため、
/// Σ を含む名前では従来どおり文字列化して比較する。
fn name_case_cmp(tree: &Tree, a: u32, b: u32) -> Ordering {
    let al = tree.name(a).to_string_lossy();
    let bl = tree.name(b).to_string_lossy();
    if al.contains('Σ') || bl.contains('Σ') {
        return al.to_lowercase().cmp(&bl.to_lowercase());
    }
    al.chars()
        .flat_map(char::to_lowercase)
        .cmp(bl.chars().flat_map(char::to_lowercase))
}

/// 名前をバイト列で比較する (タイブレーク用)。
fn name_raw_cmp(tree: &Tree, a: u32, b: u32) -> Ordering {
    tree.name(a).cmp(tree.name(b))
}

/// ノード a と b を指定条件で比較する。
/// サイズ・件数・更新日時が同値の場合は名前昇順で安定させる
/// (方向を反転してもタイブレークは常に昇順)。
pub fn compare_nodes(
    tree: &Tree,
    a: u32,
    b: u32,
    field: SortField,
    dir: SortDir,
    show_allocated: bool,
) -> Ordering {
    let primary = match field {
        SortField::Size => {
            let na = tree.node(a);
            let nb = tree.node(b);
            if show_allocated {
                na.total_alloc.cmp(&nb.total_alloc)
            } else {
                na.total_logical.cmp(&nb.total_logical)
            }
        }
        SortField::Name => name_case_cmp(tree, a, b).then_with(|| name_raw_cmp(tree, a, b)),
        SortField::Count => tree.node(a).file_count.cmp(&tree.node(b).file_count),
        SortField::Mtime => tree.node(a).mtime.cmp(&tree.node(b).mtime),
    };

    let primary = if dir == SortDir::Desc {
        primary.reverse()
    } else {
        primary
    };

    if field == SortField::Name {
        primary
    } else {
        primary.then_with(|| name_raw_cmp(tree, a, b))
    }
}

/// ディレクトリ直下の子を並び替えて返す。
pub fn sorted_children(
    tree: &Tree,
    parent: u32,
    field: SortField,
    dir: SortDir,
    show_allocated: bool,
) -> Vec<u32> {
    let mut kids = tree.children(parent).to_vec();
    kids.sort_by(|&a, &b| compare_nodes(tree, a, b, field, dir, show_allocated));
    kids
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::node::{Node, Tree};
    use std::ffi::OsStr;

    fn fixture() -> (Tree, u32, u32, u32, u32) {
        let mut t = Tree::with_root(OsStr::new("root"), 0);
        let a = t
            .push_child_capped(0, OsStr::new("b.txt"), Node::file(0, 1, 100, 100, 100), 100)
            .unwrap();
        let b = t
            .push_child_capped(0, OsStr::new("a.txt"), Node::file(0, 1, 300, 300, 300), 100)
            .unwrap();
        let c = t
            .push_child_capped(0, OsStr::new("c"), Node::dir(0, 1, 200), 100)
            .unwrap();
        t.push_child_capped(c, OsStr::new("z"), Node::file(c, 2, 50, 50, 50), 100)
            .unwrap();
        t.aggregate();
        (t, a, b, c, 0)
    }

    fn names(t: &Tree, ids: &[u32]) -> Vec<String> {
        ids.iter()
            .map(|&i| t.name(i).to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn size_desc_is_largest_first() {
        let (t, _, _, _, root) = fixture();
        let ids = sorted_children(&t, root, SortField::Size, SortDir::Desc, true);
        assert_eq!(names(&t, &ids), vec!["a.txt", "b.txt", "c"]);
        assert!(t.node(ids[0]).total_alloc >= t.node(ids[1]).total_alloc);
    }

    #[test]
    fn size_asc_is_smallest_first() {
        let (t, _, _, _, root) = fixture();
        let ids = sorted_children(&t, root, SortField::Size, SortDir::Asc, true);
        assert_eq!(names(&t, &ids), vec!["c", "b.txt", "a.txt"]);
    }

    #[test]
    fn name_direction_applies() {
        let (t, _, _, _, root) = fixture();
        let asc = sorted_children(&t, root, SortField::Name, SortDir::Asc, true);
        assert_eq!(names(&t, &asc), vec!["a.txt", "b.txt", "c"]);
        let desc = sorted_children(&t, root, SortField::Name, SortDir::Desc, true);
        assert_eq!(names(&t, &desc), vec!["c", "b.txt", "a.txt"]);
    }

    #[test]
    fn count_and_mtime_directions() {
        let (t, _, _, _, root) = fixture();
        let count_desc = sorted_children(&t, root, SortField::Count, SortDir::Desc, true);
        // a.txt/b.txt=1, c=1 (own file), tie -> name asc
        assert_eq!(names(&t, &count_desc), vec!["a.txt", "b.txt", "c"]);

        let mtime_desc = sorted_children(&t, root, SortField::Mtime, SortDir::Desc, true);
        assert_eq!(names(&t, &mtime_desc), vec!["a.txt", "c", "b.txt"]);
    }

    #[test]
    fn sort_spec_parse() {
        let s: SortSpec = "size:desc".parse().unwrap();
        assert_eq!(s.field, SortField::Size);
        assert_eq!(s.dir, SortDir::Desc);

        let s: SortSpec = "name".parse().unwrap();
        assert_eq!(s.field, SortField::Name);
        assert_eq!(s.dir, SortDir::Desc);

        assert!("unknown".parse::<SortSpec>().is_err());
        assert!("size:sideways".parse::<SortSpec>().is_err());
    }

    #[test]
    fn arrow_is_ascii() {
        assert_eq!(SortDir::Asc.arrow(), "^");
        assert_eq!(SortDir::Desc.arrow(), "v");
    }

    #[test]
    fn sort_cycle_matches_column_order() {
        // 表示列 (サイズ → 名前 → ファイル数 → 更新日時) と同じ順で切り替わる。
        let order = [
            SortField::Size,
            SortField::Name,
            SortField::Count,
            SortField::Mtime,
        ];
        let mut field = SortField::Size;
        for expected in order {
            assert_eq!(field, expected);
            field = field.next();
        }
        assert_eq!(field, SortField::Size);
    }

    /// 旧実装 (to_lowercase で文字列化して比較) と同じ順序になることを
    /// 多様な名前で検証する (アロケート除去のリグレッション防止)。
    #[test]
    fn name_order_matches_legacy_lowercase_semantics() {
        let names = [
            "A.txt",
            "a.txt",
            "B.txt",
            "b.txt",
            "Z",
            "z",
            "ÁBC",
            "ábc",
            "İx",
            "i̇x",
            "ファイル",
            "ﾌｧｲﾙ",
            "ΣΟΦΟΣ",
            "σοφος",
            "img (1).png",
            "img(1).png",
            "10",
            "2",
        ];
        let mut t = Tree::with_root(OsStr::new("root"), 0);
        for (i, name) in names.iter().enumerate() {
            t.push_child_capped(
                0,
                OsStr::new(*name),
                Node::file(0, 1, (i as u64) + 1, (i as u64) + 1, 0),
                100,
            )
            .unwrap();
        }
        t.aggregate();
        let ids: Vec<u32> = t.children(0).to_vec();

        let legacy = |dir: SortDir| -> Vec<String> {
            let mut ids = ids.clone();
            ids.sort_by(|&a, &b| {
                let la = t.name(a).to_string_lossy().to_lowercase();
                let lb = t.name(b).to_string_lossy().to_lowercase();
                let ord = la.cmp(&lb).then_with(|| {
                    t.name(a)
                        .to_string_lossy()
                        .cmp(&t.name(b).to_string_lossy())
                });
                if dir == SortDir::Desc {
                    ord.reverse()
                } else {
                    ord
                }
            });
            ids.iter()
                .map(|&i| t.name(i).to_string_lossy().into_owned())
                .collect()
        };

        for dir in [SortDir::Asc, SortDir::Desc] {
            let got: Vec<String> = sorted_children(&t, 0, SortField::Name, dir, true)
                .iter()
                .map(|&i| t.name(i).to_string_lossy().into_owned())
                .collect();
            assert_eq!(got, legacy(dir), "dir={dir:?}");
        }
    }
}
