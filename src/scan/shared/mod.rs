//! 共有ブロック (clone / reflink) 集計の OS 非依存部分。
//!
//! 物理 extent の取得は OS 固有モジュールで行い、ここでは範囲の正規化・
//! 和集合・交差・差の計算と、公開用の状態だけを扱う。範囲はすべて
//! 半開区間 `[start, end)` とする。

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

/// extent の物理範囲を `own_alloc` の会計に使えるか。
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

    fn r(start: u64, end: u64) -> SharedRange {
        SharedRange::new(start, end).unwrap()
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
}
