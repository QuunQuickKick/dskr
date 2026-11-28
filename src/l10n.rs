//! ドメイン型から人間向けメッセージへの表示変換 (L1.5-D)。
//!
//! - 判定ロジック (走査・削除) は Locale を知らない。このモジュールだけが
//!   Locale を受け取る。
//! - TUI / text / Markdown / HTML で使う。JSON / CSV の生成には使わない
//!   (B-02 B案により、JSON は `path` + `code` のみ)。
//! - `Locale::Ja` は正本の文言 (`DeleteError::message()` 等) に委譲するため、
//!   既存の日本語表示と一致する。`Locale::En` は日本語の意味を弱めない範囲で
//!   翻訳する。
//! - OS の生メッセージ (`OsError::message()`) は OS の言語に依存するため、
//!   翻訳単位として扱わず、どの Locale でも補足情報としてそのまま添える。
//! - まだ型付きになっていない実行時エラー (`StartupError::Runtime`) の
//!   detail は正本 (日本語) のまま表示する。L2-A / L3-B で型付けを検討する。
//!   ただし出力 (ファイル書き出し) のエラーは `StartupError::Output` として
//!   型付き化済み。

use std::path::Path;

use crate::delete::{DeleteError, DeleteReason, DeleteState, DeleteStatusDetail};
use crate::format::human_count;
use crate::locale::Locale;
use crate::scan::engine::ScanErrorKind;
use crate::scan::platform::PriorityWarning;
use crate::startup::{PathError, RootError, SortError, StartupError, StartupWarning};

/// `DeleteReason` のメッセージ。
pub fn delete_reason_message(locale: Locale, reason: &DeleteReason) -> String {
    match locale {
        Locale::Ja => reason.message(),
        Locale::En => en_delete_reason(reason),
    }
}

/// 削除結果のメッセージ (状態の接頭辞 + 対象パス + 理由)。
///
/// TUI の削除結果表示 (L3-B) で使う形式。`app.rs` の表示と同じ構成で、
/// Locale に応じた接頭辞と理由を生成する。
pub fn delete_error_message(locale: Locale, path: &Path, error: &DeleteError) -> String {
    let reason = delete_reason_message(locale, error.reason());
    let target = path.display();
    match error.state() {
        DeleteState::Refused => match locale {
            Locale::Ja => format!("削除しませんでした: {target}: {reason}"),
            Locale::En => format!("Not deleted: {target}: {reason}"),
        },
        DeleteState::Failed => match locale {
            Locale::Ja => format!("削除に失敗しました (削除されていません): {target}: {reason}"),
            Locale::En => {
                format!("Deletion failed (the item was not deleted): {target}: {reason}")
            }
        },
        DeleteState::Partial => match locale {
            Locale::Ja => format!("一部のみ削除されました。再走査してください: {target}: {reason}"),
            Locale::En => format!("Only part was deleted. Rescan: {target}: {reason}"),
        },
        DeleteState::Unknown => match locale {
            Locale::Ja => {
                format!("削除の最終状態を確認できません。再走査してください: {target}: {reason}")
            }
            Locale::En => {
                format!(
                    "The final state of the deletion cannot be confirmed. Rescan: {target}: {reason}"
                )
            }
        },
    }
}

/// `ScanErrorKind` のメッセージ。
pub fn scan_error_message(locale: Locale, kind: &ScanErrorKind) -> String {
    match locale {
        Locale::Ja => kind.message(),
        Locale::En => en_scan_error(kind),
    }
}

/// `PathError` のメッセージ。
pub fn path_error_message(locale: Locale, error: &PathError) -> String {
    match locale {
        Locale::Ja => error.message(),
        Locale::En => en_path_error(error),
    }
}

/// `RootError` のメッセージ。
pub fn root_error_message(locale: Locale, error: &RootError) -> String {
    match locale {
        Locale::Ja => error.message().to_string(),
        Locale::En => en_root_error(error).to_string(),
    }
}

/// `SortError` のメッセージ。
pub fn sort_error_message(locale: Locale, error: &SortError) -> String {
    match locale {
        Locale::Ja => error.message(),
        Locale::En => en_sort_error(error),
    }
}

/// `StartupError` のメッセージ。
pub fn startup_error_message(locale: Locale, error: &StartupError) -> String {
    match locale {
        Locale::Ja => error.message(),
        Locale::En => en_startup_error(error),
    }
}

/// `StartupWarning` のメッセージ。
pub fn startup_warning_message(locale: Locale, warning: &StartupWarning) -> String {
    match locale {
        Locale::Ja => warning.message(),
        Locale::En => en_startup_warning(warning),
    }
}

/// `PriorityWarning` のメッセージ。
pub fn priority_warning_message(locale: Locale, warning: &PriorityWarning) -> String {
    match locale {
        Locale::Ja => warning.message().to_string(),
        Locale::En => en_priority_warning(warning).to_string(),
    }
}

fn en_delete_reason(reason: &DeleteReason) -> String {
    match reason {
        DeleteReason::ThroughLink => {
            "Items reached through a link cannot be deleted (open the link target directly)".into()
        }
        DeleteReason::NotFound { path } => format!("Target does not exist: {path}"),
        DeleteReason::StatFailed { source } => {
            format!("Cannot inspect the target: {}", source.message())
        }
        DeleteReason::ScanFileIdMissing => {
            "The file identity was not captured during the scan (including network filesystems); deletion was aborted"
                .into()
        }
        DeleteReason::FileIdUnavailable => {
            "The file identity of the target cannot be obtained; deletion was aborted".into()
        }
        DeleteReason::Replaced => {
            "The target has been replaced since the scan (deletion was aborted)".into()
        }
        DeleteReason::BecameLink => {
            "The target has become a link (deletion was aborted)".into()
        }
        DeleteReason::BecameNotLink => {
            "The target is no longer a link (deletion was aborted)".into()
        }
        DeleteReason::ProtectedPath { mode, path } => {
            format!("This is a protected path ({mode}): {}", path.display())
        }
        DeleteReason::ProtectedHomeRoot { path } => {
            format!("The home directory itself cannot be deleted: {}", path.display())
        }
        DeleteReason::ProtectedLinkParentUnknown => {
            "Cannot determine the parent directory of the link".into()
        }
        DeleteReason::ProtectedLinkNameUnknown => "Cannot determine the name of the link".into(),
        DeleteReason::ProtectedLinkParentFailed { source } => {
            format!(
                "Cannot inspect the parent directory of the link: {}",
                source.message()
            )
        }
        DeleteReason::ProtectedStatFailed { source } => {
            format!("Cannot check whether the path is protected: {}", source.message())
        }
        DeleteReason::ProtectedAbsoluteFailed { source } => {
            format!("Cannot make the path absolute: {}", source.message())
        }
        DeleteReason::ProtectedNormalizeFailed => "Cannot normalize the path".into(),
        DeleteReason::KindNotDir => "The target is no longer a directory".into(),
        DeleteReason::KindNotFile => {
            "The target has become a directory (deletion was aborted)".into()
        }
        DeleteReason::KindNotSpecial => {
            "The target's kind has changed (deletion was aborted)".into()
        }
        DeleteReason::ReparseInDirPath => {
            "Links / reparse points cannot be deleted through the normal directory deletion path"
                .into()
        }
        DeleteReason::NotEmpty => {
            "The folder is not empty; it was not deleted (it may contain items that are not shown)"
                .into()
        }
        DeleteReason::MountBusy => {
            "The folder is a mount point or in use; it was not deleted".into()
        }
        DeleteReason::AlreadyGone { source } => format!(
            "The target already does not exist; another process may have deleted it: {}",
            source.message()
        ),
        DeleteReason::RemoveFailed { source } => {
            format!("Deletion failed: {}", source.message())
        }
        DeleteReason::HandleUnavailable { source } => format!(
            "Cannot obtain a handle for deletion; deletion was aborted: {}",
            source.message()
        ),
        DeleteReason::HandleInfoUnavailable { source } => format!(
            "Cannot obtain file information for the target; deletion was aborted: {}",
            source.message()
        ),
        DeleteReason::FsNameUnavailable { source } => format!(
            "Cannot determine the filesystem; deletion was aborted: {}",
            source.message()
        ),
        DeleteReason::ReparsePoint => {
            "The target is a link / reparse point; deletion was aborted".into()
        }
        DeleteReason::ReadOnly => {
            "Read-only files cannot be deleted (attributes are not changed)".into()
        }
        DeleteReason::HardLinked { links } => {
            format!("The file has {links} hard links; deletion was aborted")
        }
        DeleteReason::UnsupportedFs { fs } => {
            format!("Deletion is not supported on non-NTFS filesystems: {fs}")
        }
        DeleteReason::DispositionFailed { source, close } => {
            let mut message =
                format!("The delete request failed: {}", source.message());
            if let Some(close) = close {
                message.push_str(&format!(
                    " / Releasing the handle also failed: {}",
                    close.message()
                ));
            }
            message
        }
        DeleteReason::CloseFailed { source } => format!(
            "The delete request succeeded but releasing the handle failed; the file state cannot be confirmed: {}",
            source.message()
        ),
        DeleteReason::StatusCheckFailed { source } => format!(
            "The delete request succeeded but the state of the target path cannot be confirmed: {}",
            source.message()
        ),
        DeleteReason::DeleteStatusUnknown { detail } => format!(
            "The delete request succeeded but the final state cannot be confirmed: {}",
            en_status_detail(*detail)
        ),
        DeleteReason::LinkHandleUnavailable { source } => format!(
            "Cannot obtain a handle for deleting the link; deletion was aborted: {}",
            source.message()
        ),
        DeleteReason::LinkInfoUnavailable { source } => format!(
            "Cannot obtain file information for the link; deletion was aborted: {}",
            source.message()
        ),
        DeleteReason::LinkTagUnavailable { source } => format!(
            "Cannot obtain reparse information for the link; deletion was aborted: {}",
            source.message()
        ),
        DeleteReason::NotReparsePoint => {
            "The target is not a link / reparse point; deletion was aborted".into()
        }
        DeleteReason::LinkDirectoryMismatch => {
            "The link's DIRECTORY attribute does not match; deletion was aborted".into()
        }
        DeleteReason::LinkKindMismatch => {
            "The DIRECTORY attribute does not match the kind recorded during the scan; deletion was aborted"
                .into()
        }
        DeleteReason::LinkReadOnly => {
            "Read-only links cannot be deleted (attributes are not changed)".into()
        }
        DeleteReason::LinkHardLinked { links } => {
            format!("Links with {links} hard links cannot be deleted")
        }
        DeleteReason::LinkUnsupportedFs { fs } => {
            format!("Links on non-NTFS filesystems cannot be deleted: {fs}")
        }
        DeleteReason::JunctionNotDirectory => {
            "The junction does not have the DIRECTORY attribute; deletion was aborted".into()
        }
        DeleteReason::UnknownReparseTag { tag } => format!(
            "An unsupported reparse point (tag {tag:#010x}) was found; deletion was aborted"
        ),
        DeleteReason::LinkDispositionFailed { source, close } => {
            let mut message = format!(
                "The delete request for the link failed: {}",
                source.message()
            );
            if let Some(close) = close {
                message.push_str(&format!(
                    " / Releasing the handle also failed: {}",
                    close.message()
                ));
            }
            message
        }
        DeleteReason::LinkCloseFailed { source } => format!(
            "The delete request for the link succeeded but releasing the handle failed; the link state cannot be confirmed: {}",
            source.message()
        ),
    }
}

fn en_status_detail(detail: DeleteStatusDetail) -> &'static str {
    match detail {
        DeleteStatusDetail::KindChanged => "The target's kind has changed",
        DeleteStatusDetail::SameFileId => {
            "The same FileId is still present (another handle may be open)"
        }
        DeleteStatusDetail::ReplacedFileId => "It has been replaced with a different FileId",
        DeleteStatusDetail::FileIdUnavailable => "The FileId cannot be obtained",
    }
}

fn en_scan_error(kind: &ScanErrorKind) -> String {
    match kind {
        ScanErrorKind::ReadDirFailed { source }
        | ScanErrorKind::FileTypeFailed { source }
        | ScanErrorKind::MetadataFailed { source }
        | ScanErrorKind::LinkTargetFailed { source } => source.message().to_string(),
        ScanErrorKind::ReaddirIterFailed { source } => {
            format!("Error while enumerating the directory: {}", source.message())
        }
        ScanErrorKind::AllocatedUnavailable => {
            "The allocated size could not be obtained; the apparent size is used instead".into()
        }
        ScanErrorKind::RootVolumeUnavailable => {
            "The volume of the root could not be obtained; the -x / --local-only boundary cannot be applied (only the root is scanned)"
                .into()
        }
        ScanErrorKind::WorkerSpawnFailed => "Worker threads could not be created".into(),
        ScanErrorKind::WorkerPanicked => {
            "Internal error: a scan worker terminated abnormally".into()
        }
    }
}

fn en_path_error(error: &PathError) -> String {
    match error {
        PathError::UncShareRequired => {
            "A UNC path requires a share name (e.g. \\\\server\\share)".into()
        }
        PathError::Unparsable => "The path format cannot be interpreted".into(),
        PathError::UncNotSupported => "UNC paths are only supported on Windows".into(),
        PathError::StatFailed { path, source } => {
            format!("Cannot inspect the path: {path} ({})", source.message())
        }
        PathError::NotADirectory { path } => format!("Please specify a directory: {path}"),
    }
}

fn en_root_error(error: &RootError) -> &'static str {
    match error {
        RootError::LocalOnlyNetworkPath => {
            "--local-only: network paths (UNC / network drives) are not scanned"
        }
        RootError::LocalOnlyNetworkFs => {
            "--local-only: paths on network filesystems are not scanned"
        }
    }
}

fn en_sort_error(error: &SortError) -> String {
    match error {
        SortError::UnknownKey { input } => {
            format!("Unknown sort key: {input} (size|name|count|mtime)")
        }
        SortError::UnknownDirection { input } => {
            format!("Unknown sort direction: {input} (asc|desc)")
        }
    }
}

fn en_startup_error(error: &StartupError) -> String {
    match error {
        StartupError::Path(error) => en_path_error(error),
        StartupError::Root(error) => en_root_error(error).to_string(),
        StartupError::Sort(error) => en_sort_error(error),
        StartupError::FormatAliasConflict { alias } => {
            format!("--format {alias} and --{alias} cannot be used together")
        }
        StartupError::AllowDeleteHeadless => {
            "--allow-delete can only be used in the TUI (it cannot be combined with --no-tui / --format etc.)"
                .into()
        }
        StartupError::MinSizeInvalid { input } => {
            format!("Invalid --min-size format: {input}")
        }
        StartupError::Output(error) => en_output_error(error),
        // 起動後の実行時エラーはまだ文言のまま。L2-A で型付けを検討する。
        StartupError::Runtime { detail } => detail.clone(),
    }
}

/// 警告の接頭辞。Locale に応じて `警告: ` / `warning: ` を返す。
pub fn warning_prefix(locale: Locale) -> &'static str {
    match locale {
        Locale::Ja => "警告: ",
        Locale::En => "warning: ",
    }
}

/// Ctrl-C による中止のメッセージ。
pub fn aborted_message(locale: Locale) -> &'static str {
    match locale {
        Locale::Ja => "中止されました",
        Locale::En => "aborted",
    }
}

/// 出力先ファイルへの書き出し完了の通知。
pub fn output_written(locale: Locale, path: &Path) -> String {
    match locale {
        Locale::Ja => format!("出力: {}", path.display()),
        Locale::En => format!("Wrote: {}", path.display()),
    }
}

/// 出力 (ファイル書き出し) のエラー。
pub fn output_error_message(locale: Locale, error: &crate::startup::OutputError) -> String {
    match locale {
        Locale::Ja => error.message(),
        Locale::En => en_output_error(error),
    }
}

fn en_output_error(error: &crate::startup::OutputError) -> String {
    match error {
        crate::startup::OutputError::OpenFailed { path, source } => format!(
            "Cannot open the output destination {}: {}",
            path,
            source.message()
        ),
        crate::startup::OutputError::WriteFailed { path, source } => {
            format!("Failed to write {}: {}", path, source.message())
        }
        crate::startup::OutputError::StdoutFailed { source } => {
            format!("Failed to write to stdout: {}", source.message())
        }
    }
}

fn en_startup_warning(warning: &StartupWarning) -> String {
    match warning {
        StartupWarning::NiceUnsupportedOnWindows => "--nice is not supported on Windows".into(),
        StartupWarning::SkipCloudPlaceholdersUnsupported => {
            "--skip-cloud-placeholders is only supported on Windows".into()
        }
        StartupWarning::FollowLinksDisabledByLocalOnly => {
            "--local-only: symbolic links are not followed".into()
        }
        StartupWarning::FollowLinksDisabledByOneFileSystem => {
            "-x: symbolic links are not followed".into()
        }
        StartupWarning::ThreadsClamped { max } => {
            format!("--threads is limited to at most {max}")
        }
        StartupWarning::MaxNodesClamped { max } => {
            format!("--max-nodes is limited to {max}")
        }
    }
}

fn en_priority_warning(warning: &PriorityWarning) -> &'static str {
    match warning {
        PriorityWarning::NiceApplyFailed => {
            "Could not apply the nice value (insufficient permissions)"
        }
        PriorityWarning::IoPriorityApplyFailed => "Could not apply the I/O priority (ioprio)",
        PriorityWarning::IoPriorityUnsupportedOnMacos => {
            "I/O priority control is not supported on macOS (only nice is applied)"
        }
        PriorityWarning::IoPriorityUnsupportedOnPlatform => {
            "I/O priority control is not supported on this platform"
        }
        PriorityWarning::LowerPriorityFailed => "Could not lower the process priority",
    }
}

/// レポート (text / Markdown / HTML) の共通文言。
///
/// 機械処理用の値 (`allocated` / `report` など) は含まない。表示のみに使う。
#[derive(Debug, Clone, Copy)]
pub struct ReportLabels {
    /// text レポートの見出し。
    pub title: &'static str,
    /// HTML の `<h1>`。
    pub h1: &'static str,
    pub target: &'static str,
    pub kind: &'static str,
    pub generated_at: &'static str,
    pub scan: &'static str,
    pub total: &'static str,
    pub files: &'static str,
    pub generated: &'static str,
    pub apparent_total: &'static str,
    pub entries_unit: &'static str,
    pub folders_unit: &'static str,
    pub seconds_unit: &'static str,
    pub threads_unit: &'static str,
    pub files_unit: &'static str,
    pub cancelled_note: &'static str,
    pub truncated_note: &'static str,
    pub incomplete_note: &'static str,
    pub none: &'static str,
    pub largest_folders: &'static str,
    pub largest_files: &'static str,
    pub summary: &'static str,
    pub item: &'static str,
    pub value: &'static str,
    pub file_count: &'static str,
    pub folder_count: &'static str,
    pub error_count: &'static str,
    pub skipped_folders: &'static str,
    pub ratio: &'static str,
    pub size: &'static str,
    pub path: &'static str,
    pub contents: &'static str,
}

/// Locale に応じたレポート文言を返す。
pub fn report_labels(locale: Locale) -> ReportLabels {
    match locale {
        Locale::Ja => ReportLabels {
            title: "dskr レポート",
            h1: "ディスク使用量レポート",
            target: "対象",
            kind: "種類",
            generated_at: "生成日時",
            scan: "走査",
            total: "合計",
            files: "ファイル",
            generated: "生成",
            apparent_total: "見かけのサイズ",
            entries_unit: "項目",
            folders_unit: "フォルダ",
            seconds_unit: "秒",
            threads_unit: "スレッド",
            files_unit: "ファイル",
            cancelled_note: "注意: 走査は中止されました (途中までの結果)",
            truncated_note: "注意: 深さ/件数の上限により一部が省略されています",
            incomplete_note: "注意: アクセスできない項目があります。合計は不完全です",
            none: "(なし)",
            largest_folders: "容量の大きいフォルダ",
            largest_files: "容量の大きいファイル",
            summary: "サマリー",
            item: "項目",
            value: "値",
            file_count: "ファイル数",
            folder_count: "フォルダ数",
            error_count: "エラー数",
            skipped_folders: "対象外フォルダ",
            ratio: "割合",
            size: "サイズ",
            path: "パス",
            contents: "内容",
        },
        Locale::En => ReportLabels {
            title: "dskr Report",
            h1: "dskr Disk Usage Report",
            target: "Target",
            kind: "Kind",
            generated_at: "Generated",
            scan: "Scan",
            total: "Total",
            files: "Files",
            generated: "Generated",
            apparent_total: "Apparent size",
            entries_unit: "entries",
            folders_unit: "folders",
            seconds_unit: "s",
            threads_unit: "threads",
            files_unit: "files",
            cancelled_note: "Note: the scan was cancelled (partial results)",
            truncated_note: "Note: some entries are omitted due to depth/count limits",
            incomplete_note: "Note: some items could not be accessed; the total is incomplete",
            none: "(none)",
            largest_folders: "Largest folders",
            largest_files: "Largest files",
            summary: "Summary",
            item: "Item",
            value: "Value",
            file_count: "Files",
            folder_count: "Folders",
            error_count: "Errors",
            skipped_folders: "Skipped folders",
            ratio: "Share",
            size: "Size",
            path: "Path",
            contents: "Details",
        },
    }
}

/// サイズの種類の表示名。機械処理用の値 (`allocated` / `logical`) とは別物。
pub fn metric_label(locale: Locale, metric_alloc: bool) -> &'static str {
    match locale {
        Locale::Ja => {
            if metric_alloc {
                "ディスク使用量"
            } else {
                "見かけのサイズ"
            }
        }
        Locale::En => {
            if metric_alloc {
                "Disk usage"
            } else {
                "Apparent size"
            }
        }
    }
}

/// ルート種別の表示名。`kind` は `RootKind::label()` の機械処理用の値。
///
/// JSON の `root_kind` は機械処理用の値のまま変更しない。
pub fn root_kind_display(locale: Locale, kind: &str) -> &str {
    match locale {
        Locale::Ja => match kind {
            "local" => "ローカル",
            "unc" => "ネットワーク (UNC)",
            "mapped_network" => "ネットワークドライブ",
            other => other,
        },
        Locale::En => match kind {
            "local" => "Local",
            "unc" => "Network (UNC)",
            "mapped_network" => "Network drive",
            other => other,
        },
    }
}

/// `-x` / `--local-only` による対象外フォルダの注意文。
pub fn blocked_note(locale: Locale, blocked: u64) -> String {
    match locale {
        Locale::Ja => format!(
            "注意: -x / --local-only により対象外のフォルダが {} 件あります (中身は集計されません)",
            human_count(blocked)
        ),
        Locale::En => format!(
            "Note: {} folder(s) were skipped by -x / --local-only (their contents are not counted)",
            human_count(blocked)
        ),
    }
}

/// エラー一覧の見出し (text)。全件に対する表示件数を添える。
pub fn text_errors_header(locale: Locale, total: u64, shown: usize) -> String {
    match locale {
        Locale::Ja => format!("エラー ({} 件中 {} 件を表示):", human_count(total), shown),
        Locale::En => format!("Errors (showing {} of {}):", shown, human_count(total)),
    }
}

/// エラー表示件数の説明 (Markdown / HTML)。文末の句点は含まない。
pub fn shown_note(locale: Locale, total: u64, shown: usize) -> String {
    match locale {
        Locale::Ja => format!(
            "全 {} 件のうち先頭 {} 件を表示しています",
            human_count(total),
            shown
        ),
        Locale::En => format!(
            "Showing the first {} of {} entries",
            shown,
            human_count(total)
        ),
    }
}

/// フォルダ構成 (ツリー) の summary 行。
pub fn folder_tree_summary(locale: Locale, depth: usize) -> String {
    match locale {
        Locale::Ja => format!("フォルダ構成 (深さ {depth})"),
        Locale::En => format!("Folder tree (depth {depth})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delete::OsError;

    /// 日本語 (ひらがな / カタカナ / CJK 漢字 / 全角記号・英数字) が含まれるか。
    fn has_japanese(text: &str) -> bool {
        text.chars().any(|c| {
            matches!(c as u32,
                0x3040..=0x30FF | 0x31F0..=0x31FF | 0x4E00..=0x9FFF | 0xFF01..=0xFF60
            )
        })
    }

    #[test]
    fn japanese_matches_canonical_messages() {
        // Locale::Ja は正本の文言に委譲する。判定不変の確認。
        let reason = DeleteReason::NotEmpty;
        assert_eq!(delete_reason_message(Locale::Ja, &reason), reason.message());

        let kind = ScanErrorKind::AllocatedUnavailable;
        assert_eq!(scan_error_message(Locale::Ja, &kind), kind.message());

        let warning = StartupWarning::ThreadsClamped { max: 256 };
        assert_eq!(
            startup_warning_message(Locale::Ja, &warning),
            warning.message()
        );

        let priority = PriorityWarning::NiceApplyFailed;
        assert_eq!(
            priority_warning_message(Locale::Ja, &priority),
            priority.message()
        );
    }

    #[test]
    fn delete_reason_messages_are_translated() {
        // 削除安全に関わる理由の代表例。en に日本語が混ざらないことを確認する。
        let cases = vec![
            (DeleteReason::ThroughLink, "through a link"),
            (DeleteReason::ScanFileIdMissing, "file identity"),
            (DeleteReason::Replaced, "replaced"),
            (DeleteReason::NotEmpty, "not empty"),
            (
                DeleteReason::ProtectedPath {
                    mode: "Exact",
                    path: std::path::PathBuf::from("/usr"),
                },
                "protected path",
            ),
            (DeleteReason::HardLinked { links: 2 }, "hard links"),
            (
                DeleteReason::UnsupportedFs { fs: "FAT32".into() },
                "non-NTFS",
            ),
            (DeleteReason::ReadOnly, "Read-only"),
            (DeleteReason::ReparseInDirPath, "reparse points"),
            (
                DeleteReason::DeleteStatusUnknown {
                    detail: DeleteStatusDetail::SameFileId,
                },
                "FileId",
            ),
        ];
        for (reason, needle) in cases {
            let message = delete_reason_message(Locale::En, &reason);
            assert!(
                message.contains(needle),
                "{reason:?}: {message} (expected to contain {needle:?})"
            );
            assert!(!has_japanese(&message), "{reason:?}: {message}");
            assert!(!message.is_empty());
        }
    }

    #[test]
    fn delete_error_message_distinguishes_states_in_english() {
        let path = std::path::Path::new("/tmp/victim");
        let refused = DeleteError::Refused(DeleteReason::ThroughLink);
        let message = delete_error_message(Locale::En, path, &refused);
        assert!(message.contains("Not deleted"), "{message}");
        assert!(message.contains("/tmp/victim"), "{message}");

        let unknown = DeleteError::Unknown(DeleteReason::ThroughLink);
        let message = delete_error_message(Locale::En, path, &unknown);
        assert!(message.contains("Rescan"), "{message}");
    }

    #[test]
    fn startup_messages_are_translated() {
        let error = StartupError::AllowDeleteHeadless;
        let message = startup_error_message(Locale::En, &error);
        assert!(message.contains("only be used in the TUI"), "{message}");
        assert!(!has_japanese(&message), "{message}");

        // 日本語版は既存文言と一致する。
        assert_eq!(startup_error_message(Locale::Ja, &error), error.message());

        let warning = StartupWarning::NiceUnsupportedOnWindows;
        assert_eq!(
            startup_warning_message(Locale::En, &warning),
            "--nice is not supported on Windows"
        );

        let priority = PriorityWarning::IoPriorityApplyFailed;
        let message = priority_warning_message(Locale::En, &priority);
        assert!(message.contains("ioprio"), "{message}");
    }

    #[test]
    fn scan_and_path_messages_are_translated() {
        let kind = ScanErrorKind::ReaddirIterFailed {
            source: OsError::new(None, "injected"),
        };
        let message = scan_error_message(Locale::En, &kind);
        assert!(message.contains("enumerating"), "{message}");
        assert!(message.contains("injected"), "{message}");

        let error = PathError::NotADirectory {
            path: "/tmp/file".into(),
        };
        let message = path_error_message(Locale::En, &error);
        assert!(message.contains("directory"), "{message}");

        let error = SortError::UnknownKey {
            input: "foo".into(),
        };
        let message = sort_error_message(Locale::En, &error);
        assert!(message.contains("sort key"), "{message}");

        let error = RootError::LocalOnlyNetworkPath;
        assert!(root_error_message(Locale::En, &error).contains("local-only"));
    }

    #[test]
    fn os_error_text_is_kept_as_supplement() {
        // OS の生メッセージはどの Locale でも補足としてそのまま使う (翻訳しない)。
        let reason = DeleteReason::RemoveFailed {
            source: OsError::new(Some(13), "Permission denied"),
        };
        for locale in [Locale::Ja, Locale::En] {
            let message = delete_reason_message(locale, &reason);
            assert!(
                message.contains("Permission denied"),
                "{locale:?}: {message}"
            );
        }
    }
}
