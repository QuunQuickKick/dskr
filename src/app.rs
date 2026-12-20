use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::delete;
use crate::delete::capability::{CapabilityScope, DeleteCapabilities, IdentityTrust};
use crate::format::SizeFormat;
use crate::l10n::{app_message, AppMsg};
use crate::locale::Locale;
use crate::metric::{node_size, Metric};
use crate::output::{self, OutputFormat, OutputOptions};
use crate::path::RootKind;
use crate::recursive_delete::{self, RecursiveDeleteInfo, RecursiveDeleteOptions};
use crate::report;
use crate::scan::engine::{Control, ControlState, Progress, ScanErrorKind, ScanOutcome};
use crate::scan::node::{FileId, NodeKind, Tree};
use crate::scan::platform::{self, VolumeInfo};
use crate::sort::{self, SortDir, SortField};

/// TUI の `e` で選べる保存形式。
pub const EXPORT_FORMATS: [OutputFormat; 7] = [
    OutputFormat::Json,
    OutputFormat::Markdown,
    OutputFormat::Html,
    OutputFormat::Csv,
    OutputFormat::Report,
    OutputFormat::Tree,
    OutputFormat::Flat,
];

/// 保存フォーム内のフォーカス位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFocus {
    Format,
    Top,
    Depth,
    Save,
}

/// 実際に書き出す内容。
pub struct ExportRequest {
    pub format: OutputFormat,
    pub top: usize,
    pub depth: usize,
    pub path: PathBuf,
}

/// 再帰削除ワーカーの結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecursiveDeleteOutcome {
    /// `remove_dir_all` が成功した。
    Done,
    /// 失敗した。最終状態は確認できた。
    Failed(String),
    /// 失敗し、最終状態も確認できない。
    Unknown(String),
}

/// 削除確認ダイアログの対象。
pub struct DeleteTarget {
    pub node: u32,
    pub path: PathBuf,
    pub kind: NodeKind,
    /// 走査時に記録したファイル ID。削除直前に再照合する。
    pub expected: FileId,
    /// 走査時にリンク / リパースポイントだったか。
    pub expected_link_like: bool,
    /// 走査時に記録した親ディレクトリの FileId。`None` は親の照合を行わない。
    pub parent_expected: Option<FileId>,
    pub bytes: u64,
    pub files: u64,
    pub dirs: u64,
    pub truncated: bool,
    /// 削除確認で「隠しファイル / フォルダ」と注記するか。
    pub hidden: bool,
    /// この対象を削除できない理由。
    pub blocked_reason: Option<crate::delete::DeleteBlockReason>,
    /// ネットワーク上でサーバー権限に委ねる削除か。
    pub server_enforced: bool,
    /// 再帰削除の場合のリスク情報。通常削除では `None`。
    pub recursive: Option<RecursiveDeleteInfo>,
    /// フォルダ削除時に「yes」/「delete」と入力させるためのバッファ。
    pub input: String,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Filter,
    Help,
    Errors,
    ConfirmQuit,
    ExportForm,
    ConfirmDelete,
}

pub struct App {
    pub root: PathBuf,
    pub root_display: String,
    pub root_kind: RootKind,
    pub profile_label: String,
    /// 走査ルートが属するローカルボリュームの情報。取得できない場合は None。
    pub volume: Option<VolumeInfo>,
    pub metric: Metric,
    /// allocated (ディスク使用量) を実際に取得済みか。
    /// Windows のネットワークプロファイルでは取得しないことがある。
    pub alloc_collected: bool,
    pub allow_delete: bool,
    /// ネットワーク削除の明示 opt-in (`--allow-network-delete`)。
    pub allow_network_delete: bool,
    /// 再帰削除を許可するか (`--allow-recursive-delete`)。
    pub allow_recursive_delete: bool,
    /// 再帰削除の走査条件。
    pub recursive_options: RecursiveDeleteOptions,
    /// 人間向け表示 (エラーメッセージ、export) の言語。判定ロジックには使わない。
    pub locale: Locale,
    /// ルートリンクやルートの `..` など、セッション全体で削除を
    /// 使用できない理由。ネットワーク / 能力不足は対象単位で扱う。
    pub delete_blocked_reason: Option<crate::delete::DeleteBlockReason>,
    pub delete_target: Option<DeleteTarget>,
    pub outcome: Option<ScanOutcome>,
    pub stack: Vec<u32>,
    pub listing: Vec<u32>,
    pub sel: usize,
    pub sort_field: SortField,
    pub sort_dir: SortDir,
    pub size_format: SizeFormat,
    pub help_scroll: u16,
    pub help_max_scroll: u16,
    /// 削除確認ダイアログのスクロール位置と上限。描画ごとに上限が更新される。
    pub delete_scroll: u16,
    pub delete_scroll_max: u16,
    pub filter: String,
    /// 絞り込み入力のカーソル位置 (バイト境界)。
    pub filter_cursor: usize,
    /// 絞り込み入力中の一致件数。ツリーがないときは None。
    pub filter_match_count: Option<usize>,
    /// 絞り込み入力中の候補キャッシュ。
    filter_cache: Option<FilterCache>,
    pub mode: Mode,
    pub err_sel: usize,
    pub message: Option<String>,
    pub export_sel: usize,
    pub export_focus: ExportFocus,
    pub export_top: String,
    pub export_depth: String,
    pub export_error: Option<String>,
    pub export_dir: PathBuf,
    pub export_ts: String,
    pub scanning: bool,
    /// 再帰削除ワーカーが実行中。進捗と中止は提供しない。
    pub deleting: bool,
    /// 再帰削除後の自動再スキャン中。キャンセル不可。
    pub post_delete_rescan: bool,
    /// 再帰削除ワーカーの対象。完了メッセージに使う。
    pub deleting_path: Option<PathBuf>,
    /// 再帰削除の結果。再スキャン完了後に表示する。
    pub pending_delete_message: Option<String>,
    /// メインループが取り出して削除ワーカーを起動する要求。
    pub recursive_delete_request: Option<PathBuf>,
    /// 共有ブロックの owner 削除後に再スキャンを要求する。
    pub rescan_request: bool,
    pub cancel_requested: bool,
    pub paused: bool,
    pub quit: bool,
    pub force_quit: bool,
    pub progress: Arc<Progress>,
    pub control: Arc<Control>,
    pub threads: usize,
    pub engine_options: String,
}

/// 削除対象のサブツリーに含まれるノード番号を集める。
fn subtree_indices(tree: &Tree, root: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(idx) = stack.pop() {
        out.push(idx);
        stack.extend(tree.children(idx).iter().copied());
    }
    out
}

/// 対象の子孫に、切り捨て・走査エラー・走査対象外があるか。
fn subtree_has_scan_issue(tree: &Tree, idx: u32) -> bool {
    let mut stack = vec![idx];
    while let Some(i) = stack.pop() {
        let node = tree.node(i);
        if node.truncated || node.err_count > 0 || node.kind == NodeKind::Blocked {
            return true;
        }
        stack.extend(tree.children(i).iter().copied());
    }
    false
}

/// 選択ノードが、走査時にリンクを辿って到達した子孫か。
fn has_link_ancestor(tree: &Tree, idx: u32) -> bool {
    let mut cur = idx;
    loop {
        let node = tree.node(cur);
        if node.parent == u32::MAX {
            break;
        }
        let parent = node.parent;
        if tree.id_link_like(parent) {
            return true;
        }
        cur = parent;
    }
    false
}

/// 走査ルートから対象までの途中に、現在リンク / 再解析ポイントがあるか。
///
/// 走査時点のリンク祖先は `has_link_ancestor` で判定する。こちらは確認
/// ダイアログを開いてから削除するまでの置き換えを検出するための検査。
fn has_current_link_ancestor(root: &Path, path: &Path) -> Result<bool, crate::l10n::AppMsg> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| AppMsg::DeleteOutsideRoot)?;
    let components: Vec<_> = relative.components().collect();
    let mut current = root.to_path_buf();
    for component in components.iter().take(components.len().saturating_sub(1)) {
        current.push(component.as_os_str());
        let md =
            std::fs::symlink_metadata(&current).map_err(|e| AppMsg::DeleteAncestorCheckFailed {
                source: crate::oserror::OsError::from_io(&e).message().to_string(),
            })?;
        if md.file_type().is_symlink() || crate::scan::platform::is_reparse_point(&md) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 現在のパス能力。存在しないパスは `None` にして `check_target` に任せる。
fn target_capabilities(
    path: &Path,
    link_like: bool,
    allow_network: bool,
) -> Option<DeleteCapabilities> {
    // Unix の classify_fs は存在しないパスを Unknown にする。存在しない
    // 場合は check_target に NotFound を報告させる。
    #[cfg(unix)]
    if std::fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
        return None;
    }
    Some(DeleteCapabilities::for_target_with_policy(
        path,
        link_like,
        allow_network,
    ))
}

/// 能力不足の場合の対象単位の理由。
fn capability_block_reason(
    capabilities: &DeleteCapabilities,
    kind: NodeKind,
) -> Option<crate::delete::DeleteBlockReason> {
    if capabilities.allows(delete::operation_for_kind(kind)) {
        return None;
    }
    Some(match capabilities.scope {
        CapabilityScope::NetworkShare => crate::delete::DeleteBlockReason::NetworkRoot,
        _ => crate::delete::DeleteBlockReason::CapabilityUnavailable,
    })
}

/// 削除結果のメッセージ。l10n (`crate::l10n`) の表示変換へ委譲する。
fn delete_error_message(locale: Locale, path: &Path, err: &delete::DeleteError) -> String {
    crate::l10n::delete_error_message(locale, path, err)
}

/// 再帰削除後の再スキャンが失敗したか。
///
/// ルートの列挙失敗とワーカーの異常終了だけを失敗として扱う。子孫の
/// メタデータ取得失敗などは部分的な結果として扱い、ツリー全体を捨てない。
fn rescan_failure_detail(locale: Locale, outcome: &ScanOutcome) -> Option<String> {
    let root = outcome.root.to_string_lossy().into_owned();
    #[cfg(windows)]
    let extended = crate::path::to_extended(&outcome.root)
        .to_string_lossy()
        .into_owned();
    #[cfg(not(windows))]
    let extended = root.clone();
    outcome.errors.iter().find_map(|error| {
        let at_root = error.path == root || error.path == extended;
        let fatal = matches!(
            &error.kind,
            ScanErrorKind::WorkerPanicked | ScanErrorKind::WorkerSpawnFailed
        ) || (at_root
            && matches!(
                &error.kind,
                ScanErrorKind::ReadDirFailed { .. } | ScanErrorKind::ReaddirIterFailed { .. }
            ));
        fatal.then(|| crate::l10n::scan_error_message(locale, &error.kind))
    })
}

/// 端末によっては Backspace が `Ctrl+H` (0x08) として届く。
///
/// crossterm は 0x7F を `KeyCode::Backspace`、0x08 を `Ctrl+H` として
/// 解析する。QTerminal などは 0x08 を送る設定があるため、両方を
/// Backspace として扱う。
fn is_backspace(key: &KeyEvent) -> bool {
    matches!(key.code, KeyCode::Backspace)
        || (key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('h') | KeyCode::Char('H')))
}

/// Ctrl/Alt/Super/Hyper/Meta が付いていないキーか。
///
/// 文字入力や単独キーのショートカットは Shift だけを許可する。
/// 端末が Backspace を `Ctrl+H` として送る場合があるため、Backspace の
/// 判定 (`is_backspace`) を先に行ってからこれを使う。
fn is_plain_key(key: &KeyEvent) -> bool {
    !key.modifiers.intersects(
        KeyModifiers::CONTROL
            | KeyModifiers::ALT
            | KeyModifiers::SUPER
            | KeyModifiers::HYPER
            | KeyModifiers::META,
    )
}

/// `idx` より前の文字境界。`idx` が 0 なら 0。
fn prev_char_boundary(s: &str, idx: usize) -> usize {
    let mut idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    s[..idx]
        .char_indices()
        .next_back()
        .map(|(i, _)| i)
        .unwrap_or(0)
}

/// `idx` より後の文字境界。`idx` が末尾なら末尾。
fn next_char_boundary(s: &str, idx: usize) -> usize {
    let mut idx = idx.min(s.len());
    while idx < s.len() && !s.is_char_boundary(idx) {
        idx += 1;
    }
    s[idx..]
        .chars()
        .next()
        .map(|c| idx + c.len_utf8())
        .unwrap_or(s.len())
}

/// カーソル直前の単語を削除する (Ctrl+W)。
fn delete_word_before(s: &mut String, cursor: &mut usize) {
    let end = (*cursor).min(s.len());
    *cursor = end;
    let mut start = end;
    while start > 0 {
        let prev = prev_char_boundary(s, start);
        if !s[prev..start]
            .chars()
            .next()
            .is_some_and(char::is_whitespace)
        {
            break;
        }
        start = prev;
    }
    while start > 0 {
        let prev = prev_char_boundary(s, start);
        if s[prev..start]
            .chars()
            .next()
            .is_some_and(char::is_whitespace)
        {
            break;
        }
        start = prev;
    }
    s.replace_range(start..end, "");
    *cursor = start;
}

/// 絞り込み入力中の候補。
///
/// 直前の入力で一致した子ノードだけを保持し、文字を追加したときは
/// その候補だけを再評価する。名前の小文字化を毎回やり直さないための
/// キャッシュで、現在の階層やフィルタが変わったら作り直す。
struct FilterCache {
    node: u32,
    /// 候補を作ったときの小文字化済みフィルタ。
    text: String,
    matches: Vec<u32>,
}

/// ASCII の大文字小文字を無視した部分一致。
///
/// `needle` は小文字化済みの ASCII 文字列を想定する。
fn contains_ignore_ascii_case(haystack: &str, needle: &str) -> bool {
    debug_assert!(needle.is_ascii());
    if needle.is_empty() {
        return true;
    }
    let needle = needle.as_bytes();
    haystack
        .as_bytes()
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}

/// 子ノードの名前が絞り込みに一致するか。
///
/// ASCII の名前とフィルタでは割り当てなしで比較し、Unicode の
/// 大文字小文字変換が必要な場合だけ `to_lowercase` にフォールバックする。
fn name_matches(name: &OsStr, filter_lower: &str) -> bool {
    if filter_lower.is_empty() {
        return true;
    }
    let name = name.to_string_lossy();
    if filter_lower.is_ascii() && name.is_ascii() {
        contains_ignore_ascii_case(&name, filter_lower)
    } else {
        name.to_lowercase().contains(filter_lower)
    }
}

impl App {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        root: PathBuf,
        root_kind: RootKind,
        profile_label: String,
        metric: Metric,
        alloc_collected: bool,
        allow_delete: bool,
        progress: Arc<Progress>,
        control: Arc<Control>,
        threads: usize,
        engine_options: String,
        locale: Locale,
    ) -> Self {
        let root_display = root.to_string_lossy().into_owned();
        let volume = platform::volume_info(&root);
        App {
            root,
            root_display,
            root_kind,
            profile_label,
            volume,
            metric,
            alloc_collected,
            allow_delete,
            allow_network_delete: false,
            allow_recursive_delete: false,
            recursive_options: RecursiveDeleteOptions::default(),
            locale,
            delete_blocked_reason: None,
            delete_target: None,
            outcome: None,
            stack: vec![0],
            listing: Vec::new(),
            sel: 0,
            sort_field: SortField::Size,
            sort_dir: SortDir::Desc,
            size_format: SizeFormat::default(),
            help_scroll: 0,
            help_max_scroll: 0,
            delete_scroll: 0,
            delete_scroll_max: 0,
            filter: String::new(),
            filter_cursor: 0,
            filter_match_count: None,
            filter_cache: None,
            mode: Mode::Normal,
            err_sel: 0,
            message: None,
            export_sel: 0,
            export_focus: ExportFocus::Format,
            export_top: "0".to_string(),
            export_depth: "0".to_string(),
            export_error: None,
            export_dir: PathBuf::from("."),
            export_ts: String::new(),
            scanning: true,
            deleting: false,
            post_delete_rescan: false,
            deleting_path: None,
            pending_delete_message: None,
            recursive_delete_request: None,
            rescan_request: false,
            cancel_requested: false,
            paused: false,
            quit: false,
            force_quit: false,
            progress,
            control,
            threads,
            engine_options,
        }
    }

    /// 再帰削除の設定を反映する (CLI から呼ぶ)。
    pub fn set_recursive_delete(
        &mut self,
        allow_recursive_delete: bool,
        recursive_options: RecursiveDeleteOptions,
    ) {
        self.allow_recursive_delete = allow_recursive_delete;
        self.recursive_options = recursive_options;
    }

    pub fn finish(&mut self, outcome: ScanOutcome) {
        if self.post_delete_rescan {
            // 再スキャン後も空き容量などのボリューム情報を最新にする。
            self.volume = platform::volume_info(&self.root);
            self.post_delete_rescan = false;
            if let Some(detail) = rescan_failure_detail(self.locale, &outcome) {
                self.scanning = false;
                self.outcome = None;
                self.listing.clear();
                self.filter_cache = None;
                self.filter_match_count = None;
                self.stack = vec![0];
                self.sel = 0;
                let next =
                    app_message(self.locale, &AppMsg::RecursiveDeleteRescanFailed { detail });
                self.message = Some(self.combine_pending_message(next));
                return;
            }
            let cancelled = outcome.cancelled;
            self.outcome = Some(outcome);
            self.scanning = false;
            let root = self.outcome.as_ref().map(|o| o.tree.root).unwrap_or(0);
            self.stack = vec![root];
            self.sel = 0;
            self.rebuild();
            let fallback_note = self.fallback_from_unavailable_shared_once(cancelled);
            if cancelled {
                self.pending_delete_message = None;
                self.message = Some(app_message(self.locale, &AppMsg::ScanCancelledPartial));
            } else {
                self.message = self.pending_delete_message.take();
                if let Some(note) = fallback_note {
                    self.message = Some(match self.message.take() {
                        Some(previous) => format!("{previous} {note}"),
                        None => note,
                    });
                }
            }
            return;
        }
        let cancelled = outcome.cancelled;
        self.outcome = Some(outcome);
        self.scanning = false;
        let root = self.outcome.as_ref().map(|o| o.tree.root).unwrap_or(0);
        self.stack = vec![root];
        self.sel = 0;
        self.rebuild();
        let fallback_note = self.fallback_from_unavailable_shared_once(cancelled);
        if cancelled {
            self.message = Some(app_message(self.locale, &AppMsg::ScanCancelledPartial));
        } else if let Some(note) = fallback_note {
            self.message = Some(note);
        }
    }

    /// `shared-once` を公開できない走査結果では logical へ戻し、注記を返す。
    /// 中止時は注記を出さない。
    fn fallback_from_unavailable_shared_once(&mut self, cancelled: bool) -> Option<String> {
        if self.metric != Metric::SharedOnce || self.shared_once_available() {
            return None;
        }
        self.metric = Metric::Logical;
        self.rebuild();
        if cancelled {
            None
        } else {
            Some(app_message(self.locale, &AppMsg::SharedBlocksUnavailable))
        }
    }

    /// 走査が内部エラーで失敗した場合。
    pub fn fail(&mut self, message: String) {
        let was_rescan = self.post_delete_rescan;
        self.post_delete_rescan = false;
        self.scanning = false;
        self.outcome = None;
        self.listing.clear();
        self.filter_cache = None;
        self.filter_match_count = None;
        self.stack = vec![0];
        self.sel = 0;
        if was_rescan {
            let next = app_message(
                self.locale,
                &AppMsg::RecursiveDeleteRescanFailed { detail: message },
            );
            let combined = self.combine_pending_message(next);
            self.message = Some(combined);
        } else {
            self.message = Some(message);
        }
    }

    /// 再帰削除ワーカーを取り出して起動するための要求。
    pub fn take_recursive_delete_request(&mut self) -> Option<PathBuf> {
        self.recursive_delete_request.take()
    }

    /// 共有ブロック削除後の再スキャン要求を取り出す。
    pub fn take_rescan_request(&mut self) -> bool {
        std::mem::take(&mut self.rescan_request)
    }

    /// 再帰削除ワーカーの完了を反映する。再スキャン完了まで結果は保留する。
    pub fn finish_recursive_delete(&mut self, result: RecursiveDeleteOutcome) {
        self.deleting = false;
        let path = self.deleting_path.take().unwrap_or_default();
        let path = path.display().to_string();
        let message = match result {
            RecursiveDeleteOutcome::Done => {
                app_message(self.locale, &AppMsg::RecursiveDeleteDone { path })
            }
            RecursiveDeleteOutcome::Failed(detail) => {
                app_message(self.locale, &AppMsg::RecursiveDeleteFailed { path, detail })
            }
            RecursiveDeleteOutcome::Unknown(detail) => app_message(
                self.locale,
                &AppMsg::RecursiveDeleteUnknown { path, detail },
            ),
        };
        self.pending_delete_message = Some(message.clone());
        self.message = Some(message);
    }

    /// 再帰削除ワーカーを起動できなかった。
    pub fn fail_recursive_delete_start(&mut self, detail: String) {
        self.deleting = false;
        self.deleting_path = None;
        self.post_delete_rescan = false;
        self.pending_delete_message = None;
        self.message = Some(app_message(
            self.locale,
            &AppMsg::RecursiveDeleteStartFailed { detail },
        ));
    }

    /// 再帰削除後の自動再スキャンを開始する。キャンセルは受け付けない。
    pub fn begin_rescan(&mut self, progress: Arc<Progress>, control: Arc<Control>) {
        self.progress = progress;
        self.control = control;
        self.paused = false;
        self.cancel_requested = false;
        self.scanning = true;
        self.post_delete_rescan = true;
        // 削除後の古いツリーは最新状態ではない。再スキャン中は表示せず、
        // 失敗した場合もそのままクリアした状態を維持する。
        self.outcome = None;
        self.listing.clear();
        self.filter_cache = None;
        self.filter_match_count = None;
        self.stack = vec![0];
        self.sel = 0;
        self.message = Some(app_message(self.locale, &AppMsg::RecursiveDeleteRescanning));
    }

    fn combine_pending_message(&mut self, next: String) -> String {
        match self.pending_delete_message.take() {
            Some(previous) => format!("{previous} {next}"),
            None => next,
        }
    }

    pub fn tree(&self) -> Option<&Tree> {
        self.outcome.as_ref().map(|o| &o.tree)
    }

    pub fn cur(&self) -> u32 {
        *self.stack.last().unwrap_or(&0)
    }

    pub fn metric_label(&self) -> &'static str {
        self.metric.code()
    }

    /// 画面表示用の指標名。
    pub fn metric_display_label(&self) -> &'static str {
        crate::l10n::metric_label(self.locale, self.metric)
    }

    fn shared_once_available(&self) -> bool {
        self.outcome
            .as_ref()
            .is_some_and(|out| out.tree.shared_once.is_some())
    }

    fn metric_toggle_available(&self) -> bool {
        self.alloc_collected || self.shared_once_available()
    }

    /// `a` キーで切り替える次の指標。切り替え先がなければ None。
    fn next_metric(&self) -> Option<Metric> {
        let mut available = Vec::with_capacity(3);
        if self.alloc_collected {
            available.push(Metric::Allocated);
        }
        available.push(Metric::Logical);
        if self.shared_once_available() {
            available.push(Metric::SharedOnce);
        }
        let current = available.iter().position(|&metric| metric == self.metric);
        Some(match current {
            Some(index) => available[(index + 1) % available.len()],
            // 現在の指標が使えない結果 (走査失敗など) では先頭へ戻す。
            None => available[0],
        })
    }

    pub fn current_path(&self) -> String {
        let Some(t) = self.tree() else {
            return self.root_display.clone();
        };
        let mut out = String::new();
        for (k, &i) in self.stack.iter().enumerate() {
            if k == 0 {
                out.push_str(&t.name(i).to_string_lossy());
            } else {
                out.push(std::path::MAIN_SEPARATOR);
                out.push_str(&t.name(i).to_string_lossy());
            }
        }
        out
    }

    pub fn rebuild(&mut self) {
        self.filter_cache = None;
        let Some(t) = self.tree() else { return };
        let cur = self.cur();
        let mut kids: Vec<u32> = t.children(cur).to_vec();
        let f = self.filter.to_lowercase();
        if !f.is_empty() {
            kids.retain(|&i| name_matches(t.name(i), &f));
        }
        let field = self.sort_field;
        let dir = self.sort_dir;
        let metric = self.metric;
        kids.sort_by(|&a, &b| sort::compare_nodes(t, a, b, field, dir, metric));
        self.listing = kids;
        if self.sel >= self.listing.len() {
            self.sel = self.listing.len().saturating_sub(1);
        }
    }

    /// 絞り込み入力中の一致件数を更新する。一覧の再構築は行わない。
    ///
    /// 文字を追加した場合は直前の一致候補だけを再評価する。削除や
    /// カーソル移動でフィルタが前方一致でなくなった場合は全件を調べ直す。
    fn update_filter_match_count(&mut self) {
        let cache = self.filter_cache.take();
        let Some(t) = self.tree() else {
            self.filter_match_count = None;
            self.filter_cache = None;
            return;
        };
        let cur = self.cur();
        let f = self.filter.to_lowercase();
        let matches: Vec<u32> = match cache {
            Some(c) if c.node == cur && f.starts_with(&c.text) => c
                .matches
                .into_iter()
                .filter(|&i| name_matches(t.name(i), &f))
                .collect(),
            _ => t
                .children(cur)
                .iter()
                .copied()
                .filter(|&i| name_matches(t.name(i), &f))
                .collect(),
        };
        self.filter_match_count = Some(matches.len());
        self.filter_cache = Some(FilterCache {
            node: cur,
            text: f,
            matches,
        });
    }

    /// 適用中の絞り込みを解除して一覧を再構築する。
    fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_cursor = 0;
        self.filter_match_count = None;
        self.sel = 0;
        self.rebuild();
        self.message = Some(app_message(self.locale, &AppMsg::FilterCleared));
    }

    pub fn sort_label(&self) -> String {
        format!(
            "{}{}",
            crate::l10n::tui::sort_field_label(self.locale, self.sort_field),
            self.sort_dir.arrow()
        )
    }

    /// 実行時のオプションとルートに合わせたヘルプ行。
    pub(crate) fn help_lines(&self) -> Vec<&'static str> {
        crate::l10n::tui::help_lines(
            self.locale,
            crate::l10n::tui::HelpOptions {
                allow_delete: self.allow_delete,
                allow_recursive_delete: self.allow_recursive_delete,
                delete_blocked: self.delete_blocked_reason.is_some(),
                metric_toggle_enabled: self.metric_toggle_available(),
                shared_once_enabled: self.shared_once_available(),
            },
        )
    }

    fn enter(&mut self) {
        if self.scanning {
            return;
        }
        let idx = match self.listing.get(self.sel) {
            Some(&i) => i,
            None => return,
        };
        let is_dir = self.tree().map(|t| t.node(idx).kind) == Some(NodeKind::Dir);
        if is_dir {
            self.stack.push(idx);
            self.sel = 0;
            self.rebuild();
        } else {
            self.message = Some(app_message(self.locale, &AppMsg::NotFolder));
        }
    }

    fn go_up(&mut self) {
        if self.scanning {
            return;
        }
        if self.stack.len() > 1 {
            self.stack.pop();
            self.sel = 0;
            self.rebuild();
        } else {
            self.message = Some(app_message(self.locale, &AppMsg::CannotGoUp));
        }
    }

    pub fn tree_mut(&mut self) -> Option<&mut Tree> {
        self.outcome.as_mut().map(|o| &mut o.tree)
    }

    /// ノードの実パスをルートから順に組み立てる。
    fn path_of(&self, idx: u32) -> PathBuf {
        let Some(t) = self.tree() else {
            return self.root.clone();
        };
        let mut names = Vec::new();
        let mut cur = idx;
        while cur != t.root {
            let n = t.node(cur);
            if n.parent == u32::MAX {
                break;
            }
            names.push(t.name(cur));
            cur = n.parent;
        }
        let mut path = self.root.clone();
        for name in names.into_iter().rev() {
            path.push(name);
        }
        path
    }

    /// 選択項目の削除確認を開く。
    fn begin_delete(&mut self) {
        if !self.allow_delete {
            self.message = Some(app_message(self.locale, &AppMsg::DeleteRequiresOption));
            return;
        }
        if self.scanning {
            self.message = Some(app_message(self.locale, &AppMsg::DeleteWhileScanning));
            return;
        }
        let Some(&idx) = self.listing.get(self.sel) else {
            self.message = Some(app_message(self.locale, &AppMsg::DeleteNoItem));
            return;
        };
        let Some(t) = self.tree() else {
            self.message = Some(app_message(self.locale, &AppMsg::DeleteNoResult));
            return;
        };
        if idx == t.root {
            return;
        }
        let n = t.node(idx);
        let (recorded_kind, bytes, files, dirs, truncated) = (
            n.kind,
            node_size(t, idx, self.metric),
            u64::from(n.file_count),
            u64::from(n.dir_count),
            n.truncated,
        );
        let path = self.path_of(idx);
        let expected = t.id(idx);
        let expected_link_like = t.id_link_like(idx);
        let parent_expected = if n.parent == u32::MAX {
            None
        } else {
            Some(t.id(n.parent))
        };
        #[cfg(not(windows))]
        let has_children = !t.children(idx).is_empty();

        let through_link = has_link_ancestor(t, idx)
            || match has_current_link_ancestor(&self.root, &path) {
                Ok(found) => found,
                Err(e) => {
                    self.message = Some(app_message(
                        self.locale,
                        &AppMsg::DeleteRefused {
                            detail: app_message(self.locale, &e),
                        },
                    ));
                    return;
                }
            };
        if through_link {
            self.message = Some(app_message(self.locale, &AppMsg::DeleteRefusedViaLink));
            return;
        }

        // Unix で --follow-links によりリンク先の子を持つノードは、リンク自身
        // だけを消す既存動作の対象外。再帰フラグの有無より先に拒否する。
        #[cfg(not(windows))]
        if n.kind == NodeKind::Dir && !t.children(idx).is_empty() && t.id_link_like(idx) {
            self.message = Some(app_message(self.locale, &AppMsg::FollowedLinkNotDeletable));
            return;
        }

        // --follow-links で辿ったリンクノードは通常削除の対象であり、
        // 再帰削除の起点にはしない。
        let needs_recursive = n.kind == NodeKind::Dir
            && !t.id_link_like(idx)
            && (!t.children(idx).is_empty()
                || subtree_has_scan_issue(t, idx)
                || self.recursive_options.filtered_scan);
        if needs_recursive {
            if !self.allow_recursive_delete {
                self.message = Some(app_message(
                    self.locale,
                    &AppMsg::RecursiveDeleteRequiresOption,
                ));
                return;
            }
            if let Some(reason) = self.delete_blocked_reason {
                match reason {
                    crate::delete::DeleteBlockReason::RootContainsParentDir
                    | crate::delete::DeleteBlockReason::RootIsLink => {
                        self.message = Some(app_message(
                            self.locale,
                            &AppMsg::DeleteRefused {
                                detail: crate::l10n::delete_block_reason_message(
                                    self.locale,
                                    &reason,
                                )
                                .to_string(),
                            },
                        ));
                        return;
                    }
                    _ => {}
                }
            }
            let outcome = match self.outcome.as_ref() {
                Some(outcome) => outcome,
                None => {
                    self.message = Some(app_message(self.locale, &AppMsg::DeleteNoResult));
                    return;
                }
            };
            let network_profile = self.profile_label == "network" || self.root_kind.is_network();
            let assessment = recursive_delete::assess(
                &path,
                idx,
                t,
                outcome,
                self.recursive_options,
                network_profile,
                through_link,
            );
            if let Some(block) = assessment.block {
                self.message = Some(app_message(
                    self.locale,
                    &AppMsg::DeleteRefused {
                        detail: crate::l10n::recursive_delete_block_message(self.locale, &block),
                    },
                ));
                return;
            }
            let hidden = crate::delete::is_hidden_target(&path);
            self.delete_target = Some(DeleteTarget {
                node: idx,
                path,
                kind: recorded_kind,
                expected,
                expected_link_like,
                parent_expected,
                bytes,
                files,
                dirs,
                truncated,
                hidden,
                blocked_reason: None,
                server_enforced: false,
                recursive: Some(RecursiveDeleteInfo {
                    risks: assessment.risks,
                }),
                input: String::new(),
                error: None,
            });
            self.delete_scroll = 0;
            self.delete_scroll_max = 0;
            self.mode = Mode::ConfirmDelete;
            return;
        }

        if let Some(reason) = self.delete_blocked_reason {
            // ルートリンク / `..` など、セッション全体の理由。削除確認を開いて
            // 理由を示し、確定操作は受け付けない。
            self.delete_target = Some(DeleteTarget {
                node: idx,
                path,
                kind: recorded_kind,
                expected,
                expected_link_like,
                parent_expected,
                bytes,
                files,
                dirs,
                truncated,
                // ネットワーク等では削除確認を開くだけで追加の stat を行わない。
                hidden: false,
                blocked_reason: Some(reason),
                server_enforced: false,
                recursive: None,
                input: String::new(),
                error: None,
            });
            self.delete_scroll = 0;
            self.delete_scroll_max = 0;
            self.mode = Mode::ConfirmDelete;
            return;
        }
        // ルートリンク / `..` 以外の拒否理由は、対象の現在の能力で決める。
        // `--profile network` などの性能設定は使わない。
        let capabilities =
            target_capabilities(&path, expected_link_like, self.allow_network_delete);
        if let Some(caps) = capabilities {
            if let Some(reason) = capability_block_reason(&caps, recorded_kind) {
                self.delete_target = Some(DeleteTarget {
                    node: idx,
                    path,
                    kind: recorded_kind,
                    expected,
                    expected_link_like,
                    parent_expected,
                    bytes,
                    files,
                    dirs,
                    truncated,
                    hidden: false,
                    blocked_reason: Some(reason),
                    server_enforced: false,
                    recursive: None,
                    input: String::new(),
                    error: None,
                });
                self.delete_scroll = 0;
                self.delete_scroll_max = 0;
                self.mode = Mode::ConfirmDelete;
                return;
            }
        }
        let server_enforced =
            capabilities.is_some_and(|caps| caps.identity_trust == IdentityTrust::ServerEnforced);
        let kind = match delete::check_target_with_options(
            &path,
            recorded_kind,
            expected,
            expected_link_like,
            through_link,
            parent_expected,
            self.allow_network_delete,
        ) {
            Ok(kind) => kind,
            Err(e) => {
                self.message = Some(delete_error_message(self.locale, &path, &e));
                return;
            }
        };
        // Windows 11 のリンクはハンドルベースでリンク自身だけを削除できる。
        // --follow-links で子を持つリンクノードも、リンク先ではなくリンクを
        // 消す。ツリーからはリンクノードだけを外し、子ノードは削除しない。
        // それ以外の環境では、従来どおり集計ずれを避けるため拒否する。
        #[cfg(not(windows))]
        if kind == NodeKind::Other && has_children {
            self.message = Some(app_message(self.locale, &AppMsg::FollowedLinkNotDeletable));
            return;
        }
        let hidden = crate::delete::is_hidden_target(&path);
        self.delete_target = Some(DeleteTarget {
            node: idx,
            path,
            kind,
            expected,
            expected_link_like,
            parent_expected,
            bytes,
            files,
            dirs,
            truncated,
            hidden,
            blocked_reason: None,
            server_enforced,
            recursive: None,
            input: String::new(),
            error: None,
        });
        self.delete_scroll = 0;
        self.delete_scroll_max = 0;
        self.mode = Mode::ConfirmDelete;
    }

    fn on_key_confirm_delete(&mut self, key: KeyEvent) {
        use KeyCode::*;
        let is_dir = self
            .delete_target
            .as_ref()
            .is_some_and(|t| t.kind == NodeKind::Dir);
        if is_backspace(&key) {
            if is_dir {
                if let Some(t) = self.delete_target.as_mut() {
                    t.input.pop();
                    t.error = None;
                }
            }
            return;
        }
        if !is_plain_key(&key) {
            return;
        }
        // スクロールキー。ブロック中でも安全注意を読めるようにする。
        match key.code {
            Up => {
                self.delete_scroll = self.delete_scroll.saturating_sub(1);
                return;
            }
            Down => {
                self.delete_scroll = (self.delete_scroll + 1).min(self.delete_scroll_max);
                return;
            }
            PageUp => {
                self.delete_scroll = self.delete_scroll.saturating_sub(10);
                return;
            }
            PageDown => {
                self.delete_scroll = (self.delete_scroll + 10).min(self.delete_scroll_max);
                return;
            }
            Home => {
                self.delete_scroll = 0;
                return;
            }
            End => {
                self.delete_scroll = self.delete_scroll_max;
                return;
            }
            _ => {}
        }
        if let Some(reason) = self.delete_target.as_ref().and_then(|t| t.blocked_reason) {
            match key.code {
                Esc => {
                    self.delete_target = None;
                    self.mode = Mode::Normal;
                    self.message = Some(app_message(self.locale, &AppMsg::DeleteCancelled));
                }
                _ => {
                    if let Some(t) = self.delete_target.as_mut() {
                        t.error = Some(
                            crate::l10n::delete_block_reason_message(self.locale, &reason)
                                .to_string(),
                        );
                    }
                }
            }
            return;
        }
        let is_recursive = self
            .delete_target
            .as_ref()
            .is_some_and(|t| t.recursive.is_some());
        match key.code {
            Esc => {
                self.delete_target = None;
                self.mode = Mode::Normal;
                self.message = Some(app_message(self.locale, &AppMsg::DeleteCancelled));
            }
            Char('y') | Char('Y') if !is_dir => self.perform_delete(),
            Enter if is_dir => {
                let confirmed = self.delete_target.as_ref().is_some_and(|t| {
                    if is_recursive {
                        t.input == "delete"
                    } else {
                        t.input == "yes"
                    }
                });
                if confirmed {
                    self.perform_delete();
                } else if let Some(t) = self.delete_target.as_mut() {
                    t.error = Some(app_message(
                        self.locale,
                        if is_recursive {
                            &AppMsg::ConfirmDeleteRequired
                        } else {
                            &AppMsg::ConfirmYesRequired
                        },
                    ));
                }
            }
            Char(c) if is_dir && !c.is_control() => {
                if let Some(t) = self.delete_target.as_mut() {
                    if t.input.chars().count() < 16 {
                        t.input.push(c);
                    }
                    t.error = None;
                }
            }
            _ => {}
        }
    }

    fn perform_delete(&mut self) {
        if let Some(reason) = self.delete_target.as_ref().and_then(|t| t.blocked_reason) {
            if let Some(t) = self.delete_target.as_mut() {
                t.error = Some(
                    crate::l10n::delete_block_reason_message(self.locale, &reason).to_string(),
                );
            }
            return;
        }
        let Some(target) = self.delete_target.take() else {
            self.mode = Mode::Normal;
            return;
        };
        // 確認ダイアログを開いてから削除するまでの間に、祖先がリンクへ
        // 置き換わっていないか再確認する。走査時のリンク祖先も拒否する。
        let tree_through = self
            .tree()
            .is_some_and(|tree| has_link_ancestor(tree, target.node));
        let current_through = match has_current_link_ancestor(&self.root, &target.path) {
            Ok(found) => found,
            Err(e) => {
                self.mode = Mode::Normal;
                self.message = Some(app_message(
                    self.locale,
                    &AppMsg::DeleteRefused {
                        detail: app_message(self.locale, &e),
                    },
                ));
                return;
            }
        };
        let through_link = tree_through || current_through;
        if through_link {
            self.mode = Mode::Normal;
            self.message = Some(app_message(self.locale, &AppMsg::DeleteRefusedViaLink));
            return;
        }
        if target.recursive.is_some() {
            // 確認画面を開いてから実行するまでの間に、対象が置き換わって
            // いないかを現在のパスで再判定する。子孫の FileId は照合しない。
            let assessment = {
                let Some(outcome) = self.outcome.as_ref() else {
                    self.mode = Mode::Normal;
                    self.message = Some(app_message(self.locale, &AppMsg::DeleteNoResult));
                    return;
                };
                let network_profile =
                    self.profile_label == "network" || self.root_kind.is_network();
                recursive_delete::assess(
                    &target.path,
                    target.node,
                    &outcome.tree,
                    outcome,
                    self.recursive_options,
                    network_profile,
                    through_link,
                )
            };
            if let Some(block) = assessment.block {
                self.mode = Mode::Normal;
                self.message = Some(app_message(
                    self.locale,
                    &AppMsg::DeleteRefused {
                        detail: crate::l10n::recursive_delete_block_message(self.locale, &block),
                    },
                ));
                return;
            }
            self.mode = Mode::Normal;
            self.deleting = true;
            self.deleting_path = Some(target.path.clone());
            self.recursive_delete_request = Some(target.path.clone());
            self.message = Some(app_message(
                self.locale,
                &AppMsg::RecursiveDeleteStarted {
                    path: target.path.display().to_string(),
                },
            ));
            return;
        }
        match delete::remove_target_with_options(
            &target.path,
            target.kind,
            target.expected,
            target.expected_link_like,
            through_link,
            target.parent_expected,
            self.allow_network_delete,
        ) {
            Ok(()) => {
                let needs_shared_rescan = self.outcome.as_ref().is_some_and(|out| {
                    // shared_once は削除したノード分をメモリ上で差分更新しない。
                    // 共有ブロックを公開している走査では、非共有ファイルの削除でも
                    // 合計・祖先の値が変わるため再スキャンする。
                    out.tree.shared_once.is_some()
                        || out.tree.shared_nodes.binary_search(&target.node).is_ok()
                });
                if needs_shared_rescan {
                    // shared_once は削除したノード分をメモリ上で差分更新しない。
                    // 共有範囲の owner が変わる場合も同じ経路で再スキャンする。
                    self.rescan_request = true;
                    self.mode = Mode::Normal;
                    self.message = Some(app_message(
                        self.locale,
                        &AppMsg::DeleteDone {
                            path: target.path.display().to_string(),
                            bytes: self.size_format.format(target.bytes),
                        },
                    ));
                    return;
                }
                if let Some(out) = self.outcome.as_mut() {
                    // 再帰削除するのは記録上 Dir のときだけ。リンクや Blocked は
                    // 実体だけを消すため、子ノードを削除済みとして扱わない。
                    let removed: HashSet<u32> = if target.kind == NodeKind::Dir {
                        subtree_indices(&out.tree, target.node)
                            .into_iter()
                            .collect()
                    } else {
                        std::iter::once(target.node).collect()
                    };
                    if out.tree.detach(target.node) {
                        // 削除した側がハードリンクの実体を計上していた場合、
                        // 残存リンクへ割当サイズを移す。
                        let mut groups = std::mem::take(&mut out.hardlink_groups);
                        for nodes in groups.values_mut() {
                            let owner = nodes
                                .iter()
                                .copied()
                                .find(|&n| removed.contains(&n) && out.tree.node(n).own_alloc > 0);
                            let survivor = nodes.iter().copied().find(|&n| !removed.contains(&n));
                            if let (Some(owner), Some(survivor)) = (owner, survivor) {
                                let amount = out.tree.node(owner).own_alloc;
                                out.tree.add_alloc(survivor, amount);
                            }
                            nodes.retain(|n| !removed.contains(n));
                        }
                        groups.retain(|_, nodes| nodes.len() > 1);
                        out.hardlink_groups = groups;
                    }
                }
                self.rebuild();
                self.mode = Mode::Normal;
                self.message = Some(app_message(
                    self.locale,
                    &AppMsg::DeleteDone {
                        path: target.path.display().to_string(),
                        bytes: self.size_format.format(target.bytes),
                    },
                ));
            }
            Err(e) => {
                self.mode = Mode::Normal;
                self.message = Some(delete_error_message(self.locale, &target.path, &e));
            }
        }
    }

    /// 保存設定フォームを開く。
    fn begin_export(&mut self) {
        if self.outcome.is_none() {
            self.message = Some(app_message(self.locale, &AppMsg::SaveNoResult));
            return;
        }
        self.export_sel = 0;
        self.export_focus = ExportFocus::Format;
        self.export_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        self.export_ts = report::timestamp_slug();
        self.export_error = None;
        let format = self.current_export_format();
        self.reset_export_values(format);
        self.mode = Mode::ExportForm;
    }

    pub fn current_export_format(&self) -> OutputFormat {
        EXPORT_FORMATS[self.export_sel.min(EXPORT_FORMATS.len() - 1)]
    }

    fn reset_export_values(&mut self, format: OutputFormat) {
        self.export_top = format.default_top().to_string();
        self.export_depth = format.default_depth().to_string();
    }

    fn change_export_format(&mut self, delta: isize) {
        let len = EXPORT_FORMATS.len() as isize;
        let idx = (self.export_sel as isize + delta).rem_euclid(len) as usize;
        if idx != self.export_sel {
            self.export_sel = idx;
            let format = EXPORT_FORMATS[idx];
            self.reset_export_values(format);
            self.export_error = None;
        }
    }

    /// Tab / Shift+Tab の移動。無効な項目は飛ばす。
    fn focus_next_export(&mut self, forward: bool) {
        let format = self.current_export_format();
        let mut order = vec![ExportFocus::Format];
        if format.uses_top() {
            order.push(ExportFocus::Top);
        }
        if format.uses_depth() {
            order.push(ExportFocus::Depth);
        }
        order.push(ExportFocus::Save);
        let pos = order
            .iter()
            .position(|&f| f == self.export_focus)
            .unwrap_or(0);
        let next = if forward {
            (pos + 1) % order.len()
        } else {
            (pos + order.len() - 1) % order.len()
        };
        self.export_focus = order[next];
    }

    fn bump_export_number(&mut self, delta: i64) {
        let value = match self.export_focus {
            ExportFocus::Top => &mut self.export_top,
            ExportFocus::Depth => &mut self.export_depth,
            _ => return,
        };
        let cur = value.parse::<usize>().unwrap_or(0);
        let next = if delta < 0 {
            cur.saturating_sub(delta.unsigned_abs() as usize)
        } else {
            cur.saturating_add(delta as usize)
        };
        *value = next.min(999_999_999).to_string();
        self.export_error = None;
    }

    /// フォーカス中の項目の値を変更する。形式は前後、数値は +/-1。
    fn adjust_export_value(&mut self, delta: i64) {
        match self.export_focus {
            ExportFocus::Format => self.change_export_format(delta.signum() as isize),
            ExportFocus::Top | ExportFocus::Depth => self.bump_export_number(delta),
            ExportFocus::Save => {}
        }
    }

    fn on_key_export_form(&mut self, key: KeyEvent) {
        use KeyCode::*;
        if is_backspace(&key) {
            if matches!(self.export_focus, ExportFocus::Top | ExportFocus::Depth) {
                let value = if self.export_focus == ExportFocus::Top {
                    &mut self.export_top
                } else {
                    &mut self.export_depth
                };
                value.pop();
                self.export_error = None;
            }
            return;
        }
        if !is_plain_key(&key) {
            return;
        }
        match key.code {
            Tab => self.focus_next_export(true),
            BackTab => self.focus_next_export(false),
            Esc => self.cancel_export(),
            Enter => {
                if self.export_focus == ExportFocus::Save {
                    self.save_export_form();
                } else {
                    self.focus_next_export(true);
                }
            }
            // 一覧と同じく上下で項目を移動する。無効な項目は飛ばす。
            Up | Char('k') => self.focus_next_export(false),
            Down | Char('j') => self.focus_next_export(true),
            // 左右はフォーカス中の値を変更する。
            Left | Char('h') => self.adjust_export_value(-1),
            Right | Char('l') => self.adjust_export_value(1),
            Char(c) if c.is_ascii_digit() => {
                if matches!(self.export_focus, ExportFocus::Top | ExportFocus::Depth) {
                    let value = if self.export_focus == ExportFocus::Top {
                        &mut self.export_top
                    } else {
                        &mut self.export_depth
                    };
                    if value.len() < 9 {
                        value.push(c);
                    }
                    self.export_error = None;
                }
            }
            _ => {}
        }
    }

    pub fn export_preview_path(&self) -> PathBuf {
        let format = self.current_export_format();
        self.export_dir
            .join(format!("dskr-{}.{}", self.export_ts, format.extension()))
    }

    fn build_export_request(&self) -> Result<ExportRequest, String> {
        let format = self.current_export_format();
        let top = if format.uses_top() {
            parse_export_number(
                &self.export_top,
                crate::l10n::tui::export_field_name(self.locale, true),
                self.locale,
            )?
        } else {
            0
        };
        let depth = if format.uses_depth() {
            parse_export_number(
                &self.export_depth,
                crate::l10n::tui::export_field_name(self.locale, false),
                self.locale,
            )?
        } else {
            0
        };
        let path = unique_export_path(&self.export_dir, &self.export_ts, format, self.locale)?;
        Ok(ExportRequest {
            format,
            top,
            depth,
            path,
        })
    }

    fn save_export_form(&mut self) {
        let req = match self.build_export_request() {
            Ok(req) => req,
            Err(e) => {
                self.export_error = Some(e);
                return;
            }
        };
        match self.write_export(&req) {
            Ok(()) => {
                self.mode = Mode::Normal;
                self.export_error = None;
                self.message = Some(app_message(
                    self.locale,
                    &AppMsg::SaveDone {
                        path: req.path.display().to_string(),
                        format: crate::l10n::tui::export_format_label(
                            self.locale,
                            req.format.label(),
                            super::ui::export_machine_name(req.format),
                        ),
                    },
                ));
            }
            Err(e) => {
                self.export_error =
                    Some(app_message(self.locale, &AppMsg::SaveFailed { detail: e }));
            }
        }
    }

    fn cancel_export(&mut self) {
        self.mode = Mode::Normal;
        self.export_error = None;
        self.message = Some(app_message(self.locale, &AppMsg::SaveCancelled));
    }

    fn write_export(&mut self, req: &ExportRequest) -> Result<(), String> {
        let Some(out) = self.outcome.as_ref() else {
            return Err(app_message(self.locale, &AppMsg::SaveNoResult));
        };
        let file = report::create_private(&req.path, true).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                app_message(
                    self.locale,
                    &AppMsg::SaveAlreadyExists {
                        path: req.path.display().to_string(),
                    },
                )
            } else {
                e.to_string()
            }
        })?;
        let meta = report::build_meta(
            out,
            &self.root_display,
            self.root_kind.label(),
            &self.profile_label,
            self.threads,
            &self.engine_options,
            self.metric_label(),
            self.alloc_collected,
        );
        let opts = OutputOptions {
            format: req.format,
            depth: req.depth,
            top: req.top,
            sort_field: self.sort_field,
            sort_dir: self.sort_dir,
            size: self.size_format,
            ascii: false,
            color: false,
            metric: self.metric,
            locale: self.locale,
        };
        let mut w = std::io::BufWriter::new(file);
        output::write_output(&mut w, out, &meta, &opts).map_err(|e| e.to_string())?;
        std::io::Write::flush(&mut w).map_err(|e| e.to_string())
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c')) {
            self.force_quit = true;
            return;
        }
        // 再帰削除とその後の再スキャンは中止できない。Ctrl+C による強制終了
        // だけを許可し、Esc / q / 移動キーなどは受け付けない。
        if self.deleting || self.post_delete_rescan {
            return;
        }
        match self.mode {
            Mode::Filter => self.on_key_filter(key),
            Mode::Help => self.on_key_help(key),
            Mode::ConfirmQuit => {
                if is_plain_key(&key) && matches!(key.code, KeyCode::Char('y') | KeyCode::Char('Y'))
                {
                    self.force_quit = true;
                } else {
                    self.mode = Mode::Normal;
                }
            }
            Mode::ExportForm => self.on_key_export_form(key),
            Mode::ConfirmDelete => self.on_key_confirm_delete(key),
            Mode::Errors => self.on_key_errors(key),
            Mode::Normal => self.on_key_normal(key),
        }
    }

    fn on_key_help(&mut self, key: KeyEvent) {
        use KeyCode::*;
        if !is_plain_key(&key) {
            return;
        }
        match key.code {
            Esc | Char('?') | Char('q') => self.mode = Mode::Normal,
            Up | Char('k') => self.help_scroll = self.help_scroll.saturating_sub(1),
            Down | Char('j') => self.help_scroll = (self.help_scroll + 1).min(self.help_max_scroll),
            PageUp => self.help_scroll = self.help_scroll.saturating_sub(10),
            PageDown => self.help_scroll = (self.help_scroll + 10).min(self.help_max_scroll),
            Home | Char('g') => self.help_scroll = 0,
            End | Char('G') => self.help_scroll = self.help_max_scroll,
            _ => {}
        }
    }

    fn on_key_filter(&mut self, key: KeyEvent) {
        self.filter_cursor = self.filter_cursor.min(self.filter.len());
        while self.filter_cursor > 0 && !self.filter.is_char_boundary(self.filter_cursor) {
            self.filter_cursor -= 1;
        }
        if is_backspace(&key) {
            if self.filter_cursor > 0 {
                let prev = prev_char_boundary(&self.filter, self.filter_cursor);
                self.filter.remove(prev);
                self.filter_cursor = prev;
                self.update_filter_match_count();
            }
            return;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('u') | KeyCode::Char('U') => {
                    self.filter.clear();
                    self.filter_cursor = 0;
                    self.update_filter_match_count();
                }
                KeyCode::Char('w') | KeyCode::Char('W') => {
                    delete_word_before(&mut self.filter, &mut self.filter_cursor);
                    self.update_filter_match_count();
                }
                _ => {}
            }
            return;
        }
        if !is_plain_key(&key) {
            return;
        }
        match key.code {
            KeyCode::Enter => {
                self.mode = Mode::Normal;
                self.sel = 0;
                self.rebuild();
                self.message = if self.filter.is_empty() {
                    None
                } else {
                    Some(app_message(
                        self.locale,
                        &AppMsg::FilterApplied {
                            filter: self.filter.clone(),
                            count: self.listing.len(),
                        },
                    ))
                };
                self.filter_cursor = 0;
                self.filter_match_count = None;
            }
            KeyCode::Esc => {
                self.filter.clear();
                self.filter_cursor = 0;
                self.filter_match_count = None;
                self.mode = Mode::Normal;
                self.sel = 0;
                self.rebuild();
            }
            KeyCode::Left => {
                self.filter_cursor = prev_char_boundary(&self.filter, self.filter_cursor);
            }
            KeyCode::Right => {
                self.filter_cursor = next_char_boundary(&self.filter, self.filter_cursor);
            }
            KeyCode::Home => self.filter_cursor = 0,
            KeyCode::End => self.filter_cursor = self.filter.len(),
            KeyCode::Delete => {
                if self.filter_cursor < self.filter.len() {
                    self.filter.remove(self.filter_cursor);
                    self.update_filter_match_count();
                }
            }
            KeyCode::Char(c) if !c.is_control() => {
                self.filter.insert(self.filter_cursor, c);
                self.filter_cursor += c.len_utf8();
                self.update_filter_match_count();
            }
            _ => {}
        }
    }

    fn on_key_errors(&mut self, key: KeyEvent) {
        if !is_plain_key(&key) {
            return;
        }
        let count = self.outcome.as_ref().map(|o| o.errors.len()).unwrap_or(0);
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.err_sel = self.err_sel.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                self.err_sel = (self.err_sel + 1).min(count.saturating_sub(1));
            }
            KeyCode::Esc | KeyCode::Char('E') | KeyCode::Char('q') => self.mode = Mode::Normal,
            _ => {}
        }
    }

    fn on_key_normal(&mut self, key: KeyEvent) {
        use KeyCode::*;
        let backspace = is_backspace(&key);
        if !backspace && !is_plain_key(&key) {
            return;
        }
        if self.scanning {
            match key.code {
                Char(' ') => match self.control.state() {
                    ControlState::Paused => {
                        self.control.resume();
                        self.paused = false;
                        self.message = Some(app_message(self.locale, &AppMsg::Resumed));
                    }
                    _ => {
                        self.control.pause();
                        self.paused = true;
                        self.message = Some(app_message(self.locale, &AppMsg::Paused));
                    }
                },
                Esc => {
                    self.control.cancel();
                    self.cancel_requested = true;
                    self.message = Some(app_message(self.locale, &AppMsg::CancelRequested));
                }
                Char('q') => {
                    if !self.cancel_requested {
                        self.control.cancel();
                        self.cancel_requested = true;
                    }
                    self.mode = Mode::ConfirmQuit;
                }
                _ => {}
            }
            return;
        }
        if backspace {
            self.go_up();
            return;
        }
        match key.code {
            Esc if !self.filter.is_empty() => self.clear_filter(),
            Esc => {}
            Char('q') if !self.filter.is_empty() => self.clear_filter(),
            Char('q') => self.quit = true,
            Up | Char('k') => {
                self.sel = self.sel.saturating_sub(1);
            }
            Down | Char('j') => {
                self.sel = (self.sel + 1).min(self.listing.len().saturating_sub(1));
            }
            Home | Char('g') => self.sel = 0,
            End | Char('G') => self.sel = self.listing.len().saturating_sub(1),
            Enter | Right | Char('l') => self.enter(),
            Left | Backspace | Char('h') => self.go_up(),
            Char('s') => {
                self.sort_field = self.sort_field.next();
                self.rebuild();
                self.message = Some(app_message(
                    self.locale,
                    &AppMsg::SortChanged {
                        label: self.sort_label(),
                        hint: true,
                    },
                ));
            }
            Char('S') => {
                self.sort_dir = self.sort_dir.toggled();
                self.rebuild();
                self.message = Some(app_message(
                    self.locale,
                    &AppMsg::SortChanged {
                        label: self.sort_label(),
                        hint: false,
                    },
                ));
            }
            Char('u') => {
                self.size_format.cycle_fixed();
                let label = crate::l10n::tui::size_display_label(
                    self.locale,
                    self.size_format.is_auto(),
                    &self.size_format.display_label(),
                );
                self.message = Some(app_message(self.locale, &AppMsg::UnitChanged { label }));
            }
            Char('U') => {
                self.size_format.toggle_system();
                self.message = Some(app_message(
                    self.locale,
                    &AppMsg::UnitSystemChanged {
                        base: self.size_format.system_label(),
                        description: crate::l10n::tui::system_description(
                            self.locale,
                            self.size_format.is_iec(),
                        ),
                    },
                ));
            }
            Char('a') => {
                let Some(next) = self.next_metric() else {
                    self.message = Some(app_message(self.locale, &AppMsg::NetworkMetricNote));
                    return;
                };
                if next == self.metric {
                    self.message = Some(app_message(self.locale, &AppMsg::NetworkMetricNote));
                    return;
                }
                self.metric = next;
                self.rebuild();
                self.message = Some(app_message(
                    self.locale,
                    &AppMsg::MetricChanged {
                        label: self.metric_display_label().to_string(),
                    },
                ));
            }
            Char('/') => {
                self.filter.clear();
                self.filter_cursor = 0;
                self.sel = 0;
                self.rebuild();
                self.update_filter_match_count();
                self.mode = Mode::Filter;
                self.message = None;
            }
            Char('E') => {
                self.mode = Mode::Errors;
                self.err_sel = 0;
            }
            Char('e') => self.begin_export(),
            Char('d') => self.begin_delete(),
            Char('?') => {
                self.help_scroll = 0;
                self.mode = Mode::Help;
            }
            _ => {}
        }
    }
}

fn parse_export_number(
    value: &str,
    field: &'static str,
    locale: crate::locale::Locale,
) -> Result<usize, String> {
    if value.is_empty() {
        return Err(crate::l10n::app_message(
            locale,
            &AppMsg::ExportInputRequired { field },
        ));
    }
    value
        .parse::<usize>()
        .map_err(|_| crate::l10n::app_message(locale, &AppMsg::ExportInputTooLarge { field }))
}

/// 既存ファイルと衝突しない保存先を決める。
fn unique_export_path(
    dir: &std::path::Path,
    ts: &str,
    format: OutputFormat,
    locale: crate::locale::Locale,
) -> Result<PathBuf, String> {
    let ext = format.extension();
    for i in 0..100u32 {
        let candidate = if i == 0 {
            dir.join(format!("dskr-{ts}.{ext}"))
        } else {
            dir.join(format!("dskr-{ts}-{i}.{ext}"))
        };
        if std::fs::symlink_metadata(&candidate).is_err() {
            return Ok(candidate);
        }
    }
    Err(crate::l10n::app_message(
        locale,
        &AppMsg::ExportPathUnavailable,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::node::{Node, Tree};
    use crate::scan::platform;
    use std::ffi::OsStr;
    use std::time::Duration;

    fn test_app() -> App {
        App::new(
            PathBuf::from("/tmp"),
            RootKind::Local,
            "local".to_string(),
            Metric::Allocated,
            true,
            false,
            Arc::new(Progress::new()),
            Arc::new(Control::new()),
            2,
            "{}".to_string(),
            Locale::Ja,
        )
    }

    fn finish_scan(app: &mut App) {
        let mut tree = Tree::with_root(OsStr::new("/tmp"), 0);
        let dir = tree
            .push_child_capped(0, OsStr::new("sub"), Node::dir(0, 1, 0), 100)
            .unwrap();
        tree.push_child_capped(
            dir,
            OsStr::new("a.bin"),
            Node::file(dir, 2, 100, 100, 1_704_067_200),
            100,
        )
        .unwrap();
        tree.aggregate();
        app.finish(ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: 3,
            dirs: 2,
            error_count: 0,
            bytes_alloc: 100,
            bytes_logical: 100,
            elapsed: Duration::from_millis(5),
            root: PathBuf::from("/tmp"),
        });
    }

    /// ルート直下に指定した名前のファイルを持つアプリを作る。
    fn app_with_children(names: &[&str]) -> App {
        let mut tree = Tree::with_root(OsStr::new("/tmp"), 0);
        for name in names {
            tree.push_child_capped(0, OsStr::new(name), Node::file(0, 1, 1, 1, 0), 100)
                .unwrap();
        }
        tree.aggregate();
        let mut app = test_app();
        app.finish(ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: names.len() as u64 + 1,
            dirs: 1,
            error_count: 0,
            bytes_alloc: names.len() as u64,
            bytes_logical: names.len() as u64,
            elapsed: Duration::from_millis(1),
            root: PathBuf::from("/tmp"),
        });
        app
    }

    fn test_app_at(root: &std::path::Path, allow_delete: bool) -> App {
        App::new(
            root.to_path_buf(),
            RootKind::Local,
            "local".to_string(),
            Metric::Allocated,
            true,
            allow_delete,
            Arc::new(Progress::new()),
            Arc::new(Control::new()),
            2,
            "{}".to_string(),
            Locale::Ja,
        )
    }

    /// 実ディレクトリを 1 階層分だけ読み取ってツリーを作る。
    fn finish_real_scan(app: &mut App, root: &std::path::Path) {
        let mut tree = Tree::with_root(root.as_os_str(), 0);
        if let Ok(md) = std::fs::symlink_metadata(root) {
            if let Some(id) = platform::file_id(&md, root, false) {
                tree.set_id(0, id, false);
            }
        }
        let mut entries: Vec<_> = std::fs::read_dir(root).unwrap().flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name();
            let path = entry.path();
            let md = entry.metadata().unwrap();
            let link_like = md.file_type().is_symlink() || platform::is_reparse_point(&md);
            let id = platform::file_id(&md, &path, link_like);
            if md.is_dir() {
                let d = tree
                    .push_child_capped(0, &name, Node::dir(0, 1, 0), 100)
                    .unwrap();
                if let Some(id) = id {
                    tree.set_id(d, id, link_like);
                }
                for child in std::fs::read_dir(&path).unwrap().flatten() {
                    let child_path = child.path();
                    let cmd = child.metadata().unwrap();
                    let child_link =
                        cmd.file_type().is_symlink() || platform::is_reparse_point(&cmd);
                    let cid = platform::file_id(&cmd, &child_path, child_link);
                    let child_name = child.file_name();
                    let n = Node::file(d, 2, cmd.len(), cmd.len(), 0);
                    let ci = tree.push_child_capped(d, &child_name, n, 100).unwrap();
                    if let Some(cid) = cid {
                        tree.set_id(ci, cid, child_link);
                    }
                }
            } else {
                let idx = tree
                    .push_child_capped(0, &name, Node::file(0, 1, md.len(), md.len(), 0), 100)
                    .unwrap();
                if let Some(id) = id {
                    tree.set_id(idx, id, link_like);
                }
            }
        }
        tree.aggregate();
        app.finish(ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: 0,
            dirs: 0,
            error_count: 0,
            bytes_alloc: 0,
            bytes_logical: 0,
            elapsed: Duration::from_millis(0),
            root: root.to_path_buf(),
        });
    }

    fn select_name(app: &mut App, name: &str) {
        let idx = {
            let t = app.tree().unwrap();
            let cur = app.cur();
            t.children(cur)
                .iter()
                .copied()
                .find(|&i| t.name(i).to_string_lossy() == name)
                .unwrap_or_else(|| panic!("{name} がありません"))
        };
        app.sel = app
            .listing
            .iter()
            .position(|&i| i == idx)
            .unwrap_or_else(|| panic!("{name} が一覧にありません"));
    }

    #[test]
    fn path_of_builds_nested_path_from_root() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        std::fs::create_dir_all(&victim).unwrap();
        std::fs::write(victim.join("a.bin"), b"x").unwrap();
        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());

        let t = app.tree().unwrap();
        let victim_idx = t
            .children(0)
            .iter()
            .copied()
            .find(|&i| t.name(i).to_string_lossy() == "victim")
            .unwrap();
        let file_idx = t
            .children(victim_idx)
            .iter()
            .copied()
            .find(|&i| t.name(i).to_string_lossy() == "a.bin")
            .unwrap();

        assert_eq!(
            app.path_of(file_idx),
            dir.path().join("victim").join("a.bin")
        );
    }

    #[test]
    fn delete_target_marks_hidden_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".hidden"), b"x").unwrap();
        std::fs::write(dir.path().join("visible"), b"x").unwrap();
        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());

        select_name(&mut app, ".hidden");
        app.begin_delete();
        assert!(matches!(app.mode, Mode::ConfirmDelete));
        assert!(app.delete_target.as_ref().unwrap().hidden);

        app.mode = Mode::Normal;
        app.delete_target = None;
        select_name(&mut app, "visible");
        app.begin_delete();
        assert!(!app.delete_target.as_ref().unwrap().hidden);
    }

    #[cfg(windows)]
    #[test]
    fn deleting_followed_windows_symlink_removes_link_only() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("inside"), b"x").unwrap();
        let link = dir.path().join("link");
        std::os::windows::fs::symlink_dir(&target, &link)
            .expect("ディレクトリシンボリックリンクを作成できる");

        let mut tree = Tree::with_root(dir.path().as_os_str(), 0);
        let root_md = std::fs::symlink_metadata(dir.path()).unwrap();
        tree.set_id(
            0,
            platform::file_id(&root_md, dir.path(), false).unwrap(),
            false,
        );
        let link_idx = tree
            .push_child_capped(0, OsStr::new("link"), Node::dir(0, 1, 0), 100)
            .unwrap();
        tree.push_child_capped(
            link_idx,
            OsStr::new("inside"),
            Node::file(link_idx, 2, 10, 1, 0),
            100,
        )
        .unwrap();
        tree.aggregate();
        let md = std::fs::symlink_metadata(&link).unwrap();
        tree.set_id(link_idx, platform::file_id(&md, &link, true).unwrap(), true);

        let mut app = test_app_at(dir.path(), true);
        app.finish(ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: 2,
            dirs: 1,
            error_count: 0,
            bytes_alloc: 10,
            bytes_logical: 1,
            elapsed: Duration::from_millis(1),
            root: dir.path().to_path_buf(),
        });

        app.sel = app
            .listing
            .iter()
            .position(|&i| app.tree().unwrap().name(i).to_string_lossy() == "link")
            .unwrap();
        app.begin_delete();
        assert!(matches!(app.mode, Mode::ConfirmDelete));
        app.perform_delete();

        assert!(std::fs::symlink_metadata(&link).is_err());
        assert!(target.is_dir());
        assert!(target.join("inside").exists());
        assert!(app
            .message
            .as_deref()
            .unwrap_or("")
            .contains("削除しました"));
    }

    #[cfg(unix)]
    #[test]
    fn deleting_followed_symlink_with_children_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("inside"), b"x").unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();

        let mut tree = Tree::with_root(dir.path().as_os_str(), 0);
        let root_md = std::fs::symlink_metadata(dir.path()).unwrap();
        tree.set_id(
            0,
            platform::file_id(&root_md, dir.path(), false).unwrap(),
            false,
        );
        let link_idx = tree
            .push_child_capped(0, OsStr::new("link"), Node::dir(0, 1, 0), 100)
            .unwrap();
        tree.push_child_capped(
            link_idx,
            OsStr::new("inside"),
            Node::file(link_idx, 2, 10, 1, 0),
            100,
        )
        .unwrap();
        tree.aggregate();
        let md = std::fs::symlink_metadata(&link).unwrap();
        tree.set_id(link_idx, platform::file_id(&md, &link, true).unwrap(), true);

        let mut app = test_app_at(dir.path(), true);
        app.finish(ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: 2,
            dirs: 1,
            error_count: 0,
            bytes_alloc: 10,
            bytes_logical: 1,
            elapsed: Duration::from_millis(1),
            root: dir.path().to_path_buf(),
        });

        app.sel = app
            .listing
            .iter()
            .position(|&i| app.tree().unwrap().name(i).to_string_lossy() == "link")
            .unwrap();
        app.begin_delete();

        assert!(matches!(app.mode, Mode::Normal));
        assert!(app.delete_target.is_none());
        assert!(link.exists());
        assert!(
            app.message
                .as_deref()
                .unwrap_or("")
                .contains("--follow-links"),
            "{:?}",
            app.message
        );
    }

    #[cfg(unix)]
    #[test]
    fn deleting_hardlink_owner_moves_allocation_to_survivor() {
        use std::collections::HashMap;

        let dir = tempfile::tempdir().unwrap();
        let f1 = dir.path().join("f1");
        let f2 = dir.path().join("f2");
        std::fs::write(&f1, b"x").unwrap();
        std::fs::hard_link(&f1, &f2).unwrap();

        let mut tree = Tree::with_root(dir.path().as_os_str(), 0);
        let n1 = tree
            .push_child_capped(0, OsStr::new("f1"), Node::file(0, 1, 100, 1, 0), 100)
            .unwrap();
        let n2 = tree
            .push_child_capped(0, OsStr::new("f2"), Node::file(0, 1, 0, 1, 0), 100)
            .unwrap();
        tree.aggregate();
        let root_md = std::fs::symlink_metadata(dir.path()).unwrap();
        tree.set_id(
            0,
            platform::file_id(&root_md, dir.path(), false).unwrap(),
            false,
        );
        for (idx, path) in [(n1, &f1), (n2, &f2)] {
            let md = std::fs::symlink_metadata(path).unwrap();
            tree.set_id(idx, platform::file_id(&md, path, false).unwrap(), false);
        }

        let mut groups = HashMap::new();
        groups.insert((1u64, 1u64), vec![n1, n2]);
        let mut app = test_app_at(dir.path(), true);
        app.finish(ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: groups,
            truncated: false,
            cancelled: false,
            entries: 2,
            dirs: 0,
            error_count: 0,
            bytes_alloc: 100,
            bytes_logical: 2,
            elapsed: Duration::from_millis(1),
            root: dir.path().to_path_buf(),
        });

        app.sel = app
            .listing
            .iter()
            .position(|&i| app.tree().unwrap().name(i).to_string_lossy() == "f1")
            .unwrap();
        app.begin_delete();
        assert!(matches!(app.mode, Mode::ConfirmDelete));
        app.perform_delete();

        assert!(!f1.exists());
        assert!(f2.exists());
        let tree = app.tree().unwrap();
        assert_eq!(tree.node(n2).own_alloc, 100);
        assert_eq!(tree.node(tree.root).total_alloc, 100);
        assert!(app.outcome.as_ref().unwrap().hardlink_groups.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn deleting_hardlink_owner_inside_directory_moves_allocation_to_survivor() {
        use std::collections::HashMap;

        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        let inside = sub.join("inside");
        let outside = dir.path().join("outside");
        std::fs::write(&inside, b"x").unwrap();
        std::fs::hard_link(&inside, &outside).unwrap();

        let mut tree = Tree::with_root(dir.path().as_os_str(), 0);
        let sub_idx = tree
            .push_child_capped(0, OsStr::new("sub"), Node::dir(0, 1, 0), 100)
            .unwrap();
        let inside_idx = tree
            .push_child_capped(
                sub_idx,
                OsStr::new("inside"),
                Node::file(sub_idx, 2, 100, 1, 0),
                100,
            )
            .unwrap();
        let outside_idx = tree
            .push_child_capped(0, OsStr::new("outside"), Node::file(0, 1, 0, 1, 0), 100)
            .unwrap();
        tree.aggregate();
        for (idx, path) in [
            (&sub_idx, &sub),
            (&inside_idx, &inside),
            (&outside_idx, &outside),
        ] {
            let md = std::fs::symlink_metadata(path).unwrap();
            tree.set_id(*idx, platform::file_id(&md, path, false).unwrap(), false);
        }

        let mut groups = HashMap::new();
        groups.insert((1u64, 1u64), vec![inside_idx, outside_idx]);
        let mut app = test_app_at(dir.path(), true);
        app.finish(ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: groups,
            truncated: false,
            cancelled: false,
            entries: 3,
            dirs: 1,
            error_count: 0,
            bytes_alloc: 100,
            bytes_logical: 2,
            elapsed: Duration::from_millis(1),
            root: dir.path().to_path_buf(),
        });

        app.delete_target = Some(DeleteTarget {
            node: inside_idx,
            path: inside.clone(),
            kind: NodeKind::File,
            expected: app.tree().unwrap().id(inside_idx),
            expected_link_like: false,
            parent_expected: None,
            bytes: 100,
            files: 1,
            dirs: 0,
            truncated: false,
            hidden: false,
            blocked_reason: None,
            server_enforced: false,
            recursive: None,
            input: String::new(),
            error: None,
        });
        app.perform_delete();

        assert!(!inside.exists());
        assert!(sub.exists());
        assert!(outside.exists());
        let tree = app.tree().unwrap();
        assert_eq!(tree.node(outside_idx).own_alloc, 100);
        assert_eq!(tree.node(tree.root).total_alloc, 100);
        assert!(app.outcome.as_ref().unwrap().hardlink_groups.is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn windows_network_profile_without_alloc_cannot_toggle_metric() {
        let mut app = App::new(
            PathBuf::from(r"C:\"),
            RootKind::Unc,
            "network".to_string(),
            Metric::Logical,
            false,
            false,
            Arc::new(Progress::new()),
            Arc::new(Control::new()),
            2,
            "{}".to_string(),
            Locale::Ja,
        );
        assert!(!app.alloc_collected);
        app.scanning = false;
        app.on_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        assert_eq!(app.metric, Metric::Logical);
        assert!(app.message.as_deref().unwrap_or("").contains("見かけ"));
    }

    #[test]
    fn a_key_without_another_metric_shows_network_note() {
        let mut app = test_app();
        app.alloc_collected = false;
        app.metric = Metric::Logical;
        app.scanning = false;
        app.on_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        assert_eq!(app.metric, Metric::Logical);
        assert!(app.message.as_deref().unwrap_or("").contains("見かけ"));
    }

    #[test]
    fn finish_falls_back_from_shared_once_when_unpublished() {
        let mut app = test_app();
        app.metric = Metric::SharedOnce;
        let mut tree = Tree::with_root(OsStr::new("/tmp"), 0);
        tree.push_child_capped(0, OsStr::new("a"), Node::file(0, 1, 10, 20, 0), 100)
            .unwrap();
        tree.aggregate();
        app.finish(ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: 2,
            dirs: 0,
            error_count: 0,
            bytes_alloc: 10,
            bytes_logical: 20,
            elapsed: Duration::from_millis(1),
            root: PathBuf::from("/tmp"),
        });
        assert_eq!(app.metric, Metric::Logical);
        assert!(app.message.as_deref().unwrap_or("").contains("共有"));
    }

    #[test]
    fn a_key_recovers_when_current_metric_is_unavailable() {
        let mut app = test_app();
        app.metric = Metric::SharedOnce;
        app.scanning = false;
        app.on_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        assert_eq!(app.metric, Metric::Allocated);
    }

    #[test]
    fn metric_cycles_through_shared_once_when_available() {
        let mut app = app_with_children(&["a"]);
        let values = vec![0, 7];
        let tree = &mut app.outcome.as_mut().unwrap().tree;
        tree.shared_once = Some(values);
        tree.shared_blocks = crate::scan::shared::SharedBlockSummary {
            applied: true,
            published: true,
            shared_blocks_once: Some(7),
            exact: true,
            baseline: false,
            statuses: vec![crate::scan::shared::SharedBlockStatus::Exact],
        };
        app.rebuild();
        app.metric = Metric::Allocated;

        app.on_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        assert_eq!(app.metric, Metric::Logical);
        app.on_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        assert_eq!(app.metric, Metric::SharedOnce);
        app.on_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        assert_eq!(app.metric, Metric::Allocated);
    }

    #[test]
    fn ctrl_c_requests_force_quit() {
        let mut app = test_app();
        app.on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(app.force_quit);
    }

    #[test]
    fn ctrl_h_is_treated_as_backspace() {
        assert!(is_backspace(&KeyEvent::new(
            KeyCode::Char('h'),
            KeyModifiers::CONTROL
        )));
        assert!(is_backspace(&KeyEvent::new(
            KeyCode::Char('H'),
            KeyModifiers::CONTROL
        )));
        assert!(is_backspace(&KeyEvent::new(
            KeyCode::Backspace,
            KeyModifiers::NONE
        )));
        assert!(!is_backspace(&KeyEvent::new(
            KeyCode::Char('h'),
            KeyModifiers::NONE
        )));
    }

    #[test]
    fn plain_key_allows_shift_but_not_command_modifiers() {
        assert!(is_plain_key(&KeyEvent::new(
            KeyCode::Char('S'),
            KeyModifiers::SHIFT
        )));
        assert!(is_plain_key(&KeyEvent::new(
            KeyCode::Char('q'),
            KeyModifiers::NONE
        )));
        assert!(!is_plain_key(&KeyEvent::new(
            KeyCode::Char('q'),
            KeyModifiers::CONTROL
        )));
        assert!(!is_plain_key(&KeyEvent::new(
            KeyCode::Char('s'),
            KeyModifiers::ALT
        )));
    }

    #[test]
    fn entering_filter_mode_clears_applied_filter_and_listing() {
        let mut app = test_app();
        app.scanning = false;
        finish_scan(&mut app);
        app.filter = "zzz".into();
        app.filter_cursor = 3;
        app.rebuild();
        assert!(app.listing.is_empty());

        app.on_key(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE));
        assert_eq!(app.mode, Mode::Filter);
        assert!(app.filter.is_empty());
        assert_eq!(app.filter_cursor, 0);
        assert_eq!(app.listing.len(), 1);
        assert!(app.message.is_none());
    }

    #[test]
    fn q_clears_applied_filter_before_quitting() {
        let mut app = test_app();
        app.scanning = false;
        finish_scan(&mut app);
        app.filter = "sub".into();
        app.filter_cursor = 3;
        app.rebuild();

        app.on_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE));
        assert!(!app.quit);
        assert!(app.filter.is_empty());
        assert_eq!(app.listing.len(), 1);
        assert!(app.message.as_deref().unwrap_or("").contains("解除"));

        app.on_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE));
        assert!(app.quit);
    }

    #[test]
    fn q_is_a_normal_character_while_editing_a_filter() {
        let mut app = test_app();
        app.scanning = false;
        app.mode = Mode::Filter;
        app.on_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE));
        assert_eq!(app.filter, "q");
        assert!(!app.quit);
    }

    #[test]
    fn esc_clears_applied_filter_in_normal_mode() {
        let mut app = test_app();
        app.scanning = false;
        finish_scan(&mut app);
        app.filter = "zzz".into();
        app.filter_cursor = 3;
        app.filter_match_count = Some(0);
        app.rebuild();
        assert!(app.listing.is_empty());

        app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.mode, Mode::Normal);
        assert!(app.filter.is_empty());
        assert_eq!(app.filter_cursor, 0);
        assert_eq!(app.filter_match_count, None);
        assert_eq!(app.listing.len(), 1);
        assert!(app.message.as_deref().unwrap_or("").contains("解除"));
    }

    #[test]
    fn filter_match_count_tracks_input() {
        let mut app = test_app();
        app.scanning = false;
        finish_scan(&mut app);
        app.on_key(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE));
        assert_eq!(app.filter_match_count, Some(1));

        app.on_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE));
        assert_eq!(app.filter_match_count, Some(1));
        app.on_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::NONE));
        assert_eq!(app.filter_match_count, Some(0));
        app.on_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(app.filter_match_count, Some(1));

        app.filter = "SUB".into();
        app.update_filter_match_count();
        assert_eq!(app.filter_match_count, Some(1));
    }

    #[test]
    fn name_matches_handles_ascii_and_unicode_case() {
        assert!(name_matches(OsStr::new("ReadMe.MD"), "readme"));
        assert!(name_matches(OsStr::new("README.md"), "readme.md"));
        assert!(!name_matches(OsStr::new("readme"), "xyz"));
        assert!(name_matches(OsStr::new("ÄBC"), "äbc"));
        assert!(name_matches(OsStr::new("あい"), "あ"));
        assert!(name_matches(OsStr::new("anything"), ""));
    }

    #[test]
    fn filter_cache_refines_prefix_matches() {
        let mut app = app_with_children(&["alpha", "alpine", "beta", "ALPHA"]);
        app.scanning = false;
        app.on_key(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE));
        assert_eq!(app.filter_match_count, Some(4));
        assert_eq!(app.filter_cache.as_ref().unwrap().matches.len(), 4);

        app.on_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        assert_eq!(app.filter_match_count, Some(4));
        let cache = app.filter_cache.as_ref().unwrap();
        assert_eq!(cache.text, "a");
        assert_eq!(cache.matches.len(), 4);

        app.on_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
        assert_eq!(app.filter_match_count, Some(3));
        let cache = app.filter_cache.as_ref().unwrap();
        assert_eq!(cache.text, "al");
        assert_eq!(cache.matches.len(), 3);

        // 削除で前方一致が崩れると全件を調べ直す。
        app.on_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(app.filter_match_count, Some(4));
        assert_eq!(app.filter_cache.as_ref().unwrap().text, "a");

        app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.mode, Mode::Normal);
        assert!(app.filter_cache.is_none());
        assert_eq!(app.listing.len(), 4);
    }

    #[test]
    fn filter_input_accepts_ctrl_h_and_ignores_modified_chars() {
        let mut app = test_app();
        app.scanning = false;
        app.mode = Mode::Filter;
        app.filter = "abc".into();
        app.filter_cursor = 3;

        app.on_key(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::CONTROL));
        assert_eq!(app.filter, "ab");

        app.on_key(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE));
        assert_eq!(app.filter, "abh");

        app.on_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL));
        assert_eq!(app.filter, "abh");

        app.on_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::ALT));
        assert_eq!(app.filter, "abh");

        app.on_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(app.filter, "ab");
    }

    #[test]
    fn filter_cursor_edits_in_the_middle() {
        let mut app = test_app();
        app.scanning = false;
        app.mode = Mode::Filter;
        app.filter = "abc".into();
        app.filter_cursor = 3;

        app.on_key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
        assert_eq!(app.filter_cursor, 2);
        app.on_key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
        assert_eq!(app.filter_cursor, 1);

        app.on_key(KeyEvent::new(KeyCode::Char('X'), KeyModifiers::NONE));
        assert_eq!(app.filter, "aXbc");
        assert_eq!(app.filter_cursor, 2);

        app.on_key(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE));
        assert_eq!(app.filter, "aXc");
        assert_eq!(app.filter_cursor, 2);

        app.on_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(app.filter, "ac");
        assert_eq!(app.filter_cursor, 1);
        app.on_key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE));
        assert_eq!(app.filter, "abc");
        assert_eq!(app.filter_cursor, 2);

        app.on_key(KeyEvent::new(KeyCode::Home, KeyModifiers::NONE));
        assert_eq!(app.filter_cursor, 0);
        app.on_key(KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
        assert_eq!(app.filter_cursor, 3);
        app.on_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        assert_eq!(app.filter_cursor, 3);
        app.on_key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
        assert_eq!(app.filter_cursor, 2);
    }

    #[test]
    fn filter_cursor_handles_multibyte_chars() {
        let mut app = test_app();
        app.scanning = false;
        app.mode = Mode::Filter;
        app.filter = "あい".into();
        app.filter_cursor = app.filter.len();

        app.on_key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
        assert_eq!(app.filter_cursor, "あ".len());
        app.on_key(KeyEvent::new(KeyCode::Char('X'), KeyModifiers::NONE));
        assert_eq!(app.filter, "あXい");
        app.on_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(app.filter, "あい");
        app.on_key(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE));
        assert_eq!(app.filter, "あ");
    }

    #[test]
    fn filter_ctrl_u_and_w_edit_at_cursor() {
        let mut app = test_app();
        app.scanning = false;
        app.mode = Mode::Filter;
        app.filter = "one two three".into();
        app.filter_cursor = app.filter.len();

        app.on_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert_eq!(app.filter, "one two ");
        assert_eq!(app.filter_cursor, 8);

        app.on_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert_eq!(app.filter, "one ");
        assert_eq!(app.filter_cursor, 4);

        app.on_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(app.filter, "");
        assert_eq!(app.filter_cursor, 0);
    }

    #[test]
    fn filter_enter_resets_cursor() {
        let mut app = test_app();
        app.scanning = false;
        app.mode = Mode::Filter;
        app.filter = "abc".into();
        app.filter_cursor = 1;
        app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.mode, Mode::Normal);
        assert_eq!(app.filter_cursor, 0);
        assert!(app.message.as_deref().unwrap_or("").contains("abc"));
    }

    #[test]
    fn modified_keys_do_not_trigger_normal_shortcuts() {
        let mut app = test_app();
        app.scanning = false;
        app.on_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL));
        assert!(!app.quit);
        app.on_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::ALT));
        assert_eq!(app.sort_field, SortField::Size);

        // 走査中も Ctrl+Space / Ctrl+Q は一時停止・終了確認にしない。
        app.scanning = true;
        app.on_key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
        assert_eq!(app.control.state(), ControlState::Running);
        app.on_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL));
        assert!(!matches!(app.mode, Mode::ConfirmQuit));
    }

    #[test]
    fn ctrl_y_does_not_confirm_force_quit() {
        let mut app = test_app();
        app.mode = Mode::ConfirmQuit;
        app.on_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL));
        assert!(!app.force_quit);
        assert_eq!(app.mode, Mode::Normal);
    }

    #[test]
    fn export_number_accepts_ctrl_h_as_backspace() {
        let mut app = test_app();
        app.scanning = false;
        app.mode = Mode::ExportForm;
        app.export_focus = ExportFocus::Top;
        app.export_top = "10".into();
        app.on_key(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::CONTROL));
        assert_eq!(app.export_top, "1");

        app.export_focus = ExportFocus::Format;
        let before = app.current_export_format();
        app.on_key(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::CONTROL));
        assert_eq!(app.current_export_format(), before);
    }

    #[test]
    fn delete_confirmation_accepts_ctrl_h_as_backspace() {
        let mut app = test_app();
        app.scanning = false;
        app.allow_delete = true;
        app.mode = Mode::ConfirmDelete;
        app.delete_target = Some(DeleteTarget {
            node: 1,
            path: PathBuf::from("/tmp/victim"),
            kind: NodeKind::Dir,
            expected: FileId::UNKNOWN,
            expected_link_like: false,
            parent_expected: None,
            bytes: 100,
            files: 0,
            dirs: 0,
            truncated: false,
            hidden: false,
            blocked_reason: None,
            server_enforced: false,
            recursive: None,
            input: "yes".into(),
            error: None,
        });

        app.on_key(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::CONTROL));
        assert_eq!(app.delete_target.as_ref().unwrap().input, "ye");

        app.on_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL));
        assert_eq!(app.delete_target.as_ref().unwrap().input, "ye");

        app.on_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE));
        assert_eq!(app.delete_target.as_ref().unwrap().input, "yes");
    }

    #[test]
    fn delete_while_scanning_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victim.txt");
        std::fs::write(&file, b"x").unwrap();
        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "victim.txt");
        app.scanning = true;

        app.begin_delete();
        assert!(app.delete_target.is_none());
        assert!(file.exists());
        assert!(app.message.as_deref().unwrap_or("").contains("走査中"));
    }

    #[test]
    fn network_blocked_delete_is_shown_and_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victim.txt");
        std::fs::write(&file, b"x").unwrap();
        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "victim.txt");
        app.delete_blocked_reason = Some(crate::delete::DeleteBlockReason::NetworkRoot);

        app.begin_delete();
        assert_eq!(app.mode, Mode::ConfirmDelete);
        let target = app.delete_target.as_ref().expect("確認画面を開く");
        assert!(target.blocked_reason.is_some());

        app.on_key_confirm_delete(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        assert!(file.exists(), "確定操作で削除してはいけない");
        assert!(app.delete_target.is_some(), "確認画面は維持する");
        assert!(
            app.delete_target
                .as_ref()
                .and_then(|t| t.error.as_deref())
                .unwrap_or("")
                .contains("ネットワーク"),
            "{:?}",
            app.delete_target.as_ref().and_then(|t| t.error.as_deref())
        );

        app.on_key_confirm_delete(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.delete_target.is_none());
        assert_eq!(app.mode, Mode::Normal);
    }

    #[test]
    fn network_profile_does_not_block_local_delete() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("victim.txt"), b"x").unwrap();
        let mut app = test_app_at(dir.path(), true);
        app.profile_label = "network".to_string();
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "victim.txt");

        app.begin_delete();
        assert_eq!(app.mode, Mode::ConfirmDelete);
        let target = app.delete_target.as_ref().expect("確認画面が開く");
        assert!(
            target.blocked_reason.is_none(),
            "性能プロファイルだけでローカル削除を拒否してはいけない"
        );
    }

    #[cfg(windows)]
    #[test]
    fn capability_block_reason_detects_network_path() {
        let caps = target_capabilities(Path::new(r"\\server\share"), false, false)
            .expect("network capability");
        assert_eq!(
            capability_block_reason(&caps, NodeKind::File),
            Some(crate::delete::DeleteBlockReason::NetworkRoot)
        );

        // 明示 opt-in 時はサーバー権限に委ねる能力へ切り替わり、対象単位で
        // ブロックしない。
        let caps =
            target_capabilities(Path::new(r"\\server\share"), false, true).expect("network opt-in");
        assert_eq!(capability_block_reason(&caps, NodeKind::File), None);
        assert_eq!(capability_block_reason(&caps, NodeKind::Dir), None);
    }

    #[test]
    fn capability_block_reason_ignores_missing_path() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.txt");
        let blocked = target_capabilities(&missing, false, false)
            .as_ref()
            .and_then(|caps| capability_block_reason(caps, NodeKind::File));
        assert_eq!(
            blocked, None,
            "存在しないパスは check_target に NotFound を報告させる"
        );
    }

    #[test]
    fn deleting_root_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a"), b"x").unwrap();
        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());
        app.listing = vec![app.tree().unwrap().root];
        app.sel = 0;

        app.begin_delete();
        assert!(app.delete_target.is_none());
        assert!(dir.path().exists());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_delete_through_followed_link_child() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real");
        std::fs::create_dir(&real).unwrap();
        let secret = real.join("secret.txt");
        std::fs::write(&secret, b"keep").unwrap();
        let link = dir.path().join("link");
        symlink(&real, &link).unwrap();

        let mut tree = Tree::with_root(dir.path().as_os_str(), 0);
        if let Ok(md) = std::fs::symlink_metadata(dir.path()) {
            if let Some(id) = platform::file_id(&md, dir.path(), false) {
                tree.set_id(0, id, false);
            }
        }
        let link_idx = tree
            .push_child_capped(0, OsStr::new("link"), Node::other(0, 1, 0, 0, 0), 100)
            .unwrap();
        let link_md = std::fs::symlink_metadata(&link).unwrap();
        tree.set_id(
            link_idx,
            platform::file_id(&link_md, &link, true).unwrap(),
            true,
        );
        let secret_idx = tree
            .push_child_capped(
                link_idx,
                OsStr::new("secret.txt"),
                Node::file(link_idx, 2, 0, 5, 0),
                100,
            )
            .unwrap();
        let secret_md = std::fs::symlink_metadata(&secret).unwrap();
        tree.set_id(
            secret_idx,
            platform::file_id(&secret_md, &secret, false).unwrap(),
            false,
        );
        tree.aggregate();

        let mut app = test_app_at(dir.path(), true);
        app.finish(ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: 2,
            dirs: 0,
            error_count: 0,
            bytes_alloc: 5,
            bytes_logical: 5,
            elapsed: Duration::from_millis(1),
            root: dir.path().to_path_buf(),
        });
        app.stack = vec![0, link_idx];
        app.rebuild();
        select_name(&mut app, "secret.txt");

        app.begin_delete();
        assert!(app.delete_target.is_none());
        assert!(app.message.as_deref().unwrap_or("").contains("リンク経由"));
        assert!(secret.exists());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_delete_when_ancestor_became_symlink() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let ancestor = dir.path().join("a");
        std::fs::create_dir(&ancestor).unwrap();
        let file = ancestor.join("b.txt");
        std::fs::write(&file, b"keep").unwrap();

        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());
        let a_idx = {
            let tree = app.tree().unwrap();
            tree.children(tree.root)
                .iter()
                .copied()
                .find(|&i| tree.name(i).to_string_lossy() == "a")
                .unwrap()
        };
        app.stack.push(a_idx);
        app.rebuild();
        select_name(&mut app, "b.txt");

        let moved = dir.path().join("a-real");
        std::fs::rename(&ancestor, &moved).unwrap();
        symlink(&moved, &ancestor).unwrap();

        app.begin_delete();
        assert!(app.delete_target.is_none());
        assert!(app.message.as_deref().unwrap_or("").contains("リンク経由"));
        assert!(file.exists());
    }

    #[test]
    fn delete_error_message_distinguishes_states() {
        let path = Path::new("/tmp/victim");
        // ペイロードの理由にかかわらず、状態の接頭辞が区別されることを確認する。
        // ja は正本の文言 (l10n 委譲後も不変)。
        let refused = delete::DeleteError::Refused(delete::DeleteReason::ThroughLink);
        assert!(delete_error_message(Locale::Ja, path, &refused).contains("削除しませんでした"));
        let failed = delete::DeleteError::Failed(delete::DeleteReason::RemoveFailed {
            source: delete::OsError::new(None, "failed"),
        });
        assert!(delete_error_message(Locale::Ja, path, &failed).contains("削除されていません"));
        let partial = delete::DeleteError::Partial(delete::DeleteReason::ThroughLink);
        let message = delete_error_message(Locale::Ja, path, &partial);
        assert!(message.contains("一部のみ"));
        assert!(message.contains("再走査"));
        let unknown = delete::DeleteError::Unknown(delete::DeleteReason::ThroughLink);
        let message = delete_error_message(Locale::Ja, path, &unknown);
        assert!(message.contains("最終状態"));
        assert!(message.contains("再走査"));
        // en は英語の接頭辞になる。
        let message = delete_error_message(Locale::En, path, &refused);
        assert!(message.contains("Not deleted"), "{message}");
    }

    #[test]
    fn delete_failure_keeps_tree_and_reports_error() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victim.txt");
        std::fs::write(&file, b"x").unwrap();
        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "victim.txt");

        app.begin_delete();
        let target = app.delete_target.as_mut().unwrap();
        target.path = dir.path().join("missing.txt");
        app.perform_delete();

        assert!(file.exists());
        assert!(app.delete_target.is_none());
        assert!(app
            .message
            .as_deref()
            .unwrap_or("")
            .contains("削除しませんでした"));
        assert_eq!(
            app.tree()
                .unwrap()
                .node(app.tree().unwrap().root)
                .file_count,
            1
        );
    }

    #[test]
    fn delete_refuses_replaced_file_before_confirmation() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim.txt");
        std::fs::write(&victim, b"old").unwrap();
        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "victim.txt");

        let replacement = dir.path().join("replacement.txt");
        std::fs::write(&replacement, b"new").unwrap();
        std::fs::remove_file(&victim).unwrap();
        std::fs::rename(&replacement, &victim).unwrap();

        app.begin_delete();
        assert!(app.delete_target.is_none());
        assert!(app
            .message
            .as_deref()
            .unwrap_or("")
            .contains("置き換わっています"));
        assert_eq!(std::fs::read(&victim).unwrap(), b"new");
    }

    #[test]
    fn delete_refuses_replacement_after_confirmation() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim.txt");
        std::fs::write(&victim, b"old").unwrap();
        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "victim.txt");

        app.begin_delete();
        assert!(app.delete_target.is_some());

        let replacement = dir.path().join("replacement.txt");
        std::fs::write(&replacement, b"new").unwrap();
        std::fs::remove_file(&victim).unwrap();
        std::fs::rename(&replacement, &victim).unwrap();

        app.perform_delete();
        assert!(app.delete_target.is_none());
        assert!(app
            .message
            .as_deref()
            .unwrap_or("")
            .contains("置き換わっています"));
        assert_eq!(std::fs::read(&victim).unwrap(), b"new");
        assert_eq!(
            app.tree()
                .unwrap()
                .node(app.tree().unwrap().root)
                .file_count,
            1
        );
    }

    #[cfg(unix)]
    #[test]
    fn non_empty_directory_without_recursive_flag_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        std::fs::create_dir_all(&victim).unwrap();
        let child = victim.join("keep");
        std::fs::write(&child, b"x").unwrap();
        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "victim");

        app.begin_delete();

        assert_eq!(app.mode, Mode::Normal);
        assert!(app.delete_target.is_none());
        assert!(victim.exists());
        assert!(child.exists());
        assert!(app
            .message
            .as_deref()
            .unwrap_or("")
            .contains("--allow-recursive-delete"));
        assert!(app
            .tree()
            .unwrap()
            .children(app.tree().unwrap().root)
            .iter()
            .any(|&i| app.tree().unwrap().name(i).to_string_lossy() == "victim"));
    }

    #[cfg(unix)]
    #[test]
    fn tui_symlink_delete_keeps_target() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target.txt");
        std::fs::write(&target, b"keep").unwrap();
        let link = dir.path().join("link");
        symlink(&target, &link).unwrap();
        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "link");

        app.begin_delete();
        assert!(app.delete_target.is_some());
        app.perform_delete();

        assert!(target.exists());
        assert!(!link.exists());
        assert_eq!(
            app.tree()
                .unwrap()
                .node(app.tree().unwrap().root)
                .file_count,
            1
        );
    }

    #[test]
    fn delete_key_is_ignored_without_option() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victim.txt");
        std::fs::write(&file, b"x").unwrap();
        let mut app = test_app_at(dir.path(), false);
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "victim.txt");

        app.on_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        assert_eq!(app.mode, Mode::Normal);
        assert!(app.delete_target.is_none());
        assert!(file.exists());
        assert!(app
            .message
            .as_deref()
            .unwrap_or("")
            .contains("--allow-delete"));
    }

    #[test]
    fn delete_file_after_confirmation() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victim.txt");
        std::fs::write(&file, b"hello").unwrap();
        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "victim.txt");

        app.on_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        assert_eq!(app.mode, Mode::ConfirmDelete);
        assert_eq!(
            app.delete_target.as_ref().map(|t| t.path.clone()),
            Some(file.clone())
        );
        app.on_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));

        assert!(!file.exists());
        assert_eq!(app.mode, Mode::Normal);
        assert!(app.delete_target.is_none());
        assert!(app.listing.is_empty());
        assert!(app
            .message
            .as_deref()
            .unwrap_or("")
            .contains("削除しました"));
        assert_eq!(app.tree().unwrap().node(0).file_count, 0);
        assert_eq!(app.tree().unwrap().node(0).total_alloc, 0);
    }

    #[test]
    fn deleting_shared_node_requests_rescan() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victim.txt");
        std::fs::write(&file, b"hello").unwrap();
        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "victim.txt");
        let node = app.listing[app.sel];
        app.outcome.as_mut().unwrap().tree.shared_nodes.push(node);

        app.on_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));

        assert!(!file.exists());
        assert!(app.take_rescan_request());
        assert_eq!(app.mode, Mode::Normal);
        assert!(app.delete_target.is_none());
    }

    #[test]
    fn deleting_non_shared_file_with_shared_once_requests_rescan() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victim.txt");
        std::fs::write(&file, b"hello").unwrap();
        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "victim.txt");
        let node = app.listing[app.sel];
        {
            let out = app.outcome.as_mut().unwrap();
            out.tree.shared_nodes.clear();
            out.tree.shared_once = Some(vec![0; out.tree.nodes.len()]);
            assert!(!out.tree.shared_nodes.contains(&node));
        }

        app.on_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));

        assert!(!file.exists());
        assert!(app.take_rescan_request());
        assert_eq!(app.mode, Mode::Normal);
    }

    #[test]
    fn delete_directory_requires_yes_input() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        std::fs::create_dir(&victim).unwrap();
        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "victim");

        app.on_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        assert_eq!(app.mode, Mode::ConfirmDelete);
        app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.mode, Mode::ConfirmDelete);
        assert!(app
            .delete_target
            .as_ref()
            .and_then(|t| t.error.as_deref())
            .unwrap_or("")
            .contains("yes"));
        assert!(victim.exists());

        for c in ['y', 'e', 's'] {
            app.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        }
        app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

        assert!(!victim.exists());
        assert_eq!(app.mode, Mode::Normal);
        assert!(app.listing.is_empty());
    }

    #[test]
    fn recursive_delete_confirmation_requests_worker_after_delete() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        std::fs::create_dir(&victim).unwrap();
        std::fs::write(victim.join("keep"), b"x").unwrap();
        let mut app = test_app_at(dir.path(), true);
        app.set_recursive_delete(true, RecursiveDeleteOptions::default());
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "victim");

        app.on_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        assert_eq!(app.mode, Mode::ConfirmDelete);
        assert!(app
            .delete_target
            .as_ref()
            .and_then(|t| t.recursive.as_ref())
            .is_some());

        app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app
            .delete_target
            .as_ref()
            .and_then(|t| t.error.as_deref())
            .unwrap_or("")
            .contains("delete"));
        assert!(victim.exists());

        for c in ['d', 'e', 'l', 'e', 't', 'e'] {
            app.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        }
        app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

        assert!(victim.exists());
        assert_eq!(app.mode, Mode::Normal);
        assert!(app.deleting);
        assert_eq!(app.take_recursive_delete_request(), Some(victim));
        assert!(app
            .message
            .as_deref()
            .unwrap_or("")
            .contains("再帰削除を開始"));
    }

    #[test]
    fn recursive_delete_rechecks_target_before_worker() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        std::fs::create_dir(&victim).unwrap();
        std::fs::write(victim.join("keep"), b"x").unwrap();
        let mut app = test_app_at(dir.path(), true);
        app.set_recursive_delete(true, RecursiveDeleteOptions::default());
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "victim");

        app.begin_delete();
        assert!(app.delete_target.is_some());
        // 確認画面を開いた後に対象をファイルへ置き換える。
        recursive_delete::remove_tree(&victim).unwrap();
        std::fs::write(&victim, b"replacement").unwrap();

        app.perform_delete();

        assert!(app.take_recursive_delete_request().is_none());
        assert!(!app.deleting);
        assert_eq!(app.mode, Mode::Normal);
        assert!(app
            .message
            .as_deref()
            .unwrap_or("")
            .contains("削除しませんでした"));
        assert_eq!(std::fs::read(&victim).unwrap(), b"replacement");
    }

    #[test]
    fn recursive_delete_ignores_keys_while_deleting() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        std::fs::create_dir(&victim).unwrap();
        std::fs::write(victim.join("keep"), b"x").unwrap();
        let mut app = test_app_at(dir.path(), true);
        app.set_recursive_delete(true, RecursiveDeleteOptions::default());
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "victim");

        app.begin_delete();
        app.perform_delete();
        assert!(app.deleting);

        app.on_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

        assert!(app.deleting);
        assert!(!app.quit);
        assert_eq!(app.mode, Mode::Normal);
    }

    #[test]
    fn auto_rescan_ignores_quit_key() {
        let mut app = test_app();
        app.scanning = true;
        app.post_delete_rescan = true;

        app.on_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE));

        assert!(app.scanning);
        assert!(app.post_delete_rescan);
        assert!(!app.quit);
    }

    #[test]
    fn recursive_delete_unknown_state_is_reported() {
        let mut app = test_app();
        app.deleting_path = Some(PathBuf::from("/tmp/victim"));
        app.finish_recursive_delete(RecursiveDeleteOutcome::Unknown("failed".into()));

        assert!(app.message.as_deref().unwrap_or("").contains("最終状態"));
    }

    #[test]
    fn rescan_success_shows_pending_delete_message() {
        let mut app = test_app();
        app.finish_recursive_delete(RecursiveDeleteOutcome::Done);
        app.begin_rescan(Arc::new(Progress::new()), Arc::new(Control::new()));
        assert!(app.tree().is_none());
        finish_scan(&mut app);

        assert!(!app.scanning);
        assert!(!app.post_delete_rescan);
        assert!(app
            .message
            .as_deref()
            .unwrap_or("")
            .contains("再帰削除しました"));
    }

    #[test]
    fn rescan_failure_only_for_root_enumeration_errors() {
        let root = PathBuf::from("/tmp/root");
        let outcome_with_error = |path: &str| {
            let mut tree = Tree::with_root(root.as_os_str(), 0);
            tree.aggregate();
            ScanOutcome {
                tree,
                errors: vec![crate::scan::engine::ScanError {
                    path: path.into(),
                    kind: crate::scan::engine::ScanErrorKind::ReadDirFailed {
                        source: crate::oserror::OsError::new(None, "failed"),
                    },
                }],
                hardlink_groups: Default::default(),
                truncated: false,
                cancelled: false,
                entries: 0,
                dirs: 1,
                error_count: 1,
                bytes_alloc: 0,
                bytes_logical: 0,
                elapsed: Duration::from_millis(1),
                root: root.clone(),
            }
        };

        assert!(rescan_failure_detail(Locale::Ja, &outcome_with_error("/tmp/root")).is_some());
        assert!(
            rescan_failure_detail(Locale::Ja, &outcome_with_error("/tmp/root/child")).is_none()
        );
    }

    #[test]
    fn rescan_failure_clears_tree_and_keeps_delete_message() {
        let mut app = test_app();
        app.finish_recursive_delete(RecursiveDeleteOutcome::Done);
        app.begin_rescan(Arc::new(Progress::new()), Arc::new(Control::new()));

        let mut tree = Tree::with_root(OsStr::new("/tmp"), 0);
        tree.aggregate();
        app.finish(ScanOutcome {
            tree,
            errors: vec![crate::scan::engine::ScanError {
                path: "<internal>".into(),
                kind: crate::scan::engine::ScanErrorKind::WorkerPanicked,
            }],
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: 0,
            dirs: 1,
            error_count: 1,
            bytes_alloc: 0,
            bytes_logical: 0,
            elapsed: Duration::from_millis(1),
            root: PathBuf::from("/tmp"),
        });

        assert!(!app.scanning);
        assert!(!app.post_delete_rescan);
        assert!(app.tree().is_none());
        let message = app.message.as_deref().unwrap_or("");
        assert!(message.contains("再帰削除しました"), "{message}");
        assert!(message.contains("再スキャンに失敗"), "{message}");
    }

    #[test]
    fn unrelated_scan_error_does_not_force_recursive_mode_for_empty_dir() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        std::fs::create_dir(&victim).unwrap();
        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());
        app.outcome.as_mut().unwrap().error_count = 1;
        select_name(&mut app, "victim");

        app.begin_delete();

        assert_eq!(app.mode, Mode::ConfirmDelete);
        let target = app.delete_target.as_ref().unwrap();
        assert!(target.recursive.is_none());
        assert_eq!(target.kind, NodeKind::Dir);
    }

    #[test]
    fn cancel_delete_keeps_everything() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victim.txt");
        std::fs::write(&file, b"x").unwrap();
        let mut app = test_app_at(dir.path(), true);
        finish_real_scan(&mut app, dir.path());
        select_name(&mut app, "victim.txt");

        app.on_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.mode, Mode::Normal);
        assert!(app.delete_target.is_none());
        assert!(file.exists());
        assert_eq!(app.listing.len(), 1);
        assert!(app.message.as_deref().unwrap_or("").contains("キャンセル"));
    }

    #[test]
    fn writes_every_export_format() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app();
        finish_scan(&mut app);

        for (i, format) in EXPORT_FORMATS.iter().enumerate() {
            let path = dir.path().join(format!("out-{i}.{}", format.extension()));
            let req = ExportRequest {
                format: *format,
                top: format.default_top(),
                depth: format.default_depth(),
                path: path.clone(),
            };
            app.write_export(&req)
                .unwrap_or_else(|e| panic!("{format:?} の出力に失敗: {e}"));
            let data = std::fs::read_to_string(&path).unwrap_or_else(|e| {
                panic!("{format:?} の出力を読めません: {e}");
            });
            assert!(!data.is_empty(), "{format:?}");
            match format {
                OutputFormat::Html => assert!(data.starts_with("<!DOCTYPE html>")),
                OutputFormat::Json => assert!(data.starts_with('{')),
                OutputFormat::Csv => assert!(data.starts_with("path,")),
                OutputFormat::Markdown => assert!(data.starts_with('#')),
                _ => {}
            }
        }
    }

    #[test]
    fn refuses_to_overwrite_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("existing.json");
        std::fs::write(&path, b"keep").unwrap();

        let mut app = test_app();
        finish_scan(&mut app);
        let err = app
            .write_export(&ExportRequest {
                format: OutputFormat::Json,
                top: 0,
                depth: 0,
                path: path.clone(),
            })
            .unwrap_err();

        assert!(err.contains("既に存在します"), "{err}");
        assert_eq!(std::fs::read(&path).unwrap(), b"keep");
    }

    #[test]
    fn unique_export_path_avoids_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("dskr-20260101-000000.json");
        std::fs::write(&base, b"x").unwrap();

        let path = unique_export_path(
            dir.path(),
            "20260101-000000",
            OutputFormat::Json,
            Locale::Ja,
        )
        .unwrap();
        assert_eq!(
            path.file_name().and_then(|s| s.to_str()),
            Some("dskr-20260101-000000-1.json")
        );
    }

    #[test]
    fn export_form_applies_defaults_and_skips_disabled_fields() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut app = test_app();
        finish_scan(&mut app);
        app.on_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
        assert_eq!(app.mode, Mode::ExportForm);
        assert_eq!(app.export_focus, ExportFocus::Format);
        // 既定は JSON で top/depth は無効。
        assert_eq!(app.export_top, "0");
        assert_eq!(app.export_depth, "0");
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Save);
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Format);

        // JSON → Markdown で既定値が入る。
        app.on_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        assert_eq!(app.current_export_format(), OutputFormat::Markdown);
        assert_eq!(app.export_top, "10");
        assert_eq!(app.export_depth, "2");

        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Top);
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Depth);
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Save);
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Format);
        app.on_key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
        assert_eq!(app.export_focus, ExportFocus::Save);

        // Markdown → JSON では top/depth がスキップされる。
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Format);
        app.on_key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
        assert_eq!(app.current_export_format(), OutputFormat::Json);
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Save);
    }

    #[test]
    fn export_form_up_down_moves_focus() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut app = test_app();
        finish_scan(&mut app);
        app.on_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));

        // JSON では Format と Save だけ。
        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Save);
        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Format);
        app.on_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Save);

        // Markdown では Format → Top → Depth → Save。
        app.on_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Format);
        app.on_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        assert_eq!(app.current_export_format(), OutputFormat::Markdown);
        let top = app.export_top.clone();
        let depth = app.export_depth.clone();

        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Top);
        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Depth);
        app.on_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Top);
        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Save);
        app.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Format);
        app.on_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Save);

        // 上下移動では値が変わらない。
        assert_eq!(app.export_top, top);
        assert_eq!(app.export_depth, depth);

        // j/k も上下移動の別名。
        app.on_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Format);
        app.on_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Save);
    }

    #[test]
    fn export_form_edits_numbers_and_validates() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut app = test_app();
        finish_scan(&mut app);
        app.on_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.export_top, "10");

        app.on_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(app.export_top, "1");
        app.on_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(app.export_top, "");
        app.on_key(KeyEvent::new(KeyCode::Char('5'), KeyModifiers::NONE));
        assert_eq!(app.export_top, "5");
        app.on_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        assert_eq!(app.export_top, "6");
        app.on_key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
        assert_eq!(app.export_top, "5");

        // 空欄のまま保存しようとするとエラーになり、フォームに留まる。
        app.on_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Save);
        app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.mode, Mode::ExportForm);
        assert!(app.export_error.as_deref().unwrap_or("").contains("件数"));
    }

    #[test]
    fn export_form_saves_with_custom_values() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app();
        finish_scan(&mut app);
        app.on_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
        app.export_dir = dir.path().to_path_buf();
        app.on_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE)); // Markdown
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        app.export_top = "1".to_string();
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        app.export_depth = "1".to_string();
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Save);
        app.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

        assert_eq!(app.mode, Mode::Normal);
        assert!(app
            .message
            .as_deref()
            .unwrap_or("")
            .contains("保存しました"));

        let md = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .find(|p| p.extension().and_then(|s| s.to_str()) == Some("md"))
            .expect("markdown 出力");
        let data = std::fs::read_to_string(md).unwrap();
        // depth=1 ではツリーに sub/ の下の a.bin は出ない (上位一覧には出る)。
        assert!(data.contains("フォルダ構成 (深さ 1)"), "{data}");
        let tree = &data[data.find("<pre>").expect("<pre>")..];
        assert!(!tree.contains("a.bin"), "{tree}");
    }
}
