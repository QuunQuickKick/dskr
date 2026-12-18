//! 共有ブロック (clone / reflink) 集計の OS 非依存部分。
//!
//! 物理 extent の取得は OS 固有モジュールで行い、ここでは範囲の正規化・
//! 和集合・交差・差の計算と、公開用の状態だけを扱う。範囲はすべて
//! 半開区間 `[start, end)` とする。

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(windows)]
pub mod windows;

/// 物理範囲を比較してよいアドレス空間。
///
/// 異なる namespace の値は、数値が同じでも比較しない。Linux の
/// `st_dev` はマウントされたファイルシステム (superblock) 単位、
/// macOS はボリューム単位、Windows はボリューム内のクラスタ番号を表す。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PhysicalNamespace {
    Linux {
        st_dev: u64,
        fsid: [u32; 2],
    },
    /// Btrfs は subvolume ごとに st_dev / statfs.f_fsid が変わり得るため、
    /// Btrfs の FSID だけで束ねる。
    LinuxBtrfs {
        btrfs_fsid: [u8; 16],
    },
    MacOs {
        st_dev: u64,
        fsid: [u32; 2],
        block_size: u32,
    },
    Windows {
        volume_serial: u64,
        cluster_size: u32,
    },
}

/// 同一 namespace 内の物理範囲を共有判定に使えるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressSpaceComparability {
    Verified,
    Unverified,
}

/// ファイルシステムの共有ブロック capability。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedCapability {
    /// 共有機能が存在しないと確認できている。
    CannotShare,
    /// 共有し得る。
    CanShare,
    /// 設定や実装依存で共有し得る。
    Optional,
    /// 判定できない。
    Unknown,
}

/// FIEMAP / FSCTL が返す extent の分類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtentClass {
    /// 通常の written data extent。
    Regular,
    /// preallocation (FIEMAP_EXTENT_UNWRITTEN)。
    Unwritten,
    /// 報告用にマージされた extent (FIEMAP_EXTENT_MERGED)。
    Merged,
    /// 圧縮 (FIEMAP_EXTENT_ENCODED)。
    Encoded,
    /// inline data。
    Inline,
    /// tail-packed data。
    Tail,
    /// ブロック境界に整合しない extent。
    Unaligned,
    Unknown,
}

/// extent の物理範囲を `own_alloc` の集計に使えるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllocatedCorrespondence {
    Verified,
    Unverified,
    Unsupported,
}

/// 共有ブロック集計の状態。JSON の `shared_blocks_status` に使う。
///
/// 宣言順は安定した出力順として使う。新しい状態は末尾に追加する。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SharedBlockStatus {
    Exact,
    Disabled,
    UnsupportedFilesystem,
    UnsupportedPlatform,
    UnsupportedFile,
    UnverifiedAddressSpace,
    /// API の意味論が未検証。現在は profile 判定で baseline にするため
    /// 通常は出力しないが、安定した status code として残す。
    UnverifiedApi,
    QueryFailed,
    UnsupportedExtent,
    ChangedDuringScan,
    ResourceLimitExceeded,
    AllocatedUnavailable,
    OwnerKeyCollision,
    PathIdentityCollision,
    SharedOnceOverflow,
}

impl SharedBlockStatus {
    /// 安定した reason code (英語のスネークケース)。
    pub fn code(self) -> &'static str {
        match self {
            SharedBlockStatus::Exact => "exact",
            SharedBlockStatus::Disabled => "disabled",
            SharedBlockStatus::UnsupportedFilesystem => "unsupported_filesystem",
            SharedBlockStatus::UnsupportedPlatform => "unsupported_platform",
            SharedBlockStatus::UnsupportedFile => "unsupported_file",
            SharedBlockStatus::UnverifiedAddressSpace => "unverified_address_space",
            SharedBlockStatus::UnverifiedApi => "unverified_api",
            SharedBlockStatus::QueryFailed => "query_failed",
            SharedBlockStatus::UnsupportedExtent => "unsupported_extent",
            SharedBlockStatus::ChangedDuringScan => "changed_during_scan",
            SharedBlockStatus::ResourceLimitExceeded => "resource_limit_exceeded",
            SharedBlockStatus::AllocatedUnavailable => "allocated_unavailable",
            SharedBlockStatus::OwnerKeyCollision => "owner_key_collision",
            SharedBlockStatus::PathIdentityCollision => "path_identity_collision",
            SharedBlockStatus::SharedOnceOverflow => "shared_once_overflow",
        }
    }
}

/// 1 回の走査で公開する共有ブロック集計の要約。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SharedBlockSummary {
    /// 機能を適用したか (disabled / allocated 未取得なら false)。
    pub applied: bool,
    /// 公開値を確定できたか。false のとき per-node 値も公開しない。
    pub published: bool,
    /// 全 namespace の `shared_once` 合計。公開できない場合は None。
    pub shared_blocks_once: Option<u64>,
    /// 全 namespace が exact のときだけ true。
    pub exact: bool,
    /// baseline / fallback 値を含むか。
    pub baseline: bool,
    /// 重複を除いた状態。宣言順でソートする。
    pub statuses: Vec<SharedBlockStatus>,
}

impl SharedBlockSummary {
    /// `--shared-blocks` 無効時。
    pub fn disabled() -> Self {
        SharedBlockSummary {
            applied: false,
            published: false,
            shared_blocks_once: None,
            exact: false,
            baseline: false,
            statuses: vec![SharedBlockStatus::Disabled],
        }
    }

    /// 機能を適用したが、公開できる数値がない場合。
    pub fn unavailable(status: SharedBlockStatus) -> Self {
        SharedBlockSummary {
            applied: true,
            published: false,
            shared_blocks_once: None,
            exact: false,
            baseline: false,
            statuses: vec![status],
        }
    }

    /// 状態を宣言順でソートし、重複を除く。
    pub fn normalize_statuses(&mut self) {
        self.statuses.sort_unstable();
        self.statuses.dedup();
    }
}

/// namespace 単位の集計結果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamespaceSharedResult {
    /// 対象として評価したか。
    pub processed: bool,
    /// 物理範囲の dedup を実施したか。
    pub deduplicated: bool,
    /// dedup せず `own_alloc` 合計を fallback として採用したか。
    pub baseline: bool,
    /// 数値を確定できなかったか。
    pub unavailable: bool,
    /// namespace の共有ブロック計上値。
    pub shared_once: Option<u64>,
    /// namespace の dedup 計算が exact か。
    pub exact: bool,
    /// namespace の状態。
    pub statuses: Vec<SharedBlockStatus>,
}

impl NamespaceSharedResult {
    /// 状態を宣言順でソートし、重複を除く。
    pub fn normalize_statuses(&mut self) {
        self.statuses.sort_unstable();
        self.statuses.dedup();
    }
}

/// 共有範囲の上限。実装時に環境に応じて調整する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedBlockLimits {
    pub max_ranges_per_file: usize,
    pub max_ranges_per_namespace: usize,
    pub max_namespace_memory: usize,
    pub max_total_memory: usize,
}

impl Default for SharedBlockLimits {
    fn default() -> Self {
        SharedBlockLimits {
            max_ranges_per_file: 131_072,
            max_ranges_per_namespace: 1_000_000,
            max_namespace_memory: 64 * 1024 * 1024,
            max_total_memory: 256 * 1024 * 1024,
        }
    }
}

/// namespace 集計に渡す 1 ファイル分の入力。
///
/// `ranges` は物理範囲 (sectorsize 丸め済み)。`own_alloc` は
/// `st_blocks * 512`。どちらも `shared` の呼び出し側で取得する。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedFileInput {
    pub node: u32,
    /// 代表選択と owner 順序に使う決定的なキー。
    pub owner_key: Vec<u8>,
    /// `allocated` を取得できなかった場合は None。
    pub own_alloc: Option<u64>,
    /// ファイル内の物理範囲。未正規化でもよい。
    pub ranges: Vec<SharedRange>,
}

/// namespace 単位の集計結果と、Tree へ反映するための値。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamespaceComputation {
    pub result: NamespaceSharedResult,
    /// (node index, final_own_once)。baseline の場合は own_alloc。
    pub per_node: Vec<(u32, u64)>,
    /// 共有関係を持つ node。owner と後続の両方を含む。
    pub shared_nodes: Vec<u32>,
    /// owner 配賦に使った node 順。
    pub owner_order: Vec<u32>,
}

/// OwnerKey を root からの相対コンポーネントで作る。
///
/// 各コンポーネントは u32 little-endian 長 + `OsStr::as_encoded_bytes()`。
/// 区切り文字を使わないため、名前に任意のバイトが含まれても衝突しない。
/// 比較は byte-wise で行い、Unicode 正規化や大小文字変換はしない。
pub fn build_owner_key(
    tree: &crate::scan::node::Tree,
    idx: u32,
) -> Result<Vec<u8>, SharedBlockStatus> {
    let mut components = Vec::new();
    let mut cur = idx;
    while cur != tree.root {
        let node = tree.node(cur);
        if node.parent == u32::MAX {
            break;
        }
        components.push(tree.name(cur));
        cur = node.parent;
    }
    components.reverse();

    let mut key = Vec::new();
    for component in components {
        let bytes = component.as_encoded_bytes();
        let len = u32::try_from(bytes.len()).map_err(|_| SharedBlockStatus::QueryFailed)?;
        key.extend_from_slice(&len.to_le_bytes());
        key.extend_from_slice(bytes);
    }
    Ok(key)
}

/// namespace の共有ブロック集計を行う。
///
/// - ファイルを OwnerKey 順に並べる。
/// - ファイル内範囲を正規化し、`own_alloc` と一致することを検証する。
/// - 既計上 union との交差を `already_counted` として差し引く。
/// - 成功時だけ `shared_nodes` / `per_node` を返す。
///
/// 失敗時は namespace 全体を baseline (`own_alloc` 合計) に戻す。
pub fn compute_namespace(
    mut files: Vec<SharedFileInput>,
    limits: SharedBlockLimits,
) -> NamespaceComputation {
    for file in &mut files {
        normalize_ranges(&mut file.ranges);
    }

    if files
        .iter()
        .any(|f| f.ranges.len() > limits.max_ranges_per_file)
    {
        return namespace_baseline(&files, SharedBlockStatus::ResourceLimitExceeded);
    }

    let Some(total_ranges) = files
        .iter()
        .try_fold(0usize, |acc, f| acc.checked_add(f.ranges.len()))
    else {
        return namespace_baseline(&files, SharedBlockStatus::ResourceLimitExceeded);
    };
    if total_ranges > limits.max_ranges_per_namespace {
        return namespace_baseline(&files, SharedBlockStatus::ResourceLimitExceeded);
    }

    let Some(estimated) = total_ranges
        .checked_mul(std::mem::size_of::<SharedRange>())
        .and_then(|bytes| bytes.checked_add(files.len().saturating_mul(32)))
    else {
        return namespace_baseline(&files, SharedBlockStatus::ResourceLimitExceeded);
    };
    if estimated > limits.max_namespace_memory {
        return namespace_baseline(&files, SharedBlockStatus::ResourceLimitExceeded);
    }

    if files.iter().any(|f| f.own_alloc.is_none()) {
        return namespace_baseline(&files, SharedBlockStatus::AllocatedUnavailable);
    }

    files.sort_unstable_by(|a, b| a.owner_key.cmp(&b.owner_key));
    if files.windows(2).any(|w| w[0].owner_key == w[1].owner_key) {
        return namespace_baseline(&files, SharedBlockStatus::OwnerKeyCollision);
    }

    let mut namespace_union: Vec<SharedRange> = Vec::with_capacity(total_ranges);
    let mut next_union: Vec<SharedRange> = Vec::with_capacity(total_ranges);
    let mut range_refs: Vec<(u32, SharedRange)> = Vec::with_capacity(total_ranges);
    let mut per_node: Vec<(u32, u64)> = Vec::with_capacity(files.len());
    let mut owner_order: Vec<u32> = Vec::with_capacity(files.len());
    let mut shared_once = 0u64;

    for file in &mut files {
        let Some(own_alloc) = file.own_alloc else {
            return namespace_baseline(&files, SharedBlockStatus::AllocatedUnavailable);
        };
        let Some(file_union_len) = union_len(&file.ranges) else {
            return namespace_baseline(&files, SharedBlockStatus::SharedOnceOverflow);
        };
        if file_union_len != own_alloc {
            return namespace_baseline(&files, SharedBlockStatus::UnsupportedExtent);
        }

        let Some(already_counted) = intersection_len(&namespace_union, &file.ranges) else {
            return namespace_baseline(&files, SharedBlockStatus::SharedOnceOverflow);
        };
        let Some(newly_counted) = difference_len(&file.ranges, &namespace_union) else {
            return namespace_baseline(&files, SharedBlockStatus::SharedOnceOverflow);
        };
        if already_counted.checked_add(newly_counted) != Some(file_union_len) {
            return namespace_baseline(&files, SharedBlockStatus::QueryFailed);
        }
        let Some(final_own_once) = own_alloc.checked_sub(already_counted) else {
            return namespace_baseline(&files, SharedBlockStatus::QueryFailed);
        };
        let Some(next_shared_once) = shared_once.checked_add(final_own_once) else {
            return namespace_baseline(&files, SharedBlockStatus::SharedOnceOverflow);
        };
        shared_once = next_shared_once;

        union_into(&namespace_union, &file.ranges, &mut next_union);
        std::mem::swap(&mut namespace_union, &mut next_union);

        owner_order.push(file.node);
        per_node.push((file.node, final_own_once));
        range_refs.extend(file.ranges.iter().copied().map(|range| (file.node, range)));
    }

    let Some(namespace_union_len) = union_len(&namespace_union) else {
        return namespace_baseline(&files, SharedBlockStatus::SharedOnceOverflow);
    };
    if namespace_union_len != shared_once {
        return namespace_baseline(&files, SharedBlockStatus::QueryFailed);
    }

    let shared_nodes = detect_shared_nodes(&mut range_refs);
    NamespaceComputation {
        result: NamespaceSharedResult {
            processed: true,
            deduplicated: true,
            baseline: false,
            unavailable: false,
            shared_once: Some(shared_once),
            exact: true,
            statuses: vec![SharedBlockStatus::Exact],
        },
        per_node,
        shared_nodes,
        owner_order,
    }
}

/// namespace 全体を baseline に戻す。
fn namespace_baseline(
    files: &[SharedFileInput],
    status: SharedBlockStatus,
) -> NamespaceComputation {
    let mut total = 0u64;
    let mut available = true;
    let mut overflowed = false;
    let mut per_node = Vec::with_capacity(files.len());
    for file in files {
        match file.own_alloc {
            Some(value) => {
                let Some(next) = total.checked_add(value) else {
                    available = false;
                    overflowed = true;
                    per_node.clear();
                    break;
                };
                total = next;
                per_node.push((file.node, value));
            }
            None => {
                available = false;
                per_node.clear();
                break;
            }
        }
    }

    let mut statuses = vec![status];
    if overflowed {
        statuses.push(SharedBlockStatus::SharedOnceOverflow);
    }
    statuses.sort_unstable();
    statuses.dedup();
    NamespaceComputation {
        result: NamespaceSharedResult {
            processed: true,
            deduplicated: false,
            baseline: true,
            unavailable: !available,
            shared_once: available.then_some(total),
            exact: false,
            statuses,
        },
        per_node,
        shared_nodes: Vec::new(),
        owner_order: Vec::new(),
    }
}

/// 物理範囲の重複から `shared_nodes` を求める。
///
/// 範囲は `(node, range)`。start 昇順に並べ、重複区間の連結成分を作る。
/// 成分内に異なる node が2つ以上あれば、その成分の全 node を返す。
fn detect_shared_nodes(range_refs: &mut [(u32, SharedRange)]) -> Vec<u32> {
    range_refs.sort_unstable_by_key(|&(node, range)| (range.start, range.end, node));

    let mut shared = Vec::new();
    let mut component_nodes = Vec::new();
    let mut component_max_end = 0u64;

    let close = |nodes: &mut Vec<u32>, shared: &mut Vec<u32>| {
        nodes.sort_unstable();
        nodes.dedup();
        if nodes.len() > 1 {
            shared.extend_from_slice(nodes);
        }
        nodes.clear();
    };

    for &(node, range) in range_refs.iter() {
        if range.start >= component_max_end {
            close(&mut component_nodes, &mut shared);
            component_max_end = 0;
        }
        component_nodes.push(node);
        component_max_end = component_max_end.max(range.end);
    }
    close(&mut component_nodes, &mut shared);

    shared.sort_unstable();
    shared.dedup();
    shared
}

/// 半開区間 `[start, end)`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SharedRange {
    pub start: u64,
    pub end: u64,
}

impl SharedRange {
    /// 空でない範囲を作る。`start >= end` は None。
    pub fn new(start: u64, end: u64) -> Option<Self> {
        (start < end).then_some(SharedRange { start, end })
    }

    /// 範囲長。`start < end` が保証されているため減算は安全。
    pub fn len(self) -> u64 {
        self.end - self.start
    }

    /// 空範囲か。`SharedRange::new` は空範囲を返さないため常に false。
    pub fn is_empty(self) -> bool {
        self.start >= self.end
    }
}

/// 範囲を start 昇順に並べ、重複・隣接をマージする。
///
/// 半開区間なので `next.start == current.end` の隣接もマージしてよい。
/// 空範囲 (`start >= end`) は捨てる。
pub fn normalize_ranges(ranges: &mut Vec<SharedRange>) {
    ranges.retain(|r| r.start < r.end);
    ranges.sort_unstable();

    let mut write = 0;
    for read in 0..ranges.len() {
        let r = ranges[read];
        if write > 0 && r.start <= ranges[write - 1].end {
            if r.end > ranges[write - 1].end {
                ranges[write - 1].end = r.end;
            }
        } else {
            ranges[write] = r;
            write += 1;
        }
    }
    ranges.truncate(write);
}

/// 正規化済み範囲の union 長。加算 overflow は None。
pub fn union_len(ranges: &[SharedRange]) -> Option<u64> {
    debug_assert!(ranges.windows(2).all(|w| w[0].end < w[1].start));
    let mut total = 0u64;
    for r in ranges {
        total = total.checked_add(r.len())?;
    }
    Some(total)
}

/// 正規化済み範囲どうしの交差長。加算 overflow は None。
pub fn intersection_len(a: &[SharedRange], b: &[SharedRange]) -> Option<u64> {
    debug_assert!(a.windows(2).all(|w| w[0].end < w[1].start));
    debug_assert!(b.windows(2).all(|w| w[0].end < w[1].start));

    let (mut i, mut j) = (0, 0);
    let mut total = 0u64;
    while i < a.len() && j < b.len() {
        let start = a[i].start.max(b[j].start);
        let end = a[i].end.min(b[j].end);
        if start < end {
            total = total.checked_add(end - start)?;
        }
        if a[i].end <= b[j].end {
            i += 1;
        } else {
            j += 1;
        }
    }
    Some(total)
}

/// 正規化済み範囲 `a` から `b` を除いた長さ。加算 overflow は None。
pub fn difference_len(a: &[SharedRange], b: &[SharedRange]) -> Option<u64> {
    let a_len = union_len(a)?;
    let overlap = intersection_len(a, b)?;
    a_len.checked_sub(overlap)
}

/// 正規化済み範囲 `a` と `b` の union を `out` に書き出す。
///
/// `out` は呼び出し側で事前に確保しておく。関数内では追加の reserve を
/// 行わない。書き出した範囲は正規化済み (start 昇順・重複/隣接なし)。
pub fn union_into(a: &[SharedRange], b: &[SharedRange], out: &mut Vec<SharedRange>) {
    debug_assert!(a.windows(2).all(|w| w[0].end < w[1].start));
    debug_assert!(b.windows(2).all(|w| w[0].end < w[1].start));
    out.clear();

    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        let next = if j >= b.len() || (i < a.len() && a[i].start <= b[j].start) {
            let r = a[i];
            i += 1;
            r
        } else {
            let r = b[j];
            j += 1;
            r
        };

        if let Some(last) = out.last_mut() {
            if next.start <= last.end {
                if next.end > last.end {
                    last.end = next.end;
                }
                continue;
            }
        }
        out.push(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::node::{Node, Tree};
    use std::ffi::OsStr;

    fn r(start: u64, end: u64) -> SharedRange {
        SharedRange::new(start, end).unwrap()
    }

    fn input(node: u32, key: &[u8], own_alloc: u64, ranges: Vec<SharedRange>) -> SharedFileInput {
        SharedFileInput {
            node,
            owner_key: key.to_vec(),
            own_alloc: Some(own_alloc),
            ranges,
        }
    }

    #[test]
    fn empty_ranges_are_rejected() {
        assert!(SharedRange::new(0, 0).is_none());
        assert!(SharedRange::new(10, 5).is_none());
        assert_eq!(SharedRange::new(5, 10).unwrap().len(), 5);
    }

    #[test]
    fn normalize_merges_overlap_and_adjacent() {
        let mut ranges = vec![r(20, 30), r(0, 10), r(10, 20), r(5, 15)];
        normalize_ranges(&mut ranges);
        assert_eq!(ranges, vec![r(0, 30)]);
    }

    #[test]
    fn normalize_keeps_gaps() {
        let mut ranges = vec![r(0, 10), r(20, 30), r(40, 50)];
        normalize_ranges(&mut ranges);
        assert_eq!(ranges, vec![r(0, 10), r(20, 30), r(40, 50)]);
    }

    #[test]
    fn union_and_intersection_and_difference() {
        let a = vec![r(0, 10), r(20, 30)];
        let b = vec![r(5, 25)];
        assert_eq!(union_len(&a), Some(20));
        assert_eq!(intersection_len(&a, &b), Some(10));
        assert_eq!(difference_len(&a, &b), Some(10));
    }

    #[test]
    fn intersection_handles_nested_ranges() {
        let a = vec![r(0, 100)];
        let b = vec![r(10, 20), r(30, 40), r(90, 110)];
        assert_eq!(intersection_len(&a, &b), Some(30));
        assert_eq!(difference_len(&a, &b), Some(70));
    }

    #[test]
    fn union_into_merges_adjacent() {
        let a = vec![r(0, 10), r(20, 30)];
        let b = vec![r(10, 20), r(40, 50)];
        let mut out = Vec::new();
        union_into(&a, &b, &mut out);
        assert_eq!(out, vec![r(0, 30), r(40, 50)]);
    }

    #[test]
    fn maximum_range_length_is_supported() {
        let ranges = vec![r(0, u64::MAX)];
        assert_eq!(union_len(&ranges), Some(u64::MAX));
    }

    #[test]
    fn status_codes_and_order_are_stable() {
        let mut statuses = vec![
            SharedBlockStatus::QueryFailed,
            SharedBlockStatus::Exact,
            SharedBlockStatus::Exact,
        ];
        statuses.sort_unstable();
        statuses.dedup();
        assert_eq!(
            statuses,
            vec![SharedBlockStatus::Exact, SharedBlockStatus::QueryFailed]
        );
        assert_eq!(SharedBlockStatus::Exact.code(), "exact");
        assert_eq!(
            SharedBlockStatus::ResourceLimitExceeded.code(),
            "resource_limit_exceeded"
        );
    }

    #[test]
    fn disabled_summary_has_no_value() {
        let summary = SharedBlockSummary::disabled();
        assert!(!summary.applied);
        assert!(!summary.published);
        assert_eq!(summary.shared_blocks_once, None);
        assert_eq!(summary.statuses, vec![SharedBlockStatus::Disabled]);
    }

    #[test]
    fn unavailable_summary_is_not_published() {
        let summary = SharedBlockSummary::unavailable(SharedBlockStatus::QueryFailed);
        assert!(summary.applied);
        assert!(!summary.published);
        assert_eq!(summary.shared_blocks_once, None);
        assert!(!summary.exact);
    }

    #[test]
    fn namespace_result_defaults_to_unprocessed() {
        let result = NamespaceSharedResult::default();
        assert!(!result.processed);
        assert!(!result.deduplicated);
        assert!(!result.baseline);
        assert!(!result.unavailable);
        assert_eq!(result.shared_once, None);
    }

    #[test]
    fn three_way_share_is_counted_once() {
        let files = vec![
            input(1, b"a", 100, vec![r(0, 100)]),
            input(2, b"b", 10, vec![r(10, 20)]),
            input(3, b"c", 10, vec![r(30, 40)]),
        ];
        let out = compute_namespace(files, SharedBlockLimits::default());
        assert!(out.result.deduplicated);
        assert!(out.result.exact);
        assert_eq!(out.result.shared_once, Some(100));
        assert_eq!(out.per_node, vec![(1, 100), (2, 0), (3, 0)]);
        assert_eq!(out.owner_order, vec![1, 2, 3]);
        assert_eq!(out.shared_nodes, vec![1, 2, 3]);
    }

    #[test]
    fn partial_rewrite_keeps_private_bytes() {
        let files = vec![
            input(1, b"a", 100, vec![r(0, 100)]),
            input(2, b"b", 100, vec![r(0, 90), r(100, 110)]),
        ];
        let out = compute_namespace(files, SharedBlockLimits::default());
        assert_eq!(out.result.shared_once, Some(110));
        assert_eq!(out.per_node, vec![(1, 100), (2, 10)]);
        assert_eq!(out.shared_nodes, vec![1, 2]);
    }

    #[test]
    fn owner_is_selected_by_owner_key() {
        let files = vec![
            input(2, b"b", 10, vec![r(0, 10)]),
            input(1, b"a", 10, vec![r(0, 10)]),
        ];
        let out = compute_namespace(files, SharedBlockLimits::default());
        assert_eq!(out.owner_order, vec![1, 2]);
        assert_eq!(out.per_node, vec![(1, 10), (2, 0)]);
        assert_eq!(out.shared_nodes, vec![1, 2]);
    }

    #[test]
    fn nested_and_disjoint_ranges_mark_all_participants() {
        let files = vec![
            input(1, b"a", 20, vec![r(0, 10), r(100, 110)]),
            input(2, b"b", 10, vec![r(5, 15)]),
            input(3, b"c", 10, vec![r(105, 115)]),
        ];
        let out = compute_namespace(files, SharedBlockLimits::default());
        assert_eq!(out.result.shared_once, Some(30));
        assert_eq!(out.shared_nodes, vec![1, 2, 3]);
    }

    #[test]
    fn adjacent_ranges_are_not_shared() {
        let files = vec![
            input(1, b"a", 10, vec![r(0, 10)]),
            input(2, b"b", 10, vec![r(10, 20)]),
        ];
        let out = compute_namespace(files, SharedBlockLimits::default());
        assert_eq!(out.result.shared_once, Some(20));
        assert!(out.shared_nodes.is_empty());
    }

    #[test]
    fn duplicate_owner_key_rolls_back_namespace() {
        let files = vec![
            input(1, b"same", 10, vec![r(0, 10)]),
            input(2, b"same", 10, vec![r(10, 20)]),
        ];
        let out = compute_namespace(files, SharedBlockLimits::default());
        assert!(out.result.baseline);
        assert_eq!(out.result.shared_once, Some(20));
        assert_eq!(
            out.result.statuses,
            vec![SharedBlockStatus::OwnerKeyCollision]
        );
        assert!(out.shared_nodes.is_empty());
    }

    #[test]
    fn own_alloc_mismatch_rolls_back_namespace() {
        let files = vec![input(1, b"a", 20, vec![r(0, 10)])];
        let out = compute_namespace(files, SharedBlockLimits::default());
        assert!(out.result.baseline);
        assert_eq!(
            out.result.statuses,
            vec![SharedBlockStatus::UnsupportedExtent]
        );
    }

    #[test]
    fn resource_limit_rolls_back_namespace() {
        let limits = SharedBlockLimits {
            max_ranges_per_file: 1,
            ..SharedBlockLimits::default()
        };
        let files = vec![input(1, b"a", 20, vec![r(0, 10), r(20, 30)])];
        let out = compute_namespace(files, limits);
        assert!(out.result.baseline);
        assert_eq!(
            out.result.statuses,
            vec![SharedBlockStatus::ResourceLimitExceeded]
        );
    }

    #[test]
    fn unavailable_own_alloc_produces_no_value() {
        let mut file = input(1, b"a", 10, vec![r(0, 10)]);
        file.own_alloc = None;
        let out = compute_namespace(vec![file], SharedBlockLimits::default());
        assert!(out.result.baseline);
        assert!(out.result.unavailable);
        assert_eq!(out.result.shared_once, None);
        assert!(out.per_node.is_empty());
        assert_eq!(
            out.result.statuses,
            vec![SharedBlockStatus::AllocatedUnavailable]
        );
    }

    #[test]
    fn owner_key_is_length_prefixed() {
        let mut tree = Tree::with_root(OsStr::new("root"), 0);
        let a = tree
            .push_child_capped(
                tree.root,
                OsStr::new("a"),
                Node::file(tree.root, 1, 0, 0, 0),
                100,
            )
            .unwrap();
        let b = tree
            .push_child_capped(a, OsStr::new("b"), Node::file(a, 2, 0, 0, 0), 100)
            .unwrap();

        assert_eq!(
            build_owner_key(&tree, b).unwrap(),
            vec![1, 0, 0, 0, b'a', 1, 0, 0, 0, b'b']
        );
    }
}
