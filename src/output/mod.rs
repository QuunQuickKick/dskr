//! 人間向け出力形式 (report / tree / flat / Markdown / HTML) と JSON/CSV の振り分け。

mod html;
mod markdown;
mod text;

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::ffi::OsStr;
use std::io::{self, Write};
use std::path::MAIN_SEPARATOR;

use crate::format::{human_count, pct, sanitize_display, SizeFormat};
use crate::locale::Locale;
use crate::metric::{node_size, Metric};
use crate::report::ReportMeta;
use crate::scan::engine::ScanOutcome;
use crate::scan::node::{NodeKind, Tree};
use crate::sort::{SortDir, SortField};

/// 人間向け一覧の行をまとめて書き出すバッファの目安サイズ。
pub(crate) const ROW_WRITE_CHUNK: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputFormat {
    Report,
    Tree,
    Flat,
    Markdown,
    Html,
    Json,
    Csv,
}

impl OutputFormat {
    /// 画面やダイアログに出す短い名前。
    pub fn label(self) -> &'static str {
        match self {
            OutputFormat::Report => "概要レポート",
            OutputFormat::Tree => "フォルダ構成",
            OutputFormat::Flat => "一覧",
            OutputFormat::Markdown => "Markdown",
            OutputFormat::Html => "HTML",
            OutputFormat::Json => "JSON",
            OutputFormat::Csv => "CSV",
        }
    }

    /// 保存時の拡張子 (ドットなし)。
    pub fn extension(self) -> &'static str {
        match self {
            OutputFormat::Report | OutputFormat::Tree | OutputFormat::Flat => "txt",
            OutputFormat::Markdown => "md",
            OutputFormat::Html => "html",
            OutputFormat::Json => "json",
            OutputFormat::Csv => "csv",
        }
    }

    /// 明示指定がないときのツリー深さ。
    pub fn default_depth(self) -> usize {
        match self {
            OutputFormat::Tree | OutputFormat::Markdown | OutputFormat::Html => 2,
            _ => 0,
        }
    }

    /// 明示指定がないときの件数。0 は無制限。
    pub fn default_top(self) -> usize {
        match self {
            OutputFormat::Report | OutputFormat::Markdown | OutputFormat::Html => 10,
            OutputFormat::Tree => 20,
            OutputFormat::Flat => 50,
            OutputFormat::Json | OutputFormat::Csv => 0,
        }
    }

    /// 件数 (top) の指定が意味を持つ形式か。
    pub fn uses_top(self) -> bool {
        !matches!(self, OutputFormat::Json | OutputFormat::Csv)
    }

    /// 深さ (depth) の指定が意味を持つ形式か。
    pub fn uses_depth(self) -> bool {
        matches!(
            self,
            OutputFormat::Tree | OutputFormat::Markdown | OutputFormat::Html
        )
    }
}

#[derive(Clone, Debug)]
pub struct OutputOptions {
    pub format: OutputFormat,
    pub depth: usize,
    /// 0 = 無制限
    pub top: usize,
    pub sort_field: SortField,
    pub sort_dir: SortDir,
    pub size: SizeFormat,
    pub ascii: bool,
    pub color: bool,
    pub metric: Metric,
    /// 人間向け表示 (text / Markdown / HTML) の言語。JSON / CSV には使わない。
    pub locale: Locale,
}

impl OutputOptions {
    pub fn metric(&self, tree: &Tree, idx: u32) -> u64 {
        node_size(tree, idx, self.metric)
    }

    /// サイズの種類の表示名。機械処理用の値 (`allocated` / `logical` /
    /// `shared-once`) とは別物。
    pub fn metric_label(&self) -> &'static str {
        crate::l10n::metric_label(self.locale, self.metric)
    }
}

pub fn write_output(
    w: &mut dyn Write,
    outcome: &ScanOutcome,
    meta: &ReportMeta,
    opts: &OutputOptions,
) -> io::Result<()> {
    match opts.format {
        OutputFormat::Report => text::write_report(w, outcome, meta, opts),
        OutputFormat::Tree => {
            let s = text::render_tree(outcome, meta, opts, false);
            w.write_all(s.as_bytes())
        }
        OutputFormat::Flat => text::write_flat(w, outcome, meta, opts),
        OutputFormat::Markdown => markdown::write_markdown(w, outcome, meta, opts),
        OutputFormat::Html => html::write_html(w, outcome, meta, opts),
        OutputFormat::Json => crate::report::write_json(w, outcome, meta),
        OutputFormat::Csv => crate::report::write_csv(w, outcome, meta),
    }
}

// ---------------------------------------------------------------------------
// 共通ヘルパ
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub path: String,
    pub size: u64,
    pub logical: u64,
    pub files: u64,
    pub mtime: i64,
    pub kind: NodeKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Ranked {
    size: u64,
    path: String,
    logical: u64,
    files: u64,
    mtime: i64,
    kind: NodeKind,
}

impl Ord for Ranked {
    fn cmp(&self, other: &Self) -> Ordering {
        self.size
            .cmp(&other.size)
            .then_with(|| self.path.cmp(&other.path))
    }
}

impl PartialOrd for Ranked {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// 上位N件をサイズ降順で集める。top=0 は無制限。
pub(crate) fn collect_top(
    outcome: &ScanOutcome,
    meta: &ReportMeta,
    top: usize,
    metric: Metric,
) -> Vec<Entry> {
    let tree = &outcome.tree;
    let root = tree.root;
    let mut parts: Vec<&OsStr> = Vec::new();
    let mut stack: Vec<(u32, usize)> = vec![(root, 0)];
    let mut heap: BinaryHeap<std::cmp::Reverse<Ranked>> = BinaryHeap::new();
    let mut unlimited: Vec<Ranked> = Vec::new();

    while let Some((idx, depth)) = stack.pop() {
        parts.truncate(depth);
        let is_root = idx == root;
        if !is_root {
            parts.push(tree.name(idx));
        }
        let node = tree.node(idx);
        let size = node_size(tree, idx, metric);
        // 上位 N 件に残る可能性があるときだけフルパスを構築する。
        // top > 0 では size が現在の最小値以下の要素は結果に影響しない。
        let keep = top == 0
            || heap.len() < top
            || heap
                .peek()
                .is_some_and(|std::cmp::Reverse(min)| size > min.size);
        if keep {
            let path = if is_root {
                meta.root.clone()
            } else {
                display_path(&meta.root, &parts)
            };
            let ranked = Ranked {
                size,
                path,
                logical: node.total_logical,
                files: u64::from(node.file_count),
                mtime: node.mtime,
                kind: node.kind,
            };
            if top == 0 {
                unlimited.push(ranked);
            } else if heap.len() < top {
                heap.push(std::cmp::Reverse(ranked));
            } else {
                heap.pop();
                heap.push(std::cmp::Reverse(ranked));
            }
        }

        // 子を持ち得るのはディレクトリだけなので、通常ファイルの多い木では
        // 葉ノード分の子リスト参照を省く。
        if node.kind == NodeKind::Dir {
            for &child in tree.children(idx).iter().rev() {
                stack.push((child, parts.len()));
            }
        }
    }

    finish_ranked(unlimited, heap, top)
}

/// ディレクトリとファイルの上位 N 件を 1 回の走査で集める。
///
/// 個別の `collect_top` 呼び出しと同じ選択順・同サイズ時の扱い・出力順で
/// ディレクトリとファイルの一覧を返す。
pub(crate) fn collect_top_dirs_and_files(
    outcome: &ScanOutcome,
    meta: &ReportMeta,
    top: usize,
    metric: Metric,
) -> (Vec<Entry>, Vec<Entry>) {
    let tree = &outcome.tree;
    let root = tree.root;
    let root_prefix_len = meta.root.trim_end_matches(['/', '\\']).len();
    let mut path = String::new();
    let mut stack: Vec<(u32, usize)> = vec![(root, 0)];
    let mut dir_heap: BinaryHeap<std::cmp::Reverse<Ranked>> = BinaryHeap::new();
    let mut file_heap: BinaryHeap<std::cmp::Reverse<Ranked>> = BinaryHeap::new();
    let (mut unlimited_dirs, mut unlimited_files) = if top == 0 {
        let root_node = tree.node(root);
        (
            Vec::with_capacity(root_node.dir_count as usize),
            Vec::with_capacity(root_node.file_count as usize),
        )
    } else {
        (Vec::new(), Vec::new())
    };

    while let Some((idx, prefix_len)) = stack.pop() {
        let is_root = idx == root;
        if is_root {
            path.clear();
            path.push_str(&meta.root);
        } else {
            path.truncate(prefix_len);
            path.push(MAIN_SEPARATOR);
            crate::format::push_os_str_lossy(&mut path, tree.name(idx));
        }
        let node = tree.node(idx);
        let is_dir = node.kind == NodeKind::Dir;
        let is_file = node.kind == NodeKind::File;
        if is_dir && !is_root {
            let size = node_size(tree, idx, metric);
            let keep = top == 0
                || dir_heap.len() < top
                || dir_heap
                    .peek()
                    .is_some_and(|std::cmp::Reverse(min)| size > min.size);
            if keep {
                let ranked = Ranked {
                    path: path.clone(),
                    size,
                    logical: node.total_logical,
                    files: u64::from(node.file_count),
                    mtime: node.mtime,
                    kind: node.kind,
                };
                if top == 0 {
                    unlimited_dirs.push(ranked);
                } else if dir_heap.len() < top {
                    dir_heap.push(std::cmp::Reverse(ranked));
                } else {
                    dir_heap.pop();
                    dir_heap.push(std::cmp::Reverse(ranked));
                }
            }
        } else if is_file {
            let size = node_size(tree, idx, metric);
            let keep = top == 0
                || file_heap.len() < top
                || file_heap
                    .peek()
                    .is_some_and(|std::cmp::Reverse(min)| size > min.size);
            if keep {
                let ranked = Ranked {
                    path: path.clone(),
                    size,
                    logical: node.total_logical,
                    files: u64::from(node.file_count),
                    mtime: node.mtime,
                    kind: node.kind,
                };
                if top == 0 {
                    unlimited_files.push(ranked);
                } else if file_heap.len() < top {
                    file_heap.push(std::cmp::Reverse(ranked));
                } else {
                    file_heap.pop();
                    file_heap.push(std::cmp::Reverse(ranked));
                }
            }
        }

        if is_dir {
            let child_prefix_len = if is_root { root_prefix_len } else { path.len() };
            for &child in tree.children(idx).iter().rev() {
                stack.push((child, child_prefix_len));
            }
        }
    }

    (
        finish_ranked(unlimited_dirs, dir_heap, top),
        finish_ranked(unlimited_files, file_heap, top),
    )
}

fn finish_ranked(
    unlimited: Vec<Ranked>,
    heap: BinaryHeap<std::cmp::Reverse<Ranked>>,
    top: usize,
) -> Vec<Entry> {
    let mut entries: Vec<Ranked> = if top == 0 {
        unlimited
    } else {
        heap.into_iter().map(|std::cmp::Reverse(r)| r).collect()
    };
    entries.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    entries
        .into_iter()
        .map(|r| Entry {
            path: r.path,
            size: r.size,
            logical: r.logical,
            files: r.files,
            mtime: r.mtime,
            kind: r.kind,
        })
        .collect()
}

/// 全エントリを集める (フラット一覧の並び替え用)。
pub(crate) fn collect_all(outcome: &ScanOutcome, meta: &ReportMeta, metric: Metric) -> Vec<Entry> {
    let tree = &outcome.tree;
    let root = tree.root;
    let root_prefix_len = meta.root.trim_end_matches(['/', '\\']).len();
    let mut path = String::new();
    let mut stack: Vec<(u32, usize)> = vec![(root, 0)];
    let mut entries = Vec::with_capacity(tree.nodes.len());

    while let Some((idx, prefix_len)) = stack.pop() {
        let is_root = idx == root;
        if is_root {
            path.clear();
            path.push_str(&meta.root);
        } else {
            path.truncate(prefix_len);
            path.push(MAIN_SEPARATOR);
            crate::format::push_os_str_lossy(&mut path, tree.name(idx));
        }
        let node = tree.node(idx);
        let size = node_size(tree, idx, metric);
        entries.push(Entry {
            path: path.clone(),
            size,
            logical: node.total_logical,
            files: u64::from(node.file_count),
            mtime: node.mtime,
            kind: node.kind,
        });
        if node.kind == NodeKind::Dir {
            let child_prefix_len = if is_root { root_prefix_len } else { path.len() };
            for &child in tree.children(idx).iter().rev() {
                stack.push((child, child_prefix_len));
            }
        }
    }
    entries
}

/// パスを大小文字を無視して比較する (通常はアロケートしない)。
/// 語末 Σ → ς の文脈依存変換があるため、Σ を含む場合は文字列化して比較する。
fn path_case_cmp_unicode(a: &str, b: &str) -> Ordering {
    if a.contains('Σ') || b.contains('Σ') {
        return a.to_lowercase().cmp(&b.to_lowercase());
    }
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}

fn path_case_cmp(a: &str, b: &str) -> Ordering {
    // 通常の ASCII パスは char ごとの to_lowercase を避けてバイト列で比較する。
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let common = ab.len().min(bb.len());
    for i in 0..common {
        let ac = ab[i];
        let bc = bb[i];
        if ac >= 0x80 || bc >= 0x80 {
            return path_case_cmp_unicode(a, b);
        }
        let al = ac.to_ascii_lowercase();
        let bl = bc.to_ascii_lowercase();
        if al != bl {
            return al.cmp(&bl);
        }
    }
    if ab.len() == bb.len() {
        return Ordering::Equal;
    }
    let tail = if ab.len() < bb.len() {
        &bb[common..]
    } else {
        &ab[common..]
    };
    if tail.iter().any(|&byte| byte >= 0x80) {
        return path_case_cmp_unicode(a, b);
    }
    ab.len().cmp(&bb.len())
}

/// フラット一覧を指定の並び順で上位 N 件だけ集める (`top > 0` 専用)。
///
/// `collect_all` + `sort_entries(top)` と同じ比較順・同順位時の順序を保ちつつ、
/// 上位 N 件に残る候補だけパスを所有し、全件ソートを避ける。
pub(crate) fn collect_top_sorted(
    outcome: &ScanOutcome,
    meta: &ReportMeta,
    opts: &OutputOptions,
) -> Vec<Entry> {
    debug_assert!(opts.top > 0);
    let tree = &outcome.tree;
    let root = tree.root;
    let top = opts.top;
    let field = opts.sort_field;
    let dir = opts.sort_dir;
    let metric = opts.metric;
    let mut parts: Vec<&OsStr> = Vec::new();
    let mut stack: Vec<(u32, usize)> = vec![(root, 0)];
    let mut heap: BinaryHeap<HeapCandidate> = BinaryHeap::new();
    let mut path_scratch = String::new();
    let mut order = 0usize;

    while let Some((idx, depth)) = stack.pop() {
        parts.truncate(depth);
        if idx != root {
            parts.push(tree.name(idx));
        }
        let node = tree.node(idx);
        let size = node_size(tree, idx, metric);
        let files = u64::from(node.file_count);
        let mtime = node.mtime;
        let kind = node.kind;
        let full = heap.len() >= top;
        let mut path_ready = false;
        let better = if !full {
            true
        } else {
            let worst = heap.peek().expect("non-empty top heap");
            let primary = match field {
                SortField::Size => size.cmp(&worst.entry.size),
                SortField::Count => files.cmp(&worst.entry.files),
                SortField::Mtime => mtime.cmp(&worst.entry.mtime),
                SortField::Name => {
                    push_display_path(&mut path_scratch, &meta.root, &parts);
                    path_ready = true;
                    path_case_cmp(&path_scratch, &worst.entry.path)
                        .then_with(|| path_scratch.cmp(&worst.entry.path))
                }
            };
            let primary = if dir == SortDir::Desc {
                primary.reverse()
            } else {
                primary
            };
            let cmp = if field == SortField::Name || primary != Ordering::Equal {
                primary
            } else {
                if !path_ready {
                    push_display_path(&mut path_scratch, &meta.root, &parts);
                    path_ready = true;
                }
                path_scratch.cmp(&worst.entry.path)
            };
            let cmp = if cmp == Ordering::Equal {
                order.cmp(&worst.order)
            } else {
                cmp
            };
            cmp == Ordering::Less
        };
        if better {
            if !path_ready {
                push_display_path(&mut path_scratch, &meta.root, &parts);
            }
            if full {
                // 最下位の候補を置き換え、そのパスバッファを次のスクラッチへ
                // 回して候補ごとの String 確保を避ける。
                let mut worst = heap.peek_mut().expect("non-empty top heap");
                let old_path =
                    std::mem::replace(&mut worst.entry.path, std::mem::take(&mut path_scratch));
                path_scratch = old_path;
                worst.entry.size = size;
                worst.entry.logical = node.total_logical;
                worst.entry.files = files;
                worst.entry.mtime = mtime;
                worst.entry.kind = kind;
                worst.order = order;
            } else {
                let entry = Entry {
                    path: std::mem::take(&mut path_scratch),
                    size,
                    logical: node.total_logical,
                    files,
                    mtime,
                    kind,
                };
                heap.push(HeapCandidate {
                    entry,
                    order,
                    field,
                    dir,
                });
            }
        }
        order += 1;

        if kind == NodeKind::Dir {
            for &child in tree.children(idx).iter().rev() {
                stack.push((child, parts.len()));
            }
        }
    }

    let mut candidates: Vec<HeapCandidate> = heap.into_iter().collect();
    candidates.sort();
    candidates.into_iter().map(|c| c.entry).collect()
}

/// 上位 N 件ヒープの要素。`Ord` は `sort_entries` と同じ順序に、
/// 同値時の安定順序を保つ走査順序を加えたもの。
struct HeapCandidate {
    entry: Entry,
    order: usize,
    field: SortField,
    dir: SortDir,
}

impl PartialEq for HeapCandidate {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for HeapCandidate {}

impl PartialOrd for HeapCandidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HeapCandidate {
    fn cmp(&self, other: &Self) -> Ordering {
        compare_entries(&self.entry, &other.entry, self.field, self.dir)
            .then_with(|| self.order.cmp(&other.order))
    }
}

/// フラット一覧の 1 要素比較。`sort_entries` と上位 N 件選択で共有する。
fn compare_entries(a: &Entry, b: &Entry, field: SortField, dir: SortDir) -> Ordering {
    let primary = match field {
        SortField::Size => a.size.cmp(&b.size),
        SortField::Name => path_case_cmp(&a.path, &b.path).then_with(|| a.path.cmp(&b.path)),
        SortField::Count => a.files.cmp(&b.files),
        SortField::Mtime => a.mtime.cmp(&b.mtime),
    };
    let primary = if dir == SortDir::Desc {
        primary.reverse()
    } else {
        primary
    };
    if field == SortField::Name {
        primary
    } else {
        primary.then_with(|| a.path.cmp(&b.path))
    }
}

/// フラット一覧の並び替え。top は切り詰め件数 (0 = 無制限)。
pub(crate) fn sort_entries(entries: &mut Vec<Entry>, field: SortField, dir: SortDir, top: usize) {
    entries.sort_by(|a, b| compare_entries(a, b, field, dir));
    if top > 0 {
        entries.truncate(top);
    }
}

pub(crate) fn root_total(outcome: &ScanOutcome, metric: Metric) -> u64 {
    node_size(&outcome.tree, outcome.tree.root, metric)
}

/// ルート表記 + 相対要素から表示用パスを `out` へ書く。
fn push_display_path(out: &mut String, root: &str, parts: &[&OsStr]) {
    out.clear();
    if parts.is_empty() {
        out.push_str(root);
        return;
    }
    out.push_str(root.trim_end_matches(['/', '\\']));
    for part in parts {
        out.push(MAIN_SEPARATOR);
        crate::format::push_os_str_lossy(out, part);
    }
}

/// ルート表記 + 相対要素から表示用パスを作る。
pub(crate) fn display_path(root: &str, parts: &[&OsStr]) -> String {
    if parts.is_empty() {
        return root.to_string();
    }
    let root = root.trim_end_matches(['/', '\\']);
    let mut capacity = root.len();
    for part in parts {
        capacity += 1 + part.len();
    }
    let mut out = String::with_capacity(capacity);
    out.push_str(root);
    for part in parts {
        out.push(MAIN_SEPARATOR);
        crate::format::push_os_str_lossy(&mut out, part);
    }
    out
}

pub(crate) fn sanitize(s: &str) -> String {
    sanitize_display(s)
}

pub(crate) fn human_bytes(opts: &OutputOptions, bytes: u64) -> String {
    opts.size.format(bytes)
}

pub(crate) fn percent(part: u64, total: u64) -> f64 {
    pct(part, total)
}

/// 同じサイズ表記が連続する行で整形を省略する 1 要素キャッシュ。
#[derive(Default)]
pub(crate) struct SizeFormatCache {
    last: Option<(u64, SizeFormat)>,
    text: String,
}

impl SizeFormatCache {
    pub(crate) fn push(&mut self, out: &mut String, format: SizeFormat, bytes: u64, width: usize) {
        if self.last != Some((bytes, format)) {
            self.text.clear();
            format.push_to(bytes, &mut self.text);
            self.last = Some((bytes, format));
        }
        for _ in 0..width.saturating_sub(self.text.len()) {
            out.push(' ');
        }
        out.push_str(&self.text);
    }
}

/// 同じ比率が連続する行で小数整形を省略する 1 要素キャッシュ。
#[derive(Default)]
pub(crate) struct PercentFormatCache {
    last_bits: Option<u64>,
    last_precision: u8,
    text: String,
}

impl PercentFormatCache {
    pub(crate) fn push(&mut self, out: &mut String, value: f64, width: usize, precision: u8) {
        use std::fmt::Write as _;

        let bits = value.to_bits();
        if self.last_bits != Some(bits) || self.last_precision != precision {
            self.text.clear();
            match precision {
                1 => {
                    let _ = write!(self.text, "{value:.1}");
                }
                4 => {
                    let _ = write!(self.text, "{value:.4}");
                }
                _ => {
                    let _ = write!(self.text, "{value:.1}");
                }
            }
            self.last_bits = Some(bits);
            self.last_precision = precision;
        }
        for _ in 0..width.saturating_sub(self.text.len()) {
            out.push(' ');
        }
        out.push_str(&self.text);
    }
}

pub(crate) fn ansi(text: &str, code: &str, enabled: bool) -> String {
    if enabled {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

pub(crate) fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    push_html_escape(&mut out, s);
    out
}

/// `html_escape` と同じ無害化を既存の `String` へ追記する。
pub(crate) fn push_html_escape(out: &mut String, s: &str) {
    if !html_escape_needed(s) {
        out.push_str(s);
        return;
    }
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
}

fn html_escape_needed(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if matches!(b, b'&' | b'<' | b'>' | b'"' | b'\'') || b < 0x20 || b == 0x7f {
            return true;
        }
        // C1 制御文字 (U+0080..U+009F) は UTF-8 で C2 80..9F になる。
        if b == 0xc2 && i + 1 < bytes.len() && (0x80..=0x9f).contains(&bytes[i + 1]) {
            return true;
        }
        i += 1;
    }
    false
}

/// `<pre>` 用。通常のツリー出力のように置換対象のない文字列は
/// 追加の String を作らずそのまま書き出す。
#[cfg(test)]
pub(crate) fn write_html_escape_pre(w: &mut dyn Write, s: &str) -> io::Result<()> {
    if !html_escape_pre_needed(s) {
        return w.write_all(s.as_bytes());
    }
    let escaped = html_escape_pre(s);
    w.write_all(escaped.as_bytes())
}

#[cfg(test)]
fn html_escape_pre_needed(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if matches!(b, b'&' | b'<' | b'>' | b'"' | b'\'' | b'\r' | b'\t')
            || (b < 0x20 && b != b'\n')
            || b == 0x7f
        {
            return true;
        }
        // C1 制御文字 (U+0080..U+009F) は UTF-8 で C2 80..9F になる。
        if b == 0xc2 && i + 1 < bytes.len() && (0x80..=0x9f).contains(&bytes[i + 1]) {
            return true;
        }
        i += 1;
    }
    false
}

/// `<pre>` 用。改行だけはそのまま残し、それ以外の制御文字を無害化する。
#[cfg(test)]
pub(crate) fn html_escape_pre(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\n' => out.push('\n'),
            '\r' => {}
            '\t' => out.push(' '),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// Markdown の通常テキスト用。HTML と Markdown の両方を無害化する。
pub(crate) fn md_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\n' | '\r' | '\t' => out.push(' '),
            c if c.is_control() => out.push(' '),
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\\' => out.push_str("\\\\"),
            '`' => out.push_str("\\`"),
            '*' => out.push_str("\\*"),
            '_' => out.push_str("\\_"),
            '[' => out.push_str("\\["),
            ']' => out.push_str("\\]"),
            '|' => out.push_str("\\|"),
            '#' => out.push_str("\\#"),
            '!' => out.push_str("\\!"),
            '~' => out.push_str("\\~"),
            c => out.push(c),
        }
    }
    out
}

/// Markdown のインラインコード用。表の区切りや HTML も含めて実体参照にする。
pub(crate) fn md_code(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 13);
    push_md_code(&mut out, s);
    out
}

/// `md_code` と同じエスケープを既存の `String` へ追記する。
pub(crate) fn push_md_code(out: &mut String, s: &str) {
    out.push_str("<code>");
    push_md_code_content(out, s);
    out.push_str("</code>");
}

const MD_CODE_REPLACEMENT: [&str; 256] = {
    let mut table = [""; 256];
    let mut b = 0usize;
    while b <= 0x1f {
        table[b] = " ";
        b += 1;
    }
    table[0x7f] = " ";
    table[b'&' as usize] = "&amp;";
    table[b'<' as usize] = "&lt;";
    table[b'>' as usize] = "&gt;";
    table[b'"' as usize] = "&quot;";
    table[b'\'' as usize] = "&#39;";
    table[b'\\' as usize] = "&#92;";
    table[b'`' as usize] = "&#96;";
    table[b'*' as usize] = "&#42;";
    table[b'_' as usize] = "&#95;";
    table[b'[' as usize] = "&#91;";
    table[b']' as usize] = "&#93;";
    table[b'|' as usize] = "&#124;";
    table[b'#' as usize] = "&#35;";
    table[b'!' as usize] = "&#33;";
    table[b'{' as usize] = "&#123;";
    table[b'}' as usize] = "&#125;";
    table[b'(' as usize] = "&#40;";
    table[b')' as usize] = "&#41;";
    table[b'~' as usize] = "&#126;";
    table
};

/// `md_code` の `<code>` タグを除いたエスケープ内容を追記する。
pub(crate) fn push_md_code_content(out: &mut String, s: &str) {
    let bytes = s.as_bytes();
    let mut run_start = 0;
    let mut i = 0;
    while i < bytes.len() {
        let replacement = MD_CODE_REPLACEMENT[bytes[i] as usize];
        if !replacement.is_empty() {
            out.push_str(&s[run_start..i]);
            out.push_str(replacement);
            i += 1;
            run_start = i;
            continue;
        }
        // C1 制御文字 (U+0080..U+009F) は UTF-8 で C2 80..9F になる。
        if bytes[i] == 0xc2 && i + 1 < bytes.len() && (0x80..=0x9f).contains(&bytes[i + 1]) {
            out.push_str(&s[run_start..i]);
            out.push(' ');
            i += 2;
            run_start = i;
            continue;
        }
        i += 1;
    }
    out.push_str(&s[run_start..]);
}

pub(crate) fn count(n: u64) -> String {
    human_count(n)
}

/// ツリーや一覧で利用する、ルートからの割合。
pub(crate) fn sort_children_for(tree: &Tree, parent: u32, opts: &OutputOptions) -> Vec<u32> {
    let mut kids = tree.children(parent).to_vec();
    kids.sort_by(|&a, &b| {
        crate::sort::compare_nodes(tree, a, b, opts.sort_field, opts.sort_dir, opts.metric)
    });
    kids
}

#[cfg(test)]
mod tests {
    use super::text::{write_flat, write_report};
    use super::*;
    use crate::oserror::OsError;
    use crate::scan::engine::{ScanError, ScanErrorKind, ScanOutcome};
    use crate::scan::node::{Node, Tree};
    use std::ffi::OsStr;
    use std::io::Write;
    use std::path::PathBuf;
    use std::time::Duration;

    /// 指定した生メッセージを持つ走査エラー。JSON (schema 2) は `code` のみを
    /// 出力するため、`message` は人間向け出力 (text 等) とエスケープ等の
    /// 検証に使う。
    fn scan_error(path: &str, message: &str) -> ScanError {
        ScanError {
            path: path.into(),
            kind: ScanErrorKind::ReadDirFailed {
                source: OsError::new(None, message),
            },
        }
    }

    fn scan_error_kind_helper(path: &str, kind: ScanErrorKind) -> ScanError {
        ScanError {
            path: path.into(),
            kind,
        }
    }

    fn fixture() -> (ScanOutcome, ReportMeta) {
        let mut tree = Tree::with_root(OsStr::new("/root"), 0);
        let large = tree
            .push_child_capped(0, OsStr::new("large"), Node::dir(0, 1, 0), 100)
            .unwrap();
        tree.push_child_capped(
            large,
            OsStr::new("a.bin"),
            Node::file(large, 2, 1000, 1000, 10),
            100,
        )
        .unwrap();
        let small = tree
            .push_child_capped(0, OsStr::new("small"), Node::dir(0, 1, 0), 100)
            .unwrap();
        tree.push_child_capped(
            small,
            OsStr::new("b.bin"),
            Node::file(small, 2, 10, 10, 20),
            100,
        )
        .unwrap();
        tree.push_child_capped(
            0,
            OsStr::new("top.bin"),
            Node::file(0, 1, 500, 500, 30),
            100,
        )
        .unwrap();
        let evil = tree
            .push_child_capped(0, OsStr::new("<script>|x"), Node::dir(0, 1, 0), 100)
            .unwrap();
        tree.push_child_capped(
            evil,
            OsStr::new("a|b.txt"),
            Node::file(evil, 2, 1, 1, 0),
            100,
        )
        .unwrap();
        tree.aggregate();

        let outcome = ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: 8,
            dirs: 4,
            error_count: 0,
            bytes_alloc: 1511,
            bytes_logical: 1511,
            elapsed: Duration::from_millis(50),
            root: PathBuf::from("/root"),
        };
        let meta = ReportMeta {
            version: "test",
            generated_at: "2026-01-01T00:00:00.000Z".into(),
            generated_at_local: "2026-01-01 09:00:00".into(),
            root: "/root".into(),
            root_kind: "local",
            volume: None,
            profile: "local".into(),
            metric: "allocated",
            allocated_collected: true,
            options: "{}".into(),
            cancelled: false,
            truncated: false,
            threads: 2,
            entries: 8,
            dirs: 4,
            errors: 0,
            elapsed_ms: 50,
        };
        (outcome, meta)
    }

    fn opts(format: OutputFormat) -> OutputOptions {
        OutputOptions {
            format,
            depth: 2,
            top: 10,
            sort_field: SortField::Size,
            sort_dir: SortDir::Desc,
            size: SizeFormat::default(),
            ascii: false,
            color: false,
            metric: Metric::Allocated,
            locale: Locale::Ja,
        }
    }

    fn deep_outcome(depth: u16) -> ScanOutcome {
        let mut tree = Tree::with_root(OsStr::new("/root"), 0);
        let mut cur = 0;
        for i in 0..depth {
            cur = tree
                .push_child_capped(
                    cur,
                    OsStr::new(&format!("d{i}")),
                    Node::dir(cur, i + 1, 0),
                    u64::from(depth) + 10,
                )
                .unwrap();
        }
        tree.push_child_capped(
            cur,
            OsStr::new("leaf"),
            Node::file(cur, depth + 1, 1, 1, 0),
            u64::from(depth) + 10,
        )
        .unwrap();
        tree.aggregate();
        ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: u64::from(depth) + 1,
            dirs: u64::from(depth),
            error_count: 0,
            bytes_alloc: 1,
            bytes_logical: 1,
            elapsed: Duration::from_millis(1),
            root: PathBuf::from("/root"),
        }
    }

    fn deep_leaf_path(depth: u16) -> String {
        let mut path = String::from("/root");
        for i in 0..depth {
            path.push(std::path::MAIN_SEPARATOR);
            path.push_str(&format!("d{i}"));
        }
        path.push(std::path::MAIN_SEPARATOR);
        path.push_str("leaf");
        path
    }

    fn preorder_names(tree: &Tree) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![tree.root];
        while let Some(idx) = stack.pop() {
            out.push(tree.name(idx).to_string_lossy().into_owned());
            for &child in tree.children(idx).iter().rev() {
                stack.push(child);
            }
        }
        out
    }

    #[derive(serde::Deserialize)]
    struct JsonReport {
        schema_version: u32,
        dskr_version: String,
        generated_at: String,
        root: String,
        root_kind: String,
        profile: String,
        metric: String,
        allocated_collected: bool,
        cancelled: bool,
        truncated: bool,
        incomplete: bool,
        errors_truncated: bool,
        blocked_folders: u64,
        stats: JsonStats,
        options: serde_json::Value,
        errors: Vec<JsonError>,
        tree: JsonNode,
    }

    #[derive(serde::Deserialize)]
    struct JsonStats {
        entries: u64,
        dirs: u64,
        errors: u64,
        elapsed_ms: u64,
        threads: u64,
    }

    #[derive(serde::Deserialize)]
    struct JsonError {
        path: String,
        code: String,
    }

    #[derive(serde::Deserialize)]
    struct JsonNode {
        name: String,
        #[serde(rename = "type")]
        kind: String,
        allocated: u64,
        logical: u64,
        files: u64,
        dirs: u64,
        errors: u64,
        mtime: Option<i64>,
        truncated: bool,
        #[serde(default)]
        children: Vec<JsonNode>,
    }

    fn kind_label(kind: NodeKind) -> &'static str {
        match kind {
            NodeKind::Dir => "dir",
            NodeKind::File => "file",
            NodeKind::Other => "other",
            NodeKind::Blocked => "blocked",
        }
    }

    struct ParsedJson {
        names: Vec<String>,
        max_depth: usize,
        deepest: String,
    }

    fn parse_json_in_large_stack(bytes: &[u8]) -> ParsedJson {
        let text = std::str::from_utf8(bytes)
            .expect("UTF-8 の JSON")
            .to_string();
        std::thread::Builder::new()
            .name("dskr-json-parse".into())
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                use serde::Deserialize;
                // serde_json::from_str は再帰上限を解除できないため、
                // 深い階層では Deserializer::from_str を使う。
                let mut de = serde_json::Deserializer::from_str(&text);
                de.disable_recursion_limit();
                let value = serde_json::Value::deserialize(&mut de).expect("JSON を再読込できる");
                de.end().expect("末尾に余分なデータがない");
                // 64MiB スタック上で Value を破棄する (深い入れ子の drop 対策)。
                let root = value.get("tree").expect("JSON tree がない");
                let mut names = Vec::new();
                let mut max_depth = 0usize;
                let mut deepest = String::new();
                let mut stack = vec![(root, 0usize)];
                while let Some((node, depth)) = stack.pop() {
                    let name = node
                        .get("name")
                        .and_then(|v| v.as_str())
                        .expect("JSON name")
                        .to_string();
                    names.push(name.clone());
                    if depth >= max_depth {
                        max_depth = depth;
                        deepest = name;
                    }
                    if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
                        for child in children.iter().rev() {
                            stack.push((child, depth + 1));
                        }
                    }
                }
                ParsedJson {
                    names,
                    max_depth,
                    deepest,
                }
            })
            .unwrap()
            .join()
            .unwrap()
    }

    struct CountingWriter {
        lines: usize,
        current: Vec<u8>,
        last: Vec<u8>,
    }

    impl CountingWriter {
        fn new() -> Self {
            Self {
                lines: 0,
                current: Vec::new(),
                last: Vec::new(),
            }
        }
    }

    impl Write for CountingWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            for &b in buf {
                if b == b'\n' {
                    self.lines += 1;
                    self.last = std::mem::take(&mut self.current);
                } else {
                    self.current.push(b);
                }
            }
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn format_defaults_are_consistent() {
        assert_eq!(OutputFormat::Markdown.default_depth(), 2);
        assert_eq!(OutputFormat::Html.default_depth(), 2);
        assert_eq!(OutputFormat::Markdown.default_top(), 10);
        assert_eq!(OutputFormat::Html.default_top(), 10);
        assert_eq!(OutputFormat::Tree.default_top(), 20);
        assert_eq!(OutputFormat::Flat.default_top(), 50);
        assert_eq!(OutputFormat::Json.default_top(), 0);
        assert_eq!(OutputFormat::Json.extension(), "json");
        assert_eq!(OutputFormat::Markdown.extension(), "md");
        assert_eq!(OutputFormat::Html.extension(), "html");
        assert_eq!(OutputFormat::Csv.extension(), "csv");
        assert_eq!(OutputFormat::Report.extension(), "txt");
    }

    #[test]
    fn report_lists_largest_first() {
        let (outcome, meta) = fixture();
        let mut buf = Vec::new();
        write_report(&mut buf, &outcome, &meta, &opts(OutputFormat::Report)).unwrap();
        let s = String::from_utf8(buf).unwrap();
        let large = s.find("large").unwrap();
        let small = s.find("small").unwrap();
        assert!(large < small);
        assert!(s.contains("a.bin"));
        assert!(s.contains("dskr レポート"));
    }

    #[test]
    fn human_reports_use_local_generated_at() {
        let (outcome, mut meta) = fixture();
        meta.generated_at = "2026-01-01T00:00:00.000Z".into();
        meta.generated_at_local = "2026/01/01 09:00:00".into();
        for format in [
            OutputFormat::Report,
            OutputFormat::Markdown,
            OutputFormat::Html,
        ] {
            let mut buf = Vec::new();
            let mut options = opts(format);
            options.depth = 0;
            output_for_test(&mut buf, &outcome, &meta, &options).unwrap();
            let s = String::from_utf8(buf).unwrap();
            assert!(s.contains("2026/01/01 09:00:00"), "{format:?}: {s}");
            assert!(!s.contains("2026-01-01T00:00:00.000Z"), "{format:?}: {s}");
        }
        let mut json = Vec::new();
        crate::report::write_json(&mut json, &outcome, &meta).unwrap();
        let s = String::from_utf8(json).unwrap();
        assert!(s.contains("\"generated_at\":\"2026-01-01T00:00:00.000Z\""));
        assert!(!s.contains("2026/01/01 09:00:00"));
    }

    #[test]
    fn generated_at_local_is_sanitized_in_human_reports() {
        let (outcome, mut meta) = fixture();
        meta.generated_at_local = "2026/01/01 09:00:00\n*<x>|".into();
        for (format, expected) in [
            (OutputFormat::Report, sanitize(&meta.generated_at_local)),
            (OutputFormat::Markdown, md_text(&meta.generated_at_local)),
            (OutputFormat::Html, html_escape(&meta.generated_at_local)),
        ] {
            let mut buf = Vec::new();
            let mut options = opts(format);
            options.depth = 0;
            output_for_test(&mut buf, &outcome, &meta, &options).unwrap();
            let s = String::from_utf8(buf).unwrap();
            assert!(s.contains(&expected), "{format:?}: {s}");
            assert!(!s.contains("2026/01/01 09:00:00\n*"), "{format:?}: {s}");
        }
    }

    #[test]
    fn tree_respects_depth_and_top() {
        let (outcome, meta) = fixture();
        let mut o = opts(OutputFormat::Tree);
        o.depth = 1;
        let mut buf = Vec::new();
        output_for_test(&mut buf, &outcome, &meta, &o).unwrap();
        let s = String::from_utf8(buf).unwrap();
        assert!(s.contains("large/"));
        assert!(!s.contains("a.bin"));

        o.depth = 2;
        o.top = 1;
        let mut buf = Vec::new();
        output_for_test(&mut buf, &outcome, &meta, &o).unwrap();
        let s = String::from_utf8(buf).unwrap();
        assert!(s.contains("a.bin"));
    }

    #[test]
    fn flat_uses_full_paths() {
        let (outcome, meta) = fixture();
        let mut buf = Vec::new();
        write_flat(&mut buf, &outcome, &meta, &opts(OutputFormat::Flat)).unwrap();
        let s = String::from_utf8(buf).unwrap();
        // 区切り文字は OS に従う (Windows は \)
        let sep = MAIN_SEPARATOR;
        assert!(s.contains(&format!("/root{sep}large{sep}a.bin")), "{s}");
        assert!(s.contains(&format!("/root{sep}top.bin")), "{s}");
    }

    #[test]
    fn large_list_output_crosses_write_chunk_without_loss() {
        const FILES: usize = 5000;
        let mut tree = Tree::with_root(OsStr::new("/root"), 0);
        for i in 0..FILES {
            let name = format!("entry-{i:05}-padding-padding-padding-padding-padding.dat");
            tree.push_child_capped(
                0,
                OsStr::new(&name),
                Node::file(0, 1, 1, 1, i as i64),
                FILES as u64 + 10,
            )
            .unwrap();
        }
        tree.aggregate();
        let (_, meta) = fixture();
        let outcome = ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: FILES as u64 + 1,
            dirs: 1,
            error_count: 0,
            bytes_alloc: FILES as u64,
            bytes_logical: FILES as u64,
            elapsed: Duration::from_millis(1),
            root: PathBuf::from("/root"),
        };
        for format in [
            OutputFormat::Flat,
            OutputFormat::Report,
            OutputFormat::Markdown,
            OutputFormat::Html,
        ] {
            let mut options = opts(format);
            options.top = 0;
            options.depth = 0;
            options.sort_field = SortField::Name;
            options.sort_dir = SortDir::Asc;
            let mut buf = Vec::new();
            output_for_test(&mut buf, &outcome, &meta, &options).unwrap();
            let s = String::from_utf8(buf).unwrap();
            assert!(s.len() > ROW_WRITE_CHUNK, "{format:?} len={}", s.len());
            for i in [0usize, 1_234, FILES / 2, FILES - 1] {
                let needle = format!("entry-{i:05}-padding-padding-padding-padding-padding.dat");
                assert_eq!(s.matches(&needle).count(), 1, "{format:?} i={i}");
            }
            if format == OutputFormat::Flat {
                assert_eq!(s.lines().count(), FILES + 1);
            }
        }
    }

    #[test]
    fn ascii_path_case_cmp_matches_unicode_fallback() {
        for (a, b) in [
            ("/root/a", "/root/a"),
            ("/root/A", "/root/a"),
            ("/root/a", "/root/B"),
            ("/root/ab", "/root/a"),
            ("/root/a", "/root/ab"),
            ("/root/a", "/root/日本"),
            ("/root/日本", "/root/にほん"),
            ("aΣb", "aσb"),
            ("/root/z", "/root/Ω"),
        ] {
            assert_eq!(
                path_case_cmp(a, b),
                path_case_cmp_unicode(a, b),
                "a={a:?} b={b:?}"
            );
        }
    }

    #[test]
    fn flat_top_sorted_matches_full_sort() {
        let (outcome, meta) = fixture();
        for field in [
            SortField::Size,
            SortField::Name,
            SortField::Count,
            SortField::Mtime,
        ] {
            for dir in [SortDir::Asc, SortDir::Desc] {
                for top in [1, 2, 3, 5, 20] {
                    let mut o = opts(OutputFormat::Flat);
                    o.sort_field = field;
                    o.sort_dir = dir;
                    o.top = top;
                    let actual = collect_top_sorted(&outcome, &meta, &o);
                    let mut expected = collect_all(&outcome, &meta, o.metric);
                    sort_entries(&mut expected, field, dir, top);
                    assert_eq!(actual, expected, "field={field:?} dir={dir:?} top={top}");
                }
            }
        }
    }

    #[test]
    fn size_format_cache_matches_formatting() {
        let formats = [
            SizeFormat::default(),
            SizeFormat {
                system: crate::format::UnitSystem::Si,
                display: crate::format::UnitDisplay::Fixed(2),
            },
        ];
        let mut cache = SizeFormatCache::default();
        for format in formats {
            for bytes in [0, 1, 1024, u64::MAX] {
                let mut out = String::new();
                cache.push(&mut out, format, bytes, 12);
                assert_eq!(out, format!("{:>12}", format.format(bytes)));
                let mut out = String::new();
                cache.push(&mut out, format, bytes, 0);
                assert_eq!(out, format.format(bytes));
            }
        }
    }

    #[test]
    fn percent_format_cache_matches_formatting() {
        let mut cache = PercentFormatCache::default();
        for value in [0.0f64, 12.34, 99.96, 100.0, 0.0] {
            let mut out = String::new();
            cache.push(&mut out, value, 5, 1);
            assert_eq!(out, format!("{value:>5.1}"));
            let mut out = String::new();
            cache.push(&mut out, value, 0, 4);
            assert_eq!(out, format!("{value:.4}"));
        }
    }

    #[test]
    fn markdown_escapes_names() {
        let (outcome, meta) = fixture();
        let mut buf = Vec::new();
        output_for_test(&mut buf, &outcome, &meta, &opts(OutputFormat::Markdown)).unwrap();
        let s = String::from_utf8(buf).unwrap();
        assert!(s.contains("&lt;script&gt;"));
        assert!(!s.contains("<script>|x"));
        assert!(s.contains("&#124;"));
    }

    #[test]
    fn markdown_escaping_handles_syntax() {
        assert_eq!(md_text("a*b`c\\d|e[f]"), "a\\*b\\`c\\\\d\\|e\\[f\\]");
        assert_eq!(md_text("<x> & y"), "&lt;x&gt; &amp; y");
        assert_eq!(md_code("a|b"), "<code>a&#124;b</code>");
        assert!(md_code("<script>").starts_with("<code>&lt;script&gt;"));
        assert_eq!(
            md_code("&<>\"'\\`*_[]|#!{}()~"),
            "<code>&amp;&lt;&gt;&quot;&#39;&#92;&#96;&#42;&#95;&#91;&#93;\
             &#124;&#35;&#33;&#123;&#125;&#40;&#41;&#126;</code>"
        );
        assert_eq!(md_code("\t\n\r\u{1}\u{7f}"), "<code>     </code>");
        assert_eq!(md_code("\u{85}"), "<code> </code>");
    }

    #[test]
    fn push_md_code_matches_string_helper() {
        let cases = [
            "plain/path.txt",
            "C:\\dir\\name\\a_b-c.txt",
            "a|b *c* `d` [e] #f !g {h} (i) ~j & < > \" '",
            "tab\tnewline\nctrl\u{1}c1\u{85}del\u{7f}",
            "日本語 / パス",
        ];
        for input in cases {
            let mut out = String::from("pre");
            push_md_code(&mut out, input);
            assert_eq!(&out[3..], md_code(input), "{input:?}");
        }
    }

    #[test]
    fn pre_blocks_keep_line_breaks() {
        for format in [OutputFormat::Markdown, OutputFormat::Html] {
            let (outcome, meta) = fixture();
            let mut o = opts(format);
            o.depth = 2;
            let mut buf = Vec::new();
            output_for_test(&mut buf, &outcome, &meta, &o).unwrap();
            let s = String::from_utf8(buf).unwrap();
            let start = s.find("<pre>").expect("pre block") + "<pre>".len();
            let end = start + s[start..].find("</pre>").expect("pre end");
            let pre = &s[start..end];
            assert!(
                pre.contains('\n'),
                "{format:?} tree should span lines: {pre}"
            );
            assert!(pre.lines().count() >= 2, "{format:?} tree too short: {pre}");
        }
    }

    #[test]
    fn push_html_escape_matches_string_helper() {
        let cases = [
            "plain/path.txt",
            "a & b < c > d \" e ' f",
            "tab\tnewline\nctrl\u{1}c1\u{85}",
            "日本語 / パス",
        ];
        for input in cases {
            let mut out = String::from("pre");
            push_html_escape(&mut out, input);
            assert_eq!(&out[3..], html_escape(input), "{input:?}");
        }
    }

    #[test]
    fn write_html_escape_pre_matches_string_helper() {
        let cases = [
            "plain\ntree line\n",
            "a & b < c > d \" e ' f\n",
            "tab\tcr\rctrl\u{1}del\u{7f}\n",
            "日本語 / パス\n",
            "c1\u{85}control\n",
        ];
        for input in cases {
            let mut out = Vec::new();
            write_html_escape_pre(&mut out, input).unwrap();
            assert_eq!(
                String::from_utf8(out).unwrap(),
                html_escape_pre(input),
                "{input:?}"
            );
        }
    }

    #[test]
    fn escaped_tree_render_matches_html_pre_escape() {
        let (mut outcome, meta) = fixture();
        outcome
            .tree
            .push_child_capped(0, OsStr::new("a&b\"c'd"), Node::file(0, 1, 1, 1, 0), 100)
            .unwrap();
        let mut o = opts(OutputFormat::Tree);
        o.depth = 2;
        o.top = 0;
        let plain = super::text::render_tree(&outcome, &meta, &o, false);
        let escaped = super::text::render_tree_html_escaped(&outcome, &meta, &o);
        assert_eq!(escaped, html_escape_pre(&plain));
        assert!(escaped.contains("a&amp;b&quot;c&#39;d"));
        assert!(escaped.contains("&lt;script&gt;|x"));
    }

    #[test]
    fn html_is_self_contained_and_escaped() {
        let (outcome, meta) = fixture();
        let mut buf = Vec::new();
        output_for_test(&mut buf, &outcome, &meta, &opts(OutputFormat::Html)).unwrap();
        let s = String::from_utf8(buf).unwrap();
        assert!(s.contains("Content-Security-Policy"));
        assert!(!s.contains("http://"));
        assert!(!s.contains("https://"));
        assert!(!s.contains("<script src"));
        assert!(!s.contains("<link "));
        assert!(s.contains("&lt;script&gt;"));
        assert!(!s.contains("<script>|x"));
    }

    #[test]
    fn html_and_markdown_do_not_emit_external_urls() {
        let (outcome, meta) = fixture();
        for format in [OutputFormat::Html, OutputFormat::Markdown] {
            let mut buf = Vec::new();
            output_for_test(&mut buf, &outcome, &meta, &opts(format)).unwrap();
            let s = String::from_utf8(buf).unwrap();
            assert!(!s.contains("http://"));
            assert!(!s.contains("https://"));
        }
    }

    #[test]
    fn blocked_dirs_are_labeled_not_links() {
        // -x 境界などで走査しない実ディレクトリは "(link)" ではなく
        // "(対象外)" と表示される。
        let mut tree = Tree::with_root(OsStr::new("/root"), 0);
        tree.push_child_capped(0, OsStr::new("other-fs"), Node::blocked(0, 1, 0), 100)
            .unwrap();
        tree.push_child_capped(0, OsStr::new("l"), Node::other(0, 1, 0, 0, 0), 100)
            .unwrap();
        tree.aggregate();
        let outcome = ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: 2,
            dirs: 0,
            error_count: 0,
            bytes_alloc: 0,
            bytes_logical: 0,
            elapsed: Duration::from_millis(1),
            root: PathBuf::from("/root"),
        };
        let (_, meta) = fixture();
        for format in [OutputFormat::Tree, OutputFormat::Flat] {
            let mut buf = Vec::new();
            output_for_test(&mut buf, &outcome, &meta, &opts(format)).unwrap();
            let s = String::from_utf8(buf).unwrap();
            assert!(s.contains("other-fs (対象外)"), "{format:?}: {s}");
        }
        // リンクは従来どおり "(link)"。
        let mut buf = Vec::new();
        output_for_test(&mut buf, &outcome, &meta, &opts(OutputFormat::Tree)).unwrap();
        let s = String::from_utf8(buf).unwrap();
        assert!(s.contains("l (link)"), "{s}");

        for format in [
            OutputFormat::Report,
            OutputFormat::Markdown,
            OutputFormat::Html,
        ] {
            let mut buf = Vec::new();
            output_for_test(&mut buf, &outcome, &meta, &opts(format)).unwrap();
            let s = String::from_utf8(buf).unwrap();
            assert!(s.contains("対象外"), "{format:?}: {s}");
        }

        let mut json = Vec::new();
        crate::report::write_json(&mut json, &outcome, &meta).unwrap();
        let s = String::from_utf8(json).unwrap();
        assert!(s.contains("\"blocked_folders\":1"), "{s}");

        let mut csv = Vec::new();
        crate::report::write_csv(&mut csv, &outcome, &meta).unwrap();
        let s = String::from_utf8(csv).unwrap();
        assert!(s.contains("scan_blocked,schema_version"), "{s}");
    }

    #[test]
    fn incomplete_scan_is_announced_in_all_formats() {
        let (mut outcome, mut meta) = fixture();
        outcome.error_count = 1;
        outcome
            .errors
            .push(scan_error("/root/denied", "permission denied"));
        meta.errors = 1;

        for format in [
            OutputFormat::Report,
            OutputFormat::Markdown,
            OutputFormat::Html,
        ] {
            let mut buf = Vec::new();
            output_for_test(&mut buf, &outcome, &meta, &opts(format)).unwrap();
            let s = String::from_utf8(buf).unwrap();
            assert!(s.contains("不完全"), "{format:?}: {s}");
        }

        let mut json = Vec::new();
        crate::report::write_json(&mut json, &outcome, &meta).unwrap();
        let s = String::from_utf8(json).unwrap();
        assert!(s.contains("\"incomplete\":true"), "{s}");
    }

    #[test]
    fn truncated_error_list_is_announced() {
        let (mut outcome, mut meta) = fixture();
        for i in 0..2 {
            outcome
                .errors
                .push(scan_error(&format!("/root/denied{i}"), "permission denied"));
        }
        outcome.error_count = 1005;
        meta.errors = 1005;

        for format in [OutputFormat::Markdown, OutputFormat::Html] {
            let mut buf = Vec::new();
            output_for_test(&mut buf, &outcome, &meta, &opts(format)).unwrap();
            let s = String::from_utf8(buf).unwrap();
            assert!(s.contains("先頭 2 件"), "{format:?}: {s}");
        }

        let mut json = Vec::new();
        crate::report::write_json(&mut json, &outcome, &meta).unwrap();
        let s = String::from_utf8(json).unwrap();
        assert!(s.contains("\"errors_truncated\":true"), "{s}");
    }

    #[test]
    fn csv_includes_scan_summary() {
        let (outcome, mut meta) = fixture();
        meta.cancelled = true;
        meta.truncated = true;
        meta.errors = 2;

        let mut buf = Vec::new();
        output_for_test(&mut buf, &outcome, &meta, &opts(OutputFormat::Csv)).unwrap();
        let s = String::from_utf8(buf).unwrap();
        let mut lines = s.lines();
        assert!(
            lines.next().unwrap().ends_with(
                "truncated,cancelled,scan_truncated,scan_errors,allocated_collected,scan_blocked,schema_version,shared_once,shared_blocks_exact,shared_blocks_baseline"
            ),
            "{s}"
        );
        let root = lines.next().unwrap();
        assert!(
            root.ends_with(&format!(
                ",false,true,true,2,true,0,{},,false,false",
                crate::report::SCHEMA_VERSION
            )),
            "{root}"
        );
    }

    #[test]
    fn volume_info_is_rendered_in_reports_and_json() {
        let (outcome, mut meta) = fixture();
        meta.volume = Some(crate::scan::platform::VolumeInfo {
            filesystem: Some("ReFS".into()),
            total_bytes: Some(100 * 1024 * 1024),
            available_bytes: Some(25 * 1024 * 1024),
        });
        for format in [
            OutputFormat::Report,
            OutputFormat::Markdown,
            OutputFormat::Html,
        ] {
            let mut buf = Vec::new();
            output_for_test(&mut buf, &outcome, &meta, &opts(format)).unwrap();
            let s = String::from_utf8(buf).unwrap();
            assert!(s.contains("ReFS"), "{format:?}: {s}");
            assert!(
                s.contains("ファイルシステム") && s.contains("空き容量"),
                "{format:?}: {s}"
            );
        }
        let mut json = Vec::new();
        crate::report::write_json(&mut json, &outcome, &meta).unwrap();
        let s = String::from_utf8(json).unwrap();
        assert!(
            s.contains(
                "\"volume\":{\"filesystem\":\"ReFS\",\"total_bytes\":104857600,\"available_bytes\":26214400}"
            ),
            "{s}"
        );

        meta.volume = None;
        let mut json = Vec::new();
        crate::report::write_json(&mut json, &outcome, &meta).unwrap();
        let s = String::from_utf8(json).unwrap();
        assert!(s.contains("\"volume\":null"), "{s}");
    }

    #[test]
    fn shared_blocks_note_is_rendered_only_when_applied() {
        let (mut outcome, meta) = fixture();
        for format in [
            OutputFormat::Report,
            OutputFormat::Markdown,
            OutputFormat::Html,
        ] {
            let mut buf = Vec::new();
            output_for_test(&mut buf, &outcome, &meta, &opts(format)).unwrap();
            let s = String::from_utf8(buf).unwrap();
            assert!(!s.contains("共有ブロック"), "{format:?}: {s}");
        }

        outcome.tree.shared_blocks = crate::scan::shared::SharedBlockSummary {
            applied: true,
            published: true,
            shared_blocks_once: Some(1234),
            exact: false,
            baseline: false,
            statuses: vec![crate::scan::shared::SharedBlockStatus::UnverifiedApi],
        };
        for format in [
            OutputFormat::Report,
            OutputFormat::Markdown,
            OutputFormat::Html,
        ] {
            let mut buf = Vec::new();
            output_for_test(&mut buf, &outcome, &meta, &opts(format)).unwrap();
            let s = String::from_utf8(buf).unwrap();
            assert!(s.contains("共有ブロック"), "{format:?}: {s}");
            assert!(s.contains("一部判定不能"), "{format:?}: {s}");
        }

        let mut buf = Vec::new();
        let mut options = opts(OutputFormat::Report);
        options.locale = Locale::En;
        output_for_test(&mut buf, &outcome, &meta, &options).unwrap();
        let s = String::from_utf8(buf).unwrap();
        assert!(s.contains("Shared blocks"), "{s}");
        assert!(s.contains("partly unverified"), "{s}");
    }

    #[test]
    fn json_uses_null_for_unknown_mtime() {
        let (outcome, meta) = fixture();
        let mut json = Vec::new();
        crate::report::write_json(&mut json, &outcome, &meta).unwrap();
        let s = String::from_utf8(json).unwrap();
        assert!(s.contains("\"mtime\":null"), "{s}");
    }

    #[test]
    fn json_round_trip_validates_schema_types_and_order() {
        let (outcome, meta) = fixture();
        let mut json = Vec::new();
        crate::report::write_json(&mut json, &outcome, &meta).unwrap();
        let s = String::from_utf8(json).unwrap();

        let report: JsonReport = serde_json::from_str(&s).expect("JSON を全体再解析できる");
        assert_eq!(report.schema_version, crate::report::SCHEMA_VERSION);
        assert_eq!(report.dskr_version, "test");
        assert_eq!(report.generated_at, "2026-01-01T00:00:00.000Z");
        assert_eq!(report.root, "/root");
        assert_eq!(report.root_kind, "local");
        assert_eq!(report.profile, "local");
        assert_eq!(report.metric, "allocated");
        assert!(report.allocated_collected);
        assert!(!report.cancelled);
        assert!(!report.truncated);
        assert!(!report.incomplete);
        assert!(!report.errors_truncated);
        assert_eq!(report.blocked_folders, 0);
        assert_eq!(report.stats.entries, meta.entries);
        assert_eq!(report.stats.dirs, meta.dirs);
        assert_eq!(report.stats.errors, meta.errors);
        assert_eq!(report.stats.elapsed_ms, meta.elapsed_ms as u64);
        assert_eq!(report.stats.threads, meta.threads as u64);
        assert!(report.options.is_object(), "{:?}", report.options);
        assert!(report.errors.is_empty());
        assert_eq!(report.tree.name, "/root");
        assert_eq!(report.tree.kind, "dir");
        assert_eq!(report.tree.mtime, None);

        // 親子関係と兄弟の順序を Tree と突き合わせる。
        let mut stack = vec![(&report.tree, outcome.tree.root)];
        let mut seen = 0usize;
        while let Some((jn, idx)) = stack.pop() {
            let n = outcome.tree.node(idx);
            seen += 1;
            assert_eq!(jn.name, outcome.tree.name(idx).to_string_lossy());
            assert_eq!(jn.kind, kind_label(n.kind));
            assert_eq!(jn.allocated, n.total_alloc);
            assert_eq!(jn.logical, n.total_logical);
            assert_eq!(jn.files, u64::from(n.file_count));
            assert_eq!(jn.dirs, u64::from(n.dir_count));
            assert_eq!(jn.errors, u64::from(n.err_count));
            assert_eq!(jn.mtime, if n.mtime == 0 { None } else { Some(n.mtime) });
            assert_eq!(jn.truncated, n.truncated);
            let children = outcome.tree.children(idx);
            assert_eq!(jn.children.len(), children.len());
            for (child_json, &child_idx) in jn.children.iter().zip(children) {
                stack.push((child_json, child_idx));
            }
        }
        assert_eq!(seen, outcome.tree.nodes.len());
    }

    #[test]
    fn json_round_trip_escapes_unicode_newline_quote_and_backslash() {
        let names = [
            "空 白",
            "line\nbreak",
            "quote\"x",
            "back\\slash",
            "tab\tname",
            "ctrl\u{1}name",
        ];
        let mut tree = Tree::with_root(OsStr::new("/root"), 0);
        for (i, name) in names.iter().enumerate() {
            tree.push_child_capped(0, OsStr::new(*name), Node::file(0, 1, 1, 1, i as i64), 100)
                .unwrap();
        }
        tree.aggregate();
        let outcome = ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: names.len() as u64,
            dirs: 0,
            error_count: 0,
            bytes_alloc: names.len() as u64,
            bytes_logical: names.len() as u64,
            elapsed: Duration::from_millis(1),
            root: PathBuf::from("/root"),
        };
        let (_, meta) = fixture();
        let mut json = Vec::new();
        crate::report::write_json(&mut json, &outcome, &meta).unwrap();
        let s = String::from_utf8(json).unwrap();

        let report: JsonReport =
            serde_json::from_str(&s).expect("特殊文字を含む JSON を再解析できる");
        let actual: Vec<&str> = report
            .tree
            .children
            .iter()
            .map(|n| n.name.as_str())
            .collect();
        assert_eq!(actual, names);

        assert!(s.contains("\\n"), "改行をエスケープする: {s}");
        assert!(s.contains("\\\""), "引用符をエスケープする: {s}");
        assert!(s.contains("\\\\"), "バックスラッシュをエスケープする: {s}");
        assert!(s.contains("\\t"), "タブをエスケープする: {s}");
        assert!(s.contains("\\u0001"), "制御文字をエスケープする: {s}");
    }

    /// JSON (schema 2) の `errors[].code` の値域を固定する。
    /// code は dskr の reason code (スネークケース) で、OS のエラーコードとは別物。
    #[test]
    fn json_error_codes_are_stable_reason_codes() {
        let (mut outcome, mut meta) = fixture();
        outcome.errors = vec![
            scan_error("/root/a", "read_dir failed"),
            scan_error_kind_helper(
                "/root/b",
                ScanErrorKind::ReaddirIterFailed {
                    source: OsError::new(Some(13), "permission denied"),
                },
            ),
            scan_error_kind_helper("/root/c", ScanErrorKind::AllocatedUnavailable),
        ];
        meta.errors = 3;

        let mut json = Vec::new();
        crate::report::write_json(&mut json, &outcome, &meta).unwrap();
        let s = String::from_utf8(json).unwrap();
        // OS の生文字列が JSON に混ざらないこと (B-06)。
        assert!(!s.contains("permission denied"), "{s}");
        assert!(s.contains("\"code\":\"read_dir_failed\""), "{s}");
        assert!(s.contains("\"code\":\"readdir_iter_failed\""), "{s}");
        assert!(s.contains("\"code\":\"allocated_unavailable\""), "{s}");
    }

    #[test]
    fn json_round_trip_reports_incomplete_and_truncated_errors() {
        let (mut outcome, mut meta) = fixture();
        outcome.error_count = 1005;
        outcome.errors.push(scan_error("/root/a\nb", "quote\"\\"));
        outcome
            .errors
            .push(scan_error("/root/denied", "permission denied"));
        meta.errors = 1005;
        meta.truncated = true;
        meta.cancelled = true;

        let mut json = Vec::new();
        crate::report::write_json(&mut json, &outcome, &meta).unwrap();
        let s = String::from_utf8(json).unwrap();
        let report: JsonReport = serde_json::from_str(&s).expect("エラー情報を再解析できる");

        assert!(report.incomplete);
        assert!(report.errors_truncated);
        assert!(report.truncated);
        assert!(report.cancelled);
        assert_eq!(report.stats.errors, 1005);
        assert_eq!(report.errors.len(), 2);
        assert_eq!(report.errors[0].path, "/root/a\nb");
        assert_eq!(report.errors[0].code, "read_dir_failed");
        assert_eq!(report.errors[1].path, "/root/denied");
    }

    /// エラーを含む人間向け出力 (text / Markdown / HTML) が、Locale に応じた
    /// メッセージを使うことを確認する。en の生成文字列に CJK が混ざらない。
    #[test]
    fn human_output_renders_scan_errors_per_locale() {
        let (mut outcome, mut meta) = fixture();
        outcome
            .errors
            .push(scan_error("/root/denied", "permission denied"));
        meta.errors = 1;

        for format in [
            OutputFormat::Report,
            OutputFormat::Markdown,
            OutputFormat::Html,
        ] {
            let mut buf = Vec::new();
            let mut options = opts(format);
            options.locale = Locale::En;
            output_for_test(&mut buf, &outcome, &meta, &options).unwrap();
            let s = String::from_utf8(buf).unwrap();
            assert!(s.contains("permission denied"), "{format:?}: {s}");

            let has_japanese = s.chars().any(|c| {
                matches!(c as u32,
                    0x3040..=0x30FF | 0x31F0..=0x31FF | 0x4E00..=0x9FFF | 0xFF01..=0xFF60
                )
            });
            assert!(!has_japanese, "{format:?}: {s}");
        }

        // ja は正本の文言 (OS 由来の生メッセージ) を使う。
        let mut buf = Vec::new();
        let mut options = opts(OutputFormat::Report);
        options.locale = Locale::Ja;
        output_for_test(&mut buf, &outcome, &meta, &options).unwrap();
        let s = String::from_utf8(buf).unwrap();
        assert!(s.contains("エラー"), "{s}");
        assert!(s.contains("permission denied"), "{s}");
    }

    #[test]
    fn deep_json_full_parse_reaches_deepest_node() {
        let (_, meta) = fixture();
        let outcome = deep_outcome(10_000);
        let mut json = Vec::new();
        crate::report::write_json(&mut json, &outcome, &meta).unwrap();
        assert!(json.ends_with(b"}\n"));

        let expected = preorder_names(&outcome.tree);
        let actual = parse_json_in_large_stack(&json);
        assert_eq!(actual.names.len(), 10_002);
        assert_eq!(actual.names, expected);
        assert_eq!(actual.names.last().map(String::as_str), Some("leaf"));
        assert_eq!(actual.max_depth, 10_001);
        assert_eq!(actual.deepest, "leaf");
    }

    #[test]
    fn deep_csv_keeps_paths_and_order() {
        let (_, meta) = fixture();
        let sep = std::path::MAIN_SEPARATOR;

        let depth = 2_000;
        let outcome = deep_outcome(depth);
        let mut csv = Vec::new();
        crate::report::write_csv(&mut csv, &outcome, &meta).unwrap();
        let s = String::from_utf8(csv).unwrap();
        let lines: Vec<&str> = s.lines().collect();
        assert_eq!(lines.len(), usize::from(depth) + 3); // header + root + dirs + leaf
        assert!(lines[0].starts_with("path,"));
        assert!(lines[1].starts_with("/root,true,"), "{}", lines[1]);
        assert!(
            lines[2].starts_with(&format!("/root{sep}d0,true,")),
            "{}",
            lines[2]
        );
        let leaf = deep_leaf_path(depth);
        assert!(
            lines.last().unwrap().starts_with(&leaf),
            "{}",
            lines.last().unwrap()
        );

        // 10,000 階層は出力が巨大になるため、破棄 Writer で行数と最深行だけ確認する。
        let outcome = deep_outcome(10_000);
        let mut sink = CountingWriter::new();
        crate::report::write_csv(&mut sink, &outcome, &meta).unwrap();
        assert_eq!(sink.lines, 10_003);
        let last = String::from_utf8(sink.last).unwrap();
        assert!(last.starts_with(&deep_leaf_path(10_000)), "{last}");
    }

    #[test]
    fn deep_tree_with_many_siblings_is_preorder_in_json_and_csv() {
        let (_, meta) = fixture();
        let depth = 1_000u16;
        let siblings = 5u16;
        let mut tree = Tree::with_root(OsStr::new("/root"), 0);
        let mut cur = 0;
        for i in 0..depth {
            cur = tree
                .push_child_capped(
                    cur,
                    OsStr::new(&format!("d{i}")),
                    Node::dir(cur, i + 1, 0),
                    u64::from(depth) * u64::from(siblings + 2),
                )
                .unwrap();
            for j in 0..siblings {
                tree.push_child_capped(
                    cur,
                    OsStr::new(&format!("s{i}-{j}")),
                    Node::file(cur, i + 1, 1, 1, 0),
                    u64::from(depth) * u64::from(siblings + 2),
                )
                .unwrap();
            }
        }
        tree.push_child_capped(
            cur,
            OsStr::new("leaf"),
            Node::file(cur, depth + 1, 1, 1, 0),
            u64::from(depth) * u64::from(siblings + 2),
        )
        .unwrap();
        tree.aggregate();
        let outcome = ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: u64::from(depth) * u64::from(siblings + 1) + 1,
            dirs: u64::from(depth),
            error_count: 0,
            bytes_alloc: 1,
            bytes_logical: 1,
            elapsed: Duration::from_millis(1),
            root: PathBuf::from("/root"),
        };

        let expected = preorder_names(&outcome.tree);
        let mut json = Vec::new();
        crate::report::write_json(&mut json, &outcome, &meta).unwrap();
        assert_eq!(parse_json_in_large_stack(&json).names, expected);

        let mut csv = Vec::new();
        crate::report::write_csv(&mut csv, &outcome, &meta).unwrap();
        let s = String::from_utf8(csv).unwrap();
        assert_eq!(s.lines().count(), expected.len() + 1);
    }

    #[test]
    fn json_and_csv_escape_unicode_and_special_names() {
        let (_, meta) = fixture();
        let mut tree = Tree::with_root(OsStr::new("/root"), 0);
        let dir = tree
            .push_child_capped(0, OsStr::new("空 白,quote\"x"), Node::dir(0, 1, 0), 100)
            .unwrap();
        tree.push_child_capped(dir, OsStr::new("a,b\"c"), Node::file(dir, 2, 1, 1, 0), 100)
            .unwrap();
        tree.aggregate();
        let outcome = ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: 3,
            dirs: 1,
            error_count: 0,
            bytes_alloc: 1,
            bytes_logical: 1,
            elapsed: Duration::from_millis(1),
            root: PathBuf::from("/root"),
        };

        let mut json = Vec::new();
        crate::report::write_json(&mut json, &outcome, &meta).unwrap();
        assert_eq!(
            parse_json_in_large_stack(&json).names,
            vec![
                "/root".to_string(),
                "空 白,quote\"x".to_string(),
                "a,b\"c".to_string()
            ]
        );

        let mut csv = Vec::new();
        crate::report::write_csv(&mut csv, &outcome, &meta).unwrap();
        let s = String::from_utf8(csv).unwrap();
        let escaped = |path: &str| format!("\"{}\"", path.replace('"', "\"\""));
        let sep = std::path::MAIN_SEPARATOR;
        let dir_path = format!("/root{sep}空 白,quote\"x");
        assert!(s.contains(&format!("{},true,", escaped(&dir_path))), "{s}");
        let file_path = format!("{dir_path}{sep}a,b\"c");
        assert!(
            s.contains(&format!("{},false,", escaped(&file_path))),
            "{s}"
        );
    }

    fn output_for_test(
        w: &mut dyn Write,
        outcome: &ScanOutcome,
        meta: &ReportMeta,
        opts: &OutputOptions,
    ) -> io::Result<()> {
        write_output(w, outcome, meta, opts)
    }
}
