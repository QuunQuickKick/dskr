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
//!   detail は OS 由来の文字列であり、Locale に依存しない。
//!   ただし出力 (ファイル書き出し) のエラーは `StartupError::Output` として
//!   型付き化済み。
//! - TUI 向けの文章メッセージは、文の区切りを `\n` で表すことがある。
//!   描画側 (`ui::wrap_message`) が文ごとに改行し、1 文が表示幅を超える
//!   場合だけ幅に合わせて折り返す。非 TUI の 1 行出力では呼び出し側で
//!   改行を除去する。

use std::path::Path;

use crate::delete::{DeleteError, DeleteReason, DeleteState, DeleteStatusDetail};
use crate::format::human_count;
use crate::locale::Locale;
use crate::recursive_delete::{RecursiveDeleteBlock, RecursiveDeleteRisk};
use crate::scan::engine::ScanErrorKind;
use crate::scan::platform::PriorityWarning;
use crate::startup::{PathError, RootError, SortError, StartupError, StartupWarning};

/// `DeleteReason` のメッセージ。
pub fn delete_reason_message(locale: Locale, reason: &DeleteReason) -> String {
    match locale {
        Locale::Ja => match reason {
            // 正本の日本語は複数文を持つ場合がある。TUI の文境界のため、
            // 1 文目の終わりに改行を入れる (文言そのものは正本に従う)。
            DeleteReason::AlreadyGone { .. }
            | DeleteReason::CloseFailed { .. }
            | DeleteReason::LinkCloseFailed { .. } => reason.message().replacen('。', "。\n", 1),
            _ => reason.message(),
        },
        Locale::En => en_delete_reason(reason),
    }
}

/// 削除結果のメッセージ (状態の接頭辞 + 対象パス + 理由)。
///
/// TUI の削除結果表示で使う形式。`app.rs` の表示と同じ構成で、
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
        DeleteState::PendingDelete => match locale {
            Locale::Ja => {
                format!("削除は保留中です。\n再走査してください: {target}: {reason}")
            }
            Locale::En => {
                format!("Deletion is pending.\nRescan: {target}: {reason}")
            }
        },
        DeleteState::Partial => match locale {
            Locale::Ja => {
                format!("一部のみ削除されました。\n再走査してください: {target}: {reason}")
            }
            Locale::En => format!("Only part was deleted.\nRescan: {target}: {reason}"),
        },
        DeleteState::Unknown => match locale {
            Locale::Ja => {
                format!("削除の最終状態を確認できません。\n再走査してください: {target}: {reason}")
            }
            Locale::En => {
                format!(
                    "The final state of the deletion cannot be confirmed.\nRescan: {target}: {reason}"
                )
            }
        },
    }
}

/// 再帰削除のハード拒否理由。
pub fn recursive_delete_block_message(locale: Locale, block: &RecursiveDeleteBlock) -> String {
    match (locale, block) {
        (Locale::Ja, RecursiveDeleteBlock::ElevatedUser) => {
            "root / 管理者権限では再帰削除できません".into()
        }
        (Locale::En, RecursiveDeleteBlock::ElevatedUser) => {
            "Recursive deletion is disabled for root / administrator".into()
        }
        (Locale::Ja, RecursiveDeleteBlock::ProtectedPath { path }) => {
            format!("保護パスのため再帰削除できません: {}", path.display())
        }
        (Locale::En, RecursiveDeleteBlock::ProtectedPath { path }) => {
            format!(
                "Recursive deletion is refused for a protected path: {}",
                path.display()
            )
        }
        (Locale::Ja, RecursiveDeleteBlock::ProtectedHomeRoot { path }) => {
            format!(
                "ホームディレクトリ本体のため再帰削除できません: {}",
                path.display()
            )
        }
        (Locale::En, RecursiveDeleteBlock::ProtectedHomeRoot { path }) => {
            format!(
                "Recursive deletion is refused for a home directory: {}",
                path.display()
            )
        }
        (Locale::Ja, RecursiveDeleteBlock::ProtectionUnavailable) => {
            "保護パスか確認できないため再帰削除できません".into()
        }
        (Locale::En, RecursiveDeleteBlock::ProtectionUnavailable) => {
            "Recursive deletion is refused because protection status cannot be verified".into()
        }
        (Locale::Ja, RecursiveDeleteBlock::SymlinkTarget) => {
            "削除ルートがシンボリックリンクのため再帰削除できません".into()
        }
        (Locale::En, RecursiveDeleteBlock::SymlinkTarget) => {
            "Recursive deletion is refused because the target is a symlink".into()
        }
        (Locale::Ja, RecursiveDeleteBlock::ReparseTarget) => {
            "削除ルートが reparse point のため再帰削除できません".into()
        }
        (Locale::En, RecursiveDeleteBlock::ReparseTarget) => {
            "Recursive deletion is refused because the target is a reparse point".into()
        }
        (Locale::Ja, RecursiveDeleteBlock::MountPointTarget) => {
            "削除ルートがマウントポイントのため再帰削除できません".into()
        }
        (Locale::En, RecursiveDeleteBlock::MountPointTarget) => {
            "Recursive deletion is refused because the target is a mount point".into()
        }
        (Locale::Ja, RecursiveDeleteBlock::ReadOnlyFilesystem) => {
            "削除ルートが読み取り専用ファイルシステムのため再帰削除できません".into()
        }
        (Locale::En, RecursiveDeleteBlock::ReadOnlyFilesystem) => {
            "Recursive deletion is refused because the target is on a read-only filesystem".into()
        }
        (Locale::Ja, RecursiveDeleteBlock::ScanRoot) => "走査ルート自体は再帰削除できません".into(),
        (Locale::En, RecursiveDeleteBlock::ScanRoot) => {
            "The scan root itself cannot be recursively deleted".into()
        }
        (Locale::Ja, RecursiveDeleteBlock::ThroughLink) => {
            "リンク経由で到達した項目は再帰削除できません".into()
        }
        (Locale::En, RecursiveDeleteBlock::ThroughLink) => {
            "An item reached through a link cannot be recursively deleted".into()
        }
        (Locale::Ja, RecursiveDeleteBlock::NotDirectory) => {
            "ディレクトリではないため再帰削除できません".into()
        }
        (Locale::En, RecursiveDeleteBlock::NotDirectory) => {
            "Recursive deletion requires a directory".into()
        }
        (Locale::Ja, RecursiveDeleteBlock::NotFound) => "対象が存在しません".into(),
        (Locale::En, RecursiveDeleteBlock::NotFound) => "The target does not exist".into(),
        (Locale::Ja, RecursiveDeleteBlock::MetadataUnavailable) => {
            "対象の状態を確認できないため再帰削除できません".into()
        }
        (Locale::En, RecursiveDeleteBlock::MetadataUnavailable) => {
            "Recursive deletion is refused because the target state cannot be checked".into()
        }
    }
}

/// 再帰削除の確認画面に表示するリスク。
pub fn recursive_delete_risk_message(locale: Locale, risk: RecursiveDeleteRisk) -> &'static str {
    match (locale, risk) {
        (Locale::Ja, RecursiveDeleteRisk::NetworkOrUnknown) => {
            "ネットワーク / Unknown の可能性があります。\nOS の I/O で停止することがあり、中止できません。"
        }
        (Locale::En, RecursiveDeleteRisk::NetworkOrUnknown) => {
            "The target may be on a network / Unknown filesystem.\nOS I/O may hang and cannot be cancelled."
        }
        (Locale::Ja, RecursiveDeleteRisk::FilteredScan) => {
            "フィルタ付きの走査です。\n非表示の項目も削除され、表示件数は実際より少ない可能性があります。"
        }
        (Locale::En, RecursiveDeleteRisk::FilteredScan) => {
            "This is a filtered scan.\nHidden/excluded items are also deleted, and displayed counts may be lower than the actual targets."
        }
        (Locale::Ja, RecursiveDeleteRisk::IncompleteScan) => {
            "走査が不完全です。\n件数と容量が実際と異なる可能性があります。"
        }
        (Locale::En, RecursiveDeleteRisk::IncompleteScan) => {
            "The scan is incomplete.\nCounts and sizes may be inaccurate."
        }
        (Locale::Ja, RecursiveDeleteRisk::UnixMountCross) => {
            "Unix ではマウント先の内容も削除され得ます。\nマウントポイントの削除に失敗しても、内部データは削除済みの可能性があります。"
        }
        (Locale::En, RecursiveDeleteRisk::UnixMountCross) => {
            "On Unix, contents of mounted filesystems may also be deleted.\nEven if removing the mount point fails, its contents may already be gone."
        }
        (Locale::Ja, RecursiveDeleteRisk::WindowsReparse) => {
            "現在の Windows 実装では reparse point のリンクだけが削除され、ターゲットは残ります。"
        }
        (Locale::En, RecursiveDeleteRisk::WindowsReparse) => {
            "In the current Windows implementation, only the reparse link is removed; the target remains."
        }
        (Locale::Ja, RecursiveDeleteRisk::WindowsNetworkReadOnly) => {
            "Windows のネットワーク共有では、読み取り専用ファイルが含まれると再帰削除に失敗し、内容が残る場合があります。\n属性は変更しません。"
        }
        (Locale::En, RecursiveDeleteRisk::WindowsNetworkReadOnly) => {
            "On Windows network shares, recursive deletion can fail and leave items behind when the tree contains read-only files.\nAttributes are not changed."
        }
        (Locale::Ja, RecursiveDeleteRisk::PartialDeletion) => {
            "一部削除の可能性があります。\n削除済みの項目は復元されません。"
        }
        (Locale::En, RecursiveDeleteRisk::PartialDeletion) => {
            "Partial deletion is possible.\nDeleted items are not restored."
        }
        (Locale::Ja, RecursiveDeleteRisk::TargetReplacement) => {
            "確認から実行までの間に対象が差し替わる可能性があります。"
        }
        (Locale::En, RecursiveDeleteRisk::TargetReplacement) => {
            "The target may be replaced between confirmation and deletion."
        }
        (Locale::Ja, RecursiveDeleteRisk::NoCancel) => {
            "削除は中止できません。\n停止した場合はプロセスを終了してください。\n強制終了後は reset / stty sane (Linux / macOS) または terminal の再起動 (Windows) で復旧してください。"
        }
        (Locale::En, RecursiveDeleteRisk::NoCancel) => {
            "Deletion cannot be cancelled.\nIf it hangs, terminate the process.\nAfter a forced termination, run reset / stty sane (Linux / macOS) or reopen the terminal (Windows)."
        }
        (Locale::Ja, RecursiveDeleteRisk::ElevationUnknown) => {
            "管理者権限かどうかを判定できません。\n管理者権限で実行している場合は、確認画面で中止してください。"
        }
        (Locale::En, RecursiveDeleteRisk::ElevationUnknown) => {
            "Administrator privileges could not be determined.\nIf you are running as an administrator, cancel at the confirmation screen."
        }
    }
}

/// Windows のネットワーク共有で再帰削除がアクセス拒否になったときの補足。
///
/// 読み取り専用ファイルが含まれる SMB 共有では再帰削除が失敗して内容が
/// 残ることがあるため、OS のエラー詳細に追記する。
pub fn recursive_delete_permission_hint(locale: Locale) -> &'static str {
    match locale {
        Locale::Ja => {
            "SMB 共有では、読み取り専用ファイルが含まれると再帰削除が失敗し、内容が残る場合があります。dskr は属性を変更しません。"
        }
        Locale::En => {
            "On SMB shares, recursive deletion can fail and leave items behind when the tree contains read-only files. dskr does not change attributes."
        }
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
        DeleteReason::NetworkDeleteDisabled => {
            "Network deletion is disabled (on Windows, network shares can be enabled with --allow-network-delete)"
                .into()
        }
        DeleteReason::NetworkLinkUnsupported => {
            "Deleting links / reparse points on network shares is not supported".into()
        }
        DeleteReason::CapabilityUnavailable => {
            "Deletion capability cannot be verified in this environment; deletion was aborted"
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
        DeleteReason::ParentIdentityMissing => {
            "The parent directory identity was not captured; deletion was aborted".into()
        }
        DeleteReason::ParentIdentityMismatch => {
            "The parent directory has been replaced since the scan (deletion was aborted)".into()
        }
        DeleteReason::ParentHandleUnavailable { source } => format!(
            "Cannot obtain a handle for the parent directory; deletion was aborted: {}",
            source.message()
        ),
        DeleteReason::ParentInfoUnavailable { source } => format!(
            "Cannot obtain information for the parent directory; deletion was aborted: {}",
            source.message()
        ),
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
        DeleteReason::ReadOnlyFilesystem => {
            "The target is on a read-only filesystem; it was not deleted".into()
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
            format!("Deletion is not supported on this filesystem: {fs}")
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
            format!("Links on this filesystem cannot be deleted: {fs}")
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
        DeleteStatusDetail::PendingDelete => {
            "The deletion is pending, or another handle may be open"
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
        StartupError::SharedBlocksUnavailable => {
            "Could not publish shared-block values for --metric shared-once".into()
        }
        StartupError::Output(error) => en_output_error(error),
        // 起動後の実行時エラーは detail (OS 由来の文字列) をそのまま表示する。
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

/// 設定ファイルのエラーメッセージ。日本語は `ConfigError::message` が正本。
pub fn config_error_message(locale: Locale, error: &crate::config::ConfigError) -> String {
    match locale {
        Locale::Ja => error.message(),
        Locale::En => en_config_error(error),
    }
}

fn en_config_error(error: &crate::config::ConfigError) -> String {
    use crate::config::ConfigErrorKind;
    let location = match error.line {
        Some(line) => format!("{}:{}", error.path.display(), line),
        None => error.path.display().to_string(),
    };
    match &error.kind {
        ConfigErrorKind::ReadFailed(source) => format!(
            "Cannot read config file {}: {}",
            error.path.display(),
            source.message()
        ),
        ConfigErrorKind::InvalidLine => format!("Invalid config syntax at {location}"),
        ConfigErrorKind::InvalidSection { value } => {
            format!("Invalid config section at {location} ({value})")
        }
        ConfigErrorKind::InvalidPath { value } => {
            format!("Config path is not absolute at {location} ({value})")
        }
        ConfigErrorKind::DuplicateSection { path } => {
            format!("Duplicate config path section at {location} ({path})")
        }
        ConfigErrorKind::MissingValue { key } => {
            format!("Missing config value at {location} ({key})")
        }
        ConfigErrorKind::UnknownKey { key } => {
            format!("Unknown config key at {location} ({key})")
        }
        ConfigErrorKind::UnsupportedSafetyKey { key } => {
            format!("Safety option cannot be set in a config file at {location} ({key})")
        }
        ConfigErrorKind::DuplicateKey { key } => {
            format!("Duplicate config key at {location} ({key})")
        }
        ConfigErrorKind::InvalidValue { key, value } => {
            format!("Invalid config value at {location} ({key} = {value})")
        }
    }
}

/// ネットワーク削除を明示 opt-in で有効化したときの警告。
pub fn network_delete_enabled_message(locale: Locale) -> &'static str {
    match locale {
        Locale::Ja => {
            "ネットワーク削除が有効です。読み取り専用属性を確認できない共有では、サーバーの権限に従います"
        }
        Locale::En => {
            "network deletion is enabled; on shares where read-only attributes are not observable, server permissions apply"
        }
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
        StartupWarning::NetworkDeleteUnsupported => {
            "--allow-network-delete is only supported on Windows and was ignored".into()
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
        StartupWarning::PauseOnStartIgnored => {
            "--pause-on-start is TUI-only and was ignored (headless output cannot be resumed)"
                .into()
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
    pub filesystem: &'static str,
    pub free_space: &'static str,
    pub total_space: &'static str,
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
            filesystem: "ファイルシステム",
            free_space: "空き容量",
            total_space: "合計容量",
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
            filesystem: "Filesystem",
            free_space: "Free space",
            total_space: "Total capacity",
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

/// サイズの種類の表示名。機械処理用の値 (`allocated` / `logical` /
/// `shared-once`) とは別物。
pub fn metric_label(locale: Locale, metric: crate::metric::Metric) -> &'static str {
    use crate::metric::Metric;
    match locale {
        Locale::Ja => match metric {
            Metric::Allocated => "ディスク使用量",
            Metric::Logical => "見かけのサイズ",
            Metric::SharedOnce => "共有ブロック (1回計上)",
        },
        Locale::En => match metric {
            Metric::Allocated => "Disk usage",
            Metric::Logical => "Apparent size",
            Metric::SharedOnce => "Shared blocks (counted once)",
        },
    }
}

/// 共有ブロックの表示名。
pub fn shared_blocks_label(locale: Locale) -> &'static str {
    match locale {
        Locale::Ja => "共有ブロック",
        Locale::En => "Shared blocks",
    }
}

/// 共有ブロックの注記。`--shared-blocks` 無効時は None。
///
/// `value` は整形済みの全体値。公開できない場合は None。
pub fn shared_blocks_note(
    locale: Locale,
    summary: &crate::scan::shared::SharedBlockSummary,
    value: Option<&str>,
) -> Option<String> {
    if !summary.applied {
        return None;
    }
    let label = shared_blocks_label(locale);
    if !summary.published {
        return Some(match locale {
            Locale::Ja => format!("{label}: 判定できませんでした"),
            Locale::En => format!("{label}: unavailable"),
        });
    }
    let value = value.unwrap_or("-");
    let suffix = if summary.exact {
        match locale {
            Locale::Ja => "スキャン内で1回計上、正確",
            Locale::En => "counted once in the scan, exact",
        }
    } else if summary.baseline {
        match locale {
            Locale::Ja => "fallback を含むため正確ではない",
            Locale::En => "includes fallback values and is not exact",
        }
    } else {
        match locale {
            Locale::Ja => "一部判定不能のため正確ではない",
            Locale::En => "partly unverified and not exact",
        }
    };
    Some(match locale {
        Locale::Ja => format!("{label}: {value} ({suffix})"),
        Locale::En => format!("{label}: {value} ({suffix})"),
    })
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
    fn japanese_delete_reason_multi_sentence_breaks_are_explicit() {
        let reasons = [
            DeleteReason::AlreadyGone {
                source: OsError::new(None, "injected"),
            },
            DeleteReason::CloseFailed {
                source: OsError::new(None, "injected"),
            },
            DeleteReason::LinkCloseFailed {
                source: OsError::new(None, "injected"),
            },
        ];
        for reason in reasons {
            let message = delete_reason_message(Locale::Ja, &reason);
            assert_eq!(message.matches('\n').count(), 1, "{message}");
            assert_eq!(message.replace('\n', ""), reason.message());
        }
    }

    #[test]
    fn config_error_messages_are_translated() {
        let error = crate::config::ConfigError {
            path: std::path::PathBuf::from("config"),
            line: Some(2),
            kind: crate::config::ConfigErrorKind::UnsupportedSafetyKey {
                key: "allow-delete".into(),
            },
        };
        assert_eq!(config_error_message(Locale::Ja, &error), error.message());
        let en = config_error_message(Locale::En, &error);
        assert!(en.contains("Safety option"), "{en}");
        assert!(!has_japanese(&en), "{en}");
    }

    #[test]
    fn delete_reason_messages_are_translated() {
        // 削除安全に関わる理由の代表例。en に日本語が混ざらないことを確認する。
        let cases = vec![
            (DeleteReason::ThroughLink, "through a link"),
            (DeleteReason::ScanFileIdMissing, "file identity"),
            (DeleteReason::NetworkDeleteDisabled, "Network deletion"),
            (
                DeleteReason::NetworkLinkUnsupported,
                "reparse points on network shares",
            ),
            (DeleteReason::CapabilityUnavailable, "capability"),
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
                "filesystem",
            ),
            (DeleteReason::ReadOnly, "Read-only"),
            (DeleteReason::ReadOnlyFilesystem, "read-only filesystem"),
            (DeleteReason::ReparseInDirPath, "reparse points"),
            (DeleteReason::ParentIdentityMissing, "parent directory"),
            (DeleteReason::ParentIdentityMismatch, "parent directory"),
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
    fn recursive_delete_block_messages_are_translated() {
        for block in [
            RecursiveDeleteBlock::MountPointTarget,
            RecursiveDeleteBlock::ReadOnlyFilesystem,
        ] {
            let ja = recursive_delete_block_message(Locale::Ja, &block);
            let en = recursive_delete_block_message(Locale::En, &block);
            assert!(has_japanese(&ja), "{block:?}: {ja}");
            assert!(!has_japanese(&en), "{block:?}: {en}");
            assert!(!en.is_empty());
        }
    }

    #[test]
    fn recursive_delete_risk_messages_are_translated() {
        for risk in [
            RecursiveDeleteRisk::NetworkOrUnknown,
            RecursiveDeleteRisk::FilteredScan,
            RecursiveDeleteRisk::IncompleteScan,
            RecursiveDeleteRisk::UnixMountCross,
            RecursiveDeleteRisk::WindowsReparse,
            RecursiveDeleteRisk::WindowsNetworkReadOnly,
            RecursiveDeleteRisk::PartialDeletion,
            RecursiveDeleteRisk::TargetReplacement,
            RecursiveDeleteRisk::NoCancel,
            RecursiveDeleteRisk::ElevationUnknown,
        ] {
            let ja = recursive_delete_risk_message(Locale::Ja, risk);
            let en = recursive_delete_risk_message(Locale::En, risk);
            assert!(has_japanese(ja), "{risk:?}: {ja}");
            assert!(!has_japanese(en), "{risk:?}: {en}");
            assert!(!en.is_empty());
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

        let pending = DeleteError::Unknown(DeleteReason::DeleteStatusUnknown {
            detail: DeleteStatusDetail::PendingDelete,
        });
        let message = delete_error_message(Locale::En, path, &pending);
        assert!(message.contains("Deletion is pending"), "{message}");
        assert!(message.contains("another handle"), "{message}");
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

/// 削除ブロック理由の表示。Locale 別の文言。
///
/// 複数文がある場合は TUI 用に文の区切りへ `\n` を含める。stderr など
/// 非 TUI の 1 行出力では呼び出し側で改行を空白に置き換える。
pub fn delete_block_reason_message(
    locale: Locale,
    reason: &crate::delete::DeleteBlockReason,
) -> &'static str {
    match locale {
        Locale::Ja => match reason {
            crate::delete::DeleteBlockReason::RootContainsParentDir => {
                "走査ルートに `..` を含むため削除できません。\n正規化したパスを指定してください"
            }
            crate::delete::DeleteBlockReason::RootIsLink => {
                "走査ルートがシンボリックリンク / ジャンクションのため削除できません。\n実体のパスを指定してください"
            }
            _ => reason.message(),
        },
        Locale::En => match reason {
            crate::delete::DeleteBlockReason::CapabilityUnavailable => {
                "Deletion capability cannot be verified in this environment; deletion is unavailable"
            }
            crate::delete::DeleteBlockReason::NetworkRoot => {
                "Network paths cannot be deleted (on Windows, network shares can be enabled with --allow-network-delete)"
            }
            crate::delete::DeleteBlockReason::RootContainsParentDir => {
                "The scan root contains `..`; deletion is unavailable.\nUse a normalized path"
            }
            crate::delete::DeleteBlockReason::RootIsLink => {
                "The scan root is a symbolic link / junction; deletion is unavailable.\nUse the real path"
            }
        },
    }
}

/// TUI (ui.rs / app.rs) の文言。
pub mod tui {
    use crate::locale::Locale;
    use crate::sort::SortField;

    /// TUI の固定ラベル。桁合わせに使われる前後の空白も含めて保持する。
    /// 文章中の `\n` は文の区切りであり、表示幅に合わせた改行位置を
    /// ラベル側に埋め込まない (折り返しは `ui::wrap_message` が行う)。
    #[derive(Debug, Clone, Copy)]
    pub struct Labels {
        // ヘッダ
        pub threads: &'static str,
        pub delete_on: &'static str,
        // 走査中ヘッダ
        pub status_paused: &'static str,
        pub status_cancel_requested: &'static str,
        pub status_scanning: &'static str,
        pub status_deleting: &'static str,
        pub status_rescanning: &'static str,
        pub deleting_hint: &'static str,
        pub rescan_hint: &'static str,
        pub entries_unit: &'static str,
        pub entries_per_sec: &'static str,
        pub seconds_short: &'static str,
        pub scan_hint: &'static str,
        // 集計ヘッダ
        pub total: &'static str,
        pub files: &'static str,
        pub folders: &'static str,
        pub unit: &'static str,
        pub seconds: &'static str,
        pub sort_order: &'static str,
        pub errors_brief: &'static str,
        pub errors_list_hint: &'static str,
        pub no_scan_results: &'static str,
        // 一覧ヘッダ
        pub size: &'static str,
        pub share: &'static str,
        pub name: &'static str,
        pub file_count: &'static str,
        pub modified: &'static str,
        // 本文
        pub body_scanning: &'static str,
        pub body_deleting: &'static str,
        pub body_rescanning: &'static str,
        pub body_no_results: &'static str,
        pub truncated_children: &'static str,
        pub no_children: &'static str,
        // 行
        pub skipped_mark: &'static str,
        // フッタ
        pub footer_scanning_paused: &'static str,
        pub footer_scanning: &'static str,
        pub footer_deleting: &'static str,
        pub footer_rescanning: &'static str,
        pub sort_hint: &'static str,
        pub sort_asc: &'static str,
        pub sort_desc: &'static str,
        /// フッタの移動キー表示 (広い画面向け)。
        pub move_wide: &'static str,
        /// フッタの移動キー表示 (狭い画面向け)。
        pub move_compact: &'static str,
        /// エラー一覧など、上下移動だけを案内するときの表示。
        pub move_list: &'static str,
        pub unit_hint: &'static str,
        pub filter_hint: &'static str,
        /// 絞り込み入力欄の前置き (例: "絞り込み: ")。
        pub filter_prompt: &'static str,
        /// 絞り込み入力中のキー案内。
        pub filter_keys: &'static str,
        /// 適用中の絞り込みを解除するキー案内。
        pub filter_clear_hint: &'static str,
        pub errors_hint: &'static str,
        pub save_hint: &'static str,
        pub delete_hint: &'static str,
        /// 狭い画面向けの削除キー表示。
        pub delete_compact: &'static str,
        pub help_hint: &'static str,
        pub quit_hint: &'static str,
        /// 絞り込み適用中に q で解除するときの表示。
        pub clear_hint: &'static str,
        // エラー一覧
        pub no_errors: &'static str,
        pub count_unit: &'static str,
        pub shown_brief: &'static str,
        pub close_hint_short: &'static str,
        // 終了確認
        pub confirm_title: &'static str,
        pub confirm_quit_body: &'static str,
        pub confirm_quit_keys: &'static str,
        // 削除ダイアログ
        pub delete_title: &'static str,
        pub recursive_delete_title: &'static str,
        pub recursive_mode: &'static str,
        pub dir_recursive_kind: &'static str,
        pub delete_no_target: &'static str,
        pub target_label: &'static str,
        pub kind_label: &'static str,
        pub size_label: &'static str,
        pub contents_label: &'static str,
        pub dir_kind: &'static str,
        pub file_kind: &'static str,
        pub link_kind: &'static str,
        pub blocked_kind: &'static str,
        pub close_hint: &'static str,
        pub irreversible: &'static str,
        pub dir_empty_only: &'static str,
        pub truncated_delete_warn: &'static str,
        pub link_target_kept: &'static str,
        pub blocked_delete_note: &'static str,
        pub network_item: &'static str,
        pub hidden_target_note: &'static str,
        pub server_enforced_note: &'static str,
        pub confirm_yes: &'static str,
        pub confirm_delete: &'static str,
        pub enter_delete_esc_cancel: &'static str,
        pub y_delete_esc_cancel: &'static str,
        // 保存フォーム
        pub export_title: &'static str,
        pub export_save_active: &'static str,
        pub export_save_idle: &'static str,
        pub format_label: &'static str,
        pub count_label: &'static str,
        pub unlimited: &'static str,
        pub depth_label: &'static str,
        pub no_tree: &'static str,
        pub save_dest: &'static str,
        pub export_keys_1: &'static str,
        pub export_keys_2: &'static str,
        /// 狭い保存フォーム向けのキー案内。
        pub export_keys_compact_1: &'static str,
        pub export_keys_compact_2: &'static str,
        /// 極端に狭い保存フォーム向けの最小キー案内。
        pub export_keys_min: &'static str,
        /// ヘルプ画面のタイトル。
        pub help_title: &'static str,
    }

    /// Locale に応じた TUI ラベルを返す。
    pub fn labels(locale: Locale) -> Labels {
        match locale {
            Locale::Ja => Labels {
                threads: "スレッド",
                delete_on: "  削除:有効",
                status_paused: "一時停止",
                status_cancel_requested: "中止要求済み",
                status_scanning: "走査中",
                status_deleting: "削除中",
                status_rescanning: "再スキャン中",
                deleting_hint: "中止できません。完了後に再スキャンします。Ctrl+C で強制終了できます",
                rescan_hint: "再帰削除後の再スキャンです。中止できません。Ctrl+C で強制終了できます",
                entries_unit: "項目",
                entries_per_sec: "項目/秒",
                seconds_short: "秒",
                scan_hint: "Space: 一時停止/再開   Esc: 中止 (途中までの結果を表示)   q: 中止して終了",
                total: "合計",
                files: "ファイル",
                folders: "フォルダ",
                unit: "単位",
                seconds: "秒",
                sort_order: "並び順",
                errors_brief: "エラー",
                errors_list_hint: "(E:一覧)",
                no_scan_results: "走査結果がありません",
                size: "サイズ",
                share: "割合",
                name: "名前",
                file_count: "ファイル数",
                modified: "更新日時",
                skipped_mark: "(対象外)",
                body_scanning: "走査中... (進み具合は上部を参照)  Space: 一時停止  Esc: 中止  q: 終了",
                body_deleting: "削除しています... (進捗と中止はありません)",
                body_rescanning: "再帰削除後の再スキャン中... (中止できません)",
                body_no_results: "走査結果がありません (走査に失敗しました)",
                truncated_children: "(子要素は上限により省略されています)",
                no_children: "(子要素なし)",
                footer_scanning_paused: "Space: 再開   Esc: 中止 (部分結果を表示)   q: 中止して終了",
                footer_scanning: "Space: 一時停止   Esc: 中止 (部分結果を表示)   q: 中止して終了",
                footer_deleting: "削除中: 中止できません   Ctrl+C: 強制終了",
                footer_rescanning: "再スキャン中: 中止できません   Ctrl+C: 強制終了",
                sort_hint: "並び順",
                sort_asc: "昇順",
                sort_desc: "降順",
                move_wide: "[j/k]↑↓ [h/l]←→",
                move_compact: "[j/k]↑↓ [h/l]←→",
                move_list: "[j/k]↑↓",
                unit_hint: "単位",
                filter_hint: "絞込",
                filter_prompt: "絞り込み: ",
                filter_keys: " [Enter] 適用  [Esc] 解除  [BS] 削除",
                filter_clear_hint: "[Esc/q]解除",
                errors_hint: "エラー",
                save_hint: "保存",
                delete_hint: "削除",
                delete_compact: "削除",
                help_hint: "ヘルプ",
                quit_hint: "終了",
                clear_hint: "解除",
                no_errors: "エラーはありません",
                count_unit: "件",
                shown_brief: "件を表示",
                close_hint_short: "閉じる",
                confirm_title: " 確認 ",
                help_title: " ヘルプ (?/Esc/q で閉じる) ",
                confirm_quit_body: " 走査を中止して終了しますか?",
                confirm_quit_keys: " [y] 終了   [n/Esc] キャンセル",
                delete_title: " 削除の確認 ",
                recursive_delete_title: " 再帰削除の確認 ",
                recursive_mode: " OS 標準の再帰削除です。",
                dir_recursive_kind: "フォルダ (再帰削除)",
                delete_no_target: "削除対象がありません",
                target_label: " 対象   : ",
                kind_label: " 種類   : ",
                size_label: " サイズ : ",
                contents_label: " 内容   : ",
                dir_kind: "フォルダ (空のときのみ)",
                file_kind: "ファイル",
                link_kind: "リンク / 特殊 (中身は削除しません)",
                blocked_kind: "走査対象外 (空のときのみ)",
                close_hint: " [Esc] 閉じる",
                irreversible: " この操作は取り消せません。",
                dir_empty_only: " 空のフォルダのみ削除できます。\n中身は削除しません。",
                truncated_delete_warn: " 表示されていない項目がある場合、空でも削除できないことがあります。",
                link_target_kept: " リンク先は削除せず、リンク自体だけを削除します。",
                blocked_delete_note: " 走査していない項目です。\n空のフォルダしか削除できません。",
                network_item: " ネットワーク上の項目です。",
                hidden_target_note: " 隠しファイル、隠しフォルダ、またはシステムファイルです。",
                server_enforced_note: {
                    " ネットワーク共有では読み取り専用属性を確認できない場合があります。\nサーバーの権限に従います。"
                },
                confirm_yes: " 確認のため yes と入力: ",
                confirm_delete: " 確認のため delete と入力: ",
                enter_delete_esc_cancel: " [Enter] 削除   [Esc] キャンセル",
                y_delete_esc_cancel: " [y] 削除   [Esc] キャンセル",
                export_title: " 保存の設定 ",
                export_save_active: "[ 保存 ]",
                export_save_idle: "  保存  ",
                format_label: "形式   : ",
                count_label: "件数   : ",
                unlimited: " (0 = 無制限)",
                depth_label: "深さ   : ",
                no_tree: " (0 = ツリーなし)",
                save_dest: " 保存先: ",
                export_keys_1: " [Tab/Up/Down] 項目移動  [Left/Right] 値変更",
                export_keys_2: " [Enter] 次へ / 保存   [Esc] キャンセル",
                export_keys_compact_1: " [Tab/Up/Down]移動 [Left/Right]変更",
                export_keys_compact_2: " [Enter]保存 [Esc]戻る",
                export_keys_min: " [Tab] [Enter] [Esc]",
            },
            Locale::En => Labels {
                threads: "threads",
                delete_on: "  Delete: on",
                status_paused: "Paused",
                status_cancel_requested: "Cancel requested",
                status_scanning: "Scanning",
                status_deleting: "Deleting",
                status_rescanning: "Rescanning",
                deleting_hint: "Cannot be cancelled. Rescanning follows. Ctrl+C force quits.",
                rescan_hint: "Rescanning after recursive deletion. Cannot cancel. Ctrl+C force quits.",
                entries_unit: "entries",
                entries_per_sec: "entries/s",
                seconds_short: "s",
                scan_hint: "Space: pause/resume   Esc: cancel (show partial results)   q: cancel and quit",
                total: "Total",
                files: "Files",
                folders: "Folders",
                unit: "Unit",
                seconds: "s",
                sort_order: "Sort",
                errors_brief: "Errors",
                errors_list_hint: "(E: list)",
                no_scan_results: "No scan results yet",
                size: "Size",
                share: "Share",
                name: "Name",
                file_count: "Files",
                modified: "Modified",
                skipped_mark: "(skipped)",
                body_scanning: "Scanning... (see the header for progress)  Space: pause  Esc: cancel  q: quit",
                body_deleting: "Deleting... (no progress or cancellation)",
                body_rescanning: "Rescanning after recursive deletion... (cannot cancel)",
                body_no_results: "No scan results (the scan failed)",
                truncated_children: "(children are omitted due to the node limit)",
                no_children: "(no children)",
                footer_scanning_paused: "Space: resume   Esc: cancel (partial results)   q: cancel and quit",
                footer_scanning: "Space: pause   Esc: cancel (partial results)   q: cancel and quit",
                footer_deleting: "Deleting: cannot cancel   Ctrl+C: force quit",
                footer_rescanning: "Rescanning: cannot cancel   Ctrl+C: force quit",
                sort_hint: "Sort",
                sort_asc: "Asc",
                sort_desc: "Desc",
                move_wide: "[j/k]↑↓ [h/l]←→",
                move_compact: "[j/k]↑↓ [h/l]←→",
                move_list: "[j/k]↑↓",
                unit_hint: "Unit",
                filter_hint: "Filter",
                filter_prompt: "Filter: ",
                filter_keys: " [Enter] Apply  [Esc] Clear  [BS] Delete",
                filter_clear_hint: "[Esc/q]Clear",
                errors_hint: "Errors",
                save_hint: "Save",
                delete_hint: "Delete",
                delete_compact: "Del",
                help_hint: "Help",
                quit_hint: "Quit",
                clear_hint: "Clear",
                no_errors: "No errors",
                count_unit: "",
                shown_brief: " shown",
                close_hint_short: "Close",
                confirm_title: " Confirm ",
                help_title: " Help (close with ?/Esc/q) ",
                confirm_quit_body: " Cancel the scan and quit?",
                confirm_quit_keys: " [y] Quit   [n/Esc] Cancel",
                delete_title: " Delete Confirmation ",
                recursive_delete_title: " Recursive Delete Confirmation ",
                recursive_mode: " OS-standard recursive deletion.",
                dir_recursive_kind: "Folder (recursive delete)",
                delete_no_target: "No deletion target",
                target_label: " Target  : ",
                kind_label: " Kind    : ",
                size_label: " Size    : ",
                contents_label: " Contents: ",
                dir_kind: "Folder (empty folders only)",
                file_kind: "File",
                link_kind: "Link / special (contents are not deleted)",
                blocked_kind: "Not scanned (empty folders only)",
                close_hint: " [Esc] Close",
                irreversible: " This operation cannot be undone.",
                dir_empty_only: " Only empty folders are deleted.\nContents are not deleted.",
                truncated_delete_warn: " If there are items not shown, the folder may not be deletable even when empty.",
                link_target_kept: " The link target is not deleted; only the link itself is deleted.",
                blocked_delete_note: " This item was not scanned.\nOnly empty folders can be deleted.",
                network_item: " This item is on a network.",
                hidden_target_note: " Hidden file, folder, or system item.",
                server_enforced_note: {
                    " On network shares, read-only attributes may not be observable.\nServer permissions apply."
                },
                confirm_yes: " Type yes to confirm: ",
                confirm_delete: " Type delete to confirm: ",
                enter_delete_esc_cancel: " [Enter] Delete   [Esc] Cancel",
                y_delete_esc_cancel: " [y] Delete   [Esc] Cancel",
                export_title: " Export Settings ",
                export_save_active: "[ Save ]",
                export_save_idle: "  Save  ",
                format_label: "Format  : ",
                count_label: "Count   : ",
                unlimited: " (0 = unlimited)",
                depth_label: "Depth   : ",
                no_tree: " (0 = no tree)",
                save_dest: " Save to: ",
                export_keys_1: " [Tab/Up/Down] Move  [Left/Right] Change",
                export_keys_2: " [Enter] Next / Save   [Esc] Cancel",
                export_keys_compact_1: " [Tab/Up/Down]Move [Left/Right]Change",
                export_keys_compact_2: " [Enter]Save [Esc]Cancel",
                export_keys_min: " [Tab] [Enter] [Esc]",
            },
        }
    }

    /// 保存フォームの項目名 (ラベル飾りなし)。
    pub fn export_field_name(locale: Locale, top: bool) -> &'static str {
        match locale {
            Locale::Ja => {
                if top {
                    "件数"
                } else {
                    "深さ"
                }
            }
            Locale::En => {
                if top {
                    "Count"
                } else {
                    "Depth"
                }
            }
        }
    }

    /// ルート種別の表示名。`root_kind_display` への委譲で対応表を一本化する。
    pub fn root_kind_label(locale: Locale, kind: crate::path::RootKind) -> &'static str {
        super::root_kind_display(locale, kind.label())
    }

    /// ソートキーの表示名。一覧ヘッダとフッタ、app メッセージで使用する。
    pub fn sort_field_label(locale: Locale, field: SortField) -> &'static str {
        match locale {
            Locale::Ja => field.label(),
            Locale::En => match field {
                SortField::Size => "Size",
                SortField::Name => "Name",
                SortField::Count => "Files",
                SortField::Mtime => "Modified",
            },
        }
    }

    /// 単位表示のラベル (自動 / 固定プレフィックス)。
    pub fn size_display_label(locale: Locale, auto: bool, prefix: &str) -> String {
        if !auto {
            return prefix.to_string();
        }
        match locale {
            Locale::Ja => "自動".to_string(),
            Locale::En => "Auto".to_string(),
        }
    }

    /// 単位系の説明 (IEC / SI)。
    pub fn system_description(locale: Locale, iec: bool) -> &'static str {
        match locale {
            Locale::Ja => {
                if iec {
                    "1024基準"
                } else {
                    "1000基準"
                }
            }
            Locale::En => {
                if iec {
                    "1024 base"
                } else {
                    "1000 base"
                }
            }
        }
    }

    /// 出力形式の表示名。機械処理用の値 (`report` / `tree` 等) とは別物。
    /// `label_ja` は正本 (日本語) の表示名、`machine` は `OutputFormat::as_str()` 相当の値。
    pub fn export_format_label(locale: Locale, label_ja: &str, machine: &str) -> String {
        match locale {
            Locale::Ja => label_ja.to_string(),
            Locale::En => match machine {
                "report" => "Summary report".to_string(),
                "tree" => "Folder tree".to_string(),
                "flat" => "Flat list".to_string(),
                "markdown" => "Markdown".to_string(),
                "html" => "HTML".to_string(),
                "json" => "JSON".to_string(),
                "csv" => "CSV".to_string(),
                other => other.to_string(),
            },
        }
    }

    /// 実行時のオプションに応じてヘルプに出す項目を決める。
    ///
    /// `--allow-delete` がないときは削除キーと削除手順を出さず、必要な
    /// フラグを案内する。`--allow-recursive-delete` の有無で再帰削除の
    /// 説明を切り替える。
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct HelpOptions {
        pub allow_delete: bool,
        pub allow_recursive_delete: bool,
        /// 現在のルートが削除不可 (ネットワーク / リンク等)。
        pub delete_blocked: bool,
        /// `a` で合計の種類を切り替えられるか。
        pub metric_toggle_enabled: bool,
        /// 合計の種類に shared-once を含められるか。
        pub shared_once_enabled: bool,
    }

    /// ヘルプ画面の行。
    pub fn help_lines(locale: Locale, options: HelpOptions) -> Vec<&'static str> {
        match locale {
            Locale::Ja => {
                let mut lines = vec![
                    "キー操作",
                    "",
                    "  j/k / Up/Down  項目を移動",
                    "  PgUp/PgDn      ページ移動 (ヘルプ)",
                    "  Enter / l      フォルダを開く",
                    "  h / BS         一つ上へ (左キーも可)",
                    "  g / G          先頭 / 末尾へ",
                    "",
                    "  s              並び順 (サイズ > 名前 > ファイル数 > 更新日時)",
                    "  S              昇順 / 降順の反転",
                ];
                if options.metric_toggle_enabled {
                    if options.shared_once_enabled {
                        lines.push(
                            "  a              合計の種類 (ディスク使用量 > 見かけのサイズ > 共有ブロック)",
                        );
                    } else {
                        lines.push(
                            "  a              合計の種類 (ディスク使用量 <-> 見かけのサイズ)",
                        );
                    }
                }
                lines.extend([
                    "  u              表示単位 (自動 > B > KiB > MiB > ...)",
                    "  U              単位の基準 (IEC=1024基準 <-> SI=1000基準)",
                    "  /              名前で絞り込み (Left/Right/Home/End 編集, Enter 適用 / Esc 解除)",
                    "  E              エラー一覧",
                    "  e              結果を保存 (形式・件数・深さを指定)",
                ]);
                if options.allow_delete {
                    if options.delete_blocked {
                        lines.push("  d              削除できない理由を表示");
                    } else {
                        lines.push("  d              選択項目を削除");
                    }
                }
                lines.extend([
                    "  ?              このヘルプ",
                    "  q              終了 (絞り込み適用中は解除)",
                    "",
                ]);

                if !options.allow_delete {
                    lines.extend([
                        "  削除は無効です。",
                        "  TUI で削除するには --allow-delete を指定して起動してください",
                        "  空でないフォルダの再帰削除には --allow-recursive-delete も必要です",
                    ]);
                } else if options.delete_blocked {
                    lines.extend([
                        "  このルートでは削除できません。",
                        "  d を押すと理由を表示します",
                    ]);
                } else if options.allow_recursive_delete {
                    lines.extend([
                        "  削除は確認ダイアログで確定します",
                        "  ファイルは y、空のフォルダは yes、空でないフォルダは delete の入力が必要です",
                        "  削除は完全削除です",
                        "  空でないフォルダは OS 標準の再帰削除を使います",
                        "  再帰削除の危険性は確認ダイアログに表示されます",
                        "  削除できるのは現在のフォルダの子項目だけです (走査中は不可)",
                        "  削除確認が画面に収まらないときは Up/Down/PgUp/PgDn/Home/End でスクロールできます",
                    ]);
                } else {
                    lines.extend([
                        "  削除は確認ダイアログで確定します",
                        "  ファイルは y、空のフォルダは yes の入力が必要です",
                        "  削除は完全削除です。",
                        "  フォルダは空のときだけ削除されます",
                        "  空でないフォルダの再帰削除には --allow-recursive-delete が必要です",
                        "  削除できるのは現在のフォルダの子項目だけです (走査中は不可)",
                        "  削除確認が画面に収まらないときは Up/Down/PgUp/PgDn/Home/End でスクロールできます",
                    ]);
                }
                if !options.metric_toggle_enabled {
                    lines.push(
                        "  このルートでは割当サイズを取得できないため、a による合計の切替はできません",
                    );
                }
                lines.extend([
                    "  走査中: Space=一時停止/再開, Esc=中止 (途中までの結果を表示), q=中止して終了",
                    "  絞り込み入力: Left/Right/Home/End 移動, Delete 削除, Ctrl+U 全消去, Ctrl+W 単語削除",
                    "  絞り込み適用中は Esc / q で解除できます",
                    "  エラー一覧では選択中のエラーの全文を下部に表示します",
                    "  既定の並び順: サイズの大きい順",
                    "  隠しファイル・システムファイルは --exclude-hidden で除外できます",
                    "  Esc で中止しても q -> y で強制終了できます",
                    "  更新日時は画面が広いときだけ表示されます",
                    "  保存設定: Up/Down 項目移動, Left/Right 値変更, 数字 入力, Enter 保存",
                ]);
                lines
            }
            Locale::En => {
                let mut lines = vec![
                    "Key bindings",
                    "",
                    "  j/k / Up/Down  Move selection",
                    "  PgUp/PgDn      Page (help)",
                    "  Enter / l      Open folder",
                    "  h / BS         Go up (left key also works)",
                    "  g / G          Top / bottom",
                    "",
                    "  s              Sort order (size > name > files > mtime)",
                    "  S              Reverse ascending / descending",
                ];
                if options.metric_toggle_enabled {
                    if options.shared_once_enabled {
                        lines.push(
                            "  a              Total kind (disk usage > apparent size > shared blocks)",
                        );
                    } else {
                        lines.push("  a              Total kind (disk usage <-> apparent size)");
                    }
                }
                lines.extend([
                    "  u              Display unit (Auto > B > KiB > MiB > ...)",
                    "  U              Unit base (IEC=1024 <-> SI=1000)",
                    "  /              Filter by name (Left/Right/Home/End edit, Enter apply / Esc clear)",
                    "  E              Error list",
                    "  e              Save results (format / count / depth)",
                ]);
                if options.allow_delete {
                    if options.delete_blocked {
                        lines.push("  d              Show why deletion is unavailable");
                    } else {
                        lines.push("  d              Delete selection");
                    }
                }
                lines.extend([
                    "  ?              This help",
                    "  q              Quit (clears an applied filter first)",
                    "",
                ]);

                if !options.allow_delete {
                    lines.extend([
                        "  Deletion is disabled; start with --allow-delete in the TUI",
                        "  Non-empty recursive deletion also requires --allow-recursive-delete",
                    ]);
                } else if options.delete_blocked {
                    lines.extend([
                        "  Deletion is unavailable for this root.",
                        "  Press d for details",
                    ]);
                } else if options.allow_recursive_delete {
                    lines.extend([
                        "  Deletion is confirmed in a dialog.",
                        "  Files: y.",
                        "  Empty folders: yes.",
                        "  Non-empty folders: type delete.",
                        "  Deletion is permanent.",
                        "  Non-empty folders use OS-standard recursive deletion.",
                        "  Recursive deletion shows its risks in the confirmation dialog.",
                        "  Only children of the current folder can be deleted (not while scanning).",
                        "  If the confirmation does not fit, Up/Down/PgUp/PgDn/Home/End scroll it",
                    ]);
                } else {
                    lines.extend([
                        "  Deletion is confirmed in a dialog.",
                        "  Files: y.",
                        "  Empty folders: type yes.",
                        "  Deletion is permanent; folders are deleted only when empty.",
                        "  Non-empty folders require --allow-recursive-delete to delete recursively.",
                        "  Only children of the current folder can be deleted (not while scanning).",
                        "  If the confirmation does not fit, Up/Down/PgUp/PgDn/Home/End scroll it",
                    ]);
                }
                if !options.metric_toggle_enabled {
                    lines.push(
                        "  Allocated size is unavailable for this root; a cannot switch the total kind.",
                    );
                }
                lines.extend([
                    "  Scanning: Space=pause/resume, Esc=cancel (shows partial results), q=cancel and quit",
                    "  Filter input: Left/Right/Home/End move, Delete delete, Ctrl+U clear, Ctrl+W delete word",
                    "  After applying a filter, Esc / q clears it",
                    "  The error list shows the selected error's full text below the list",
                    "  Default order: largest first",
                    "  Hidden and system files can be excluded with --exclude-hidden",
                    "  After Esc, q -> y force-quits",
                    "  Modified time is shown only on wide screens",
                    "  Save settings: Up/Down move, Left/Right change, digits input, Enter save",
                ]);
                lines
            }
        }
    }

    /// 走査ステータスの表示。pausrd / cancel_requested / scanning の3状態。
    pub fn scan_status(locale: Locale, paused: bool, cancel_requested: bool) -> &'static str {
        let labels = labels(locale);
        if paused {
            labels.status_paused
        } else if cancel_requested {
            labels.status_cancel_requested
        } else {
            labels.status_scanning
        }
    }

    /// 削除ダイアログの「内容」行。
    pub fn delete_contents_value(
        locale: Locale,
        files: impl std::fmt::Display,
        folders: impl std::fmt::Display,
    ) -> String {
        match locale {
            Locale::Ja => format!("ファイル {files} / フォルダ {folders}"),
            Locale::En => format!("Files {files} / Folders {folders}"),
        }
    }
}

/// TUI の操作フィードバックメッセージ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppMsg {
    /// 走査を中止した (部分結果表示)。
    ScanCancelledPartial,
    /// 対象がフォルダではない。
    NotFolder,
    /// これ以上上へ移動できない。
    CannotGoUp,
    /// `--allow-delete` が必要。
    DeleteRequiresOption,
    /// 走査中は削除できない。
    DeleteWhileScanning,
    /// 削除する項目がない。
    DeleteNoItem,
    /// 削除する結果がない。
    DeleteNoResult,
    /// 削除を拒否した (詳細付き)。
    DeleteRefused { detail: String },
    /// リンク経由で到達した項目を削除しようとした。
    DeleteRefusedViaLink,
    /// 削除対象が走査ルートの外にある。
    DeleteOutsideRoot,
    /// 削除対象の祖先を確認できない。
    DeleteAncestorCheckFailed { source: String },
    /// 削除を完了した。
    DeleteDone { path: String, bytes: String },
    /// 削除をキャンセルした。
    DeleteCancelled,
    /// 確認のため yes が必要。
    ConfirmYesRequired,
    /// 再帰削除には --allow-recursive-delete が必要。
    RecursiveDeleteRequiresOption,
    /// 再帰削除の確認文字列が必要。
    ConfirmDeleteRequired,
    /// 再帰削除を開始した。
    RecursiveDeleteStarted { path: String },
    /// 再帰削除を完了した。
    RecursiveDeleteDone { path: String },
    /// 再帰削除に失敗した。部分削除の可能性がある。
    RecursiveDeleteFailed { path: String, detail: String },
    /// 再帰削除の最終状態を確認できない。
    RecursiveDeleteUnknown { path: String, detail: String },
    /// 再帰削除ワーカーを起動できなかった。
    RecursiveDeleteStartFailed { detail: String },
    /// 再帰削除後の自動再スキャン中。
    RecursiveDeleteRescanning,
    /// 再帰削除後の再スキャンに失敗した。
    RecursiveDeleteRescanFailed { detail: String },
    /// 再帰削除ワーカーが異常終了した。
    RecursiveDeleteWorkerPanicked,
    /// `--follow-links` で辿ったリンクは削除できない。
    FollowedLinkNotDeletable,
    /// 保存する結果がない。
    SaveNoResult,
    /// 保存をキャンセルした。
    SaveCancelled,
    /// 保存を完了した。
    SaveDone { path: String, format: String },
    /// 保存に失敗した (詳細付き)。
    SaveFailed { detail: String },
    /// 保存先が既に存在する。
    SaveAlreadyExists { path: String },
    /// 保存入力が空。
    ExportInputRequired { field: &'static str },
    /// 保存入力が大きすぎる。
    ExportInputTooLarge { field: &'static str },
    /// 出力ファイル名を決定できない。
    ExportPathUnavailable,
    /// 絞込の結果。
    FilterApplied { filter: String, count: usize },
    /// 絞込を解除した。
    FilterCleared,
    /// 再開した。
    Resumed,
    /// 一時停止した。
    Paused,
    /// 中止要求を送信した。
    CancelRequested,
    /// 並び順を変更した。
    SortChanged { label: String, hint: bool },
    /// 単位を変更した。
    UnitChanged { label: String },
    /// 単位系を変更した。
    UnitSystemChanged {
        base: &'static str,
        description: &'static str,
    },
    /// ネットワークプロファイルでの割当サイズの注意。
    NetworkMetricNote,
    /// 共有ブロックを公開できないため、見かけのサイズへ戻した。
    SharedBlocksUnavailable,
    /// 合計の種類を変更した。
    MetricChanged { label: String },
    /// 走査スレッドの異常終了。
    ScanWorkerPanicked,
}

/// TUI の操作フィードバックメッセージを生成する。
pub fn app_message(locale: Locale, msg: &AppMsg) -> String {
    match locale {
        Locale::Ja => ja_app_message(msg),
        Locale::En => en_app_message(msg),
    }
}

fn ja_app_message(msg: &AppMsg) -> String {
    match msg {
        AppMsg::ScanCancelledPartial => "走査を中止しました (入手できた部分結果を表示中)".into(),
        AppMsg::NotFolder => "フォルダではありません".into(),
        AppMsg::CannotGoUp => "これ以上上へは移動できません".into(),
        AppMsg::DeleteRequiresOption => {
            "削除するには起動時に --allow-delete を指定してください".into()
        }
        AppMsg::DeleteWhileScanning => "走査中は削除できません".into(),
        AppMsg::DeleteNoItem => "削除する項目がありません".into(),
        AppMsg::DeleteNoResult => "削除する結果がありません".into(),
        AppMsg::DeleteRefused { detail } => format!("削除しませんでした: {detail}"),
        AppMsg::DeleteRefusedViaLink => {
            "削除しませんでした: リンク経由で到達した項目は削除できません (リンク先を直接開いてください)"
                .into()
        }
        AppMsg::DeleteOutsideRoot => {
            "削除対象が走査ルートの外にあります (削除を中止しました)".into()
        }
        AppMsg::DeleteAncestorCheckFailed { source } => {
            format!("削除対象の祖先を確認できないため、削除を中止しました: {source}")
        }
        AppMsg::DeleteDone { path, bytes } => format!("削除しました: {path} ({bytes})"),
        AppMsg::DeleteCancelled => "削除をキャンセルしました".into(),
        AppMsg::ConfirmYesRequired => "確認のため yes と入力してください".into(),
        AppMsg::RecursiveDeleteRequiresOption => {
            "非空フォルダの再帰削除には起動時に --allow-recursive-delete を指定してください".into()
        }
        AppMsg::ConfirmDeleteRequired => "確認のため delete と入力してください".into(),
        AppMsg::RecursiveDeleteStarted { path } => format!("再帰削除を開始しました: {path}"),
        AppMsg::RecursiveDeleteDone { path } => format!("再帰削除しました: {path}"),
        AppMsg::RecursiveDeleteFailed { path, detail } => {
            format!("再帰削除に失敗しました (一部削除の可能性があります): {path}: {detail}")
        }
        AppMsg::RecursiveDeleteUnknown { path, detail } => {
            format!("再帰削除の最終状態を確認できません: {path}: {detail}")
        }
        AppMsg::RecursiveDeleteStartFailed { detail } => {
            format!("再帰削除を開始できませんでした: {detail}")
        }
        AppMsg::RecursiveDeleteRescanning => "再帰削除後に再スキャンしています".into(),
        AppMsg::RecursiveDeleteRescanFailed { detail } => {
            format!("再スキャンに失敗しました。\n表示中のツリーをクリアしました: {detail}")
        }
        AppMsg::RecursiveDeleteWorkerPanicked => {
            "内部エラー: 削除スレッドが異常終了しました".into()
        }
        AppMsg::FollowedLinkNotDeletable => {
            "--follow-links で辿ったリンクは削除できません (リンク先を直接開いてください)".into()
        }
        AppMsg::SaveNoResult => "保存する結果がありません".into(),
        AppMsg::SaveCancelled => "保存をキャンセルしました".into(),
        AppMsg::SaveDone { path, format } => format!("保存しました: {path} ({format})"),
        AppMsg::SaveFailed { detail } => format!("保存に失敗: {detail}"),
        AppMsg::SaveAlreadyExists { path } => format!("既に存在します: {path}"),
        AppMsg::ExportInputRequired { field } => format!("{field}を入力してください"),
        AppMsg::ExportInputTooLarge { field } => format!("{field}が大きすぎます"),
        AppMsg::ExportPathUnavailable => "出力ファイル名を決定できません".into(),
        AppMsg::FilterApplied { filter, count } => {
            format!("絞込: \"{filter}\" ({count} 件表示)")
        }
        AppMsg::FilterCleared => "絞り込みを解除しました".into(),
        AppMsg::Resumed => "再開しました".into(),
        AppMsg::Paused => "一時停止しました".into(),
        AppMsg::CancelRequested => {
            "中止要求を送信しました (完了後も部分結果を表示できます)".into()
        }
        AppMsg::SortChanged { label, hint: true } => {
            format!("並び順: {label} (S で昇順/降順)")
        }
        AppMsg::SortChanged { label, hint: false } => format!("並び順: {label}"),
        AppMsg::UnitChanged { label } => format!("単位: {label}"),
        AppMsg::UnitSystemChanged { base, description } => {
            format!("単位系: {base} ({description})")
        }
        AppMsg::NetworkMetricNote => {
            "このプロファイルではディスク使用量を取得していません (見かけのサイズのみ)".into()
        }
        AppMsg::SharedBlocksUnavailable => {
            "共有ブロックを公開できないため、見かけのサイズに切り替えました".into()
        }
        AppMsg::MetricChanged { label } => format!("合計: {label}"),
        AppMsg::ScanWorkerPanicked => "内部エラー: 走査スレッドが異常終了しました".into(),
    }
}

fn en_app_message(msg: &AppMsg) -> String {
    match msg {
        AppMsg::ScanCancelledPartial => {
            "Scan cancelled (showing partial results)".into()
        }
        AppMsg::NotFolder => "Not a folder".into(),
        AppMsg::CannotGoUp => "Cannot go up any further".into(),
        AppMsg::DeleteRequiresOption => {
            "Start with --allow-delete to enable deletion".into()
        }
        AppMsg::DeleteWhileScanning => "Cannot delete while scanning".into(),
        AppMsg::DeleteNoItem => "Nothing to delete".into(),
        AppMsg::DeleteNoResult => "No results to delete".into(),
        AppMsg::DeleteRefused { detail } => format!("Not deleted: {detail}"),
        AppMsg::DeleteRefusedViaLink => {
            "Not deleted: items reached through a link cannot be deleted (open the link target directly)"
                .into()
        }
        AppMsg::DeleteOutsideRoot => {
            "The deletion target is outside the scan root (deletion cancelled)".into()
        }
        AppMsg::DeleteAncestorCheckFailed { source } => {
            format!("cannot inspect the ancestors of the target: {source}")
        }
        AppMsg::DeleteDone { path, bytes } => format!("Deleted: {path} ({bytes})"),
        AppMsg::DeleteCancelled => "Deletion cancelled".into(),
        AppMsg::ConfirmYesRequired => "Type yes to confirm".into(),
        AppMsg::RecursiveDeleteRequiresOption => {
            "Start with --allow-recursive-delete to delete non-empty folders recursively".into()
        }
        AppMsg::ConfirmDeleteRequired => "Type delete to confirm".into(),
        AppMsg::RecursiveDeleteStarted { path } => {
            format!("Recursive deletion started: {path}")
        }
        AppMsg::RecursiveDeleteDone { path } => format!("Recursively deleted: {path}"),
        AppMsg::RecursiveDeleteFailed { path, detail } => format!(
            "Recursive deletion failed (partial deletion is possible): {path}: {detail}"
        ),
        AppMsg::RecursiveDeleteUnknown { path, detail } => format!(
            "The final state of the recursive deletion cannot be confirmed: {path}: {detail}"
        ),
        AppMsg::RecursiveDeleteStartFailed { detail } => {
            format!("Could not start recursive deletion: {detail}")
        }
        AppMsg::RecursiveDeleteRescanning => "Rescanning after recursive deletion".into(),
        AppMsg::RecursiveDeleteRescanFailed { detail } => format!(
            "Rescan failed.\nThe displayed tree was cleared: {detail}"
        ),
        AppMsg::RecursiveDeleteWorkerPanicked => {
            "Internal error: the deletion worker thread panicked".into()
        }
        AppMsg::FollowedLinkNotDeletable => {
            "Links followed with --follow-links cannot be deleted (open the link target directly)"
                .into()
        }
        AppMsg::SaveNoResult => "No results to save".into(),
        AppMsg::SaveCancelled => "Save cancelled".into(),
        AppMsg::SaveDone { path, format } => format!("Saved: {path} ({format})"),
        AppMsg::SaveFailed { detail } => format!("Save failed: {detail}"),
        AppMsg::SaveAlreadyExists { path } => format!("Already exists: {path}"),
        AppMsg::ExportInputRequired { field } => format!("Enter a value for {field}"),
        AppMsg::ExportInputTooLarge { field } => format!("{field} is too large"),
        AppMsg::ExportPathUnavailable => "Cannot determine the output file name".into(),
        AppMsg::FilterApplied { filter, count } => {
            format!("Filter: \"{filter}\" ({count} shown)")
        }
        AppMsg::FilterCleared => "Filter cleared".into(),
        AppMsg::Resumed => "Resumed".into(),
        AppMsg::Paused => "Paused".into(),
        AppMsg::CancelRequested => {
            "Cancel requested (partial results remain available after completion)".into()
        }
        AppMsg::SortChanged { label, hint: true } => {
            format!("Sort: {label} (S to reverse)")
        }
        AppMsg::SortChanged { label, hint: false } => format!("Sort: {label}"),
        AppMsg::UnitChanged { label } => format!("Unit: {label}"),
        AppMsg::UnitSystemChanged { base, description } => {
            format!("Unit base: {base} ({description})")
        }
        AppMsg::NetworkMetricNote => {
            "Disk usage is not collected for this profile (apparent size only)".into()
        }
        AppMsg::SharedBlocksUnavailable => {
            "Shared blocks are unavailable; switched to apparent size".into()
        }
        AppMsg::MetricChanged { label } => format!("Total: {label}"),
        AppMsg::ScanWorkerPanicked => "Internal error: the scan worker thread panicked".into(),
    }
}

#[cfg(test)]
mod tui_tests {
    use super::*;

    /// dskr が生成する en 文字列に CJK が混ざらないこと (ja は正本に一致)。
    fn has_cjk(s: &str) -> bool {
        s.chars().any(|c| {
            matches!(
                c as u32,
                0x3040..=0x30FF | 0x31F0..=0x31FF | 0x4E00..=0x9FFF | 0xFF01..=0xFF60
            )
        })
    }

    #[test]
    fn tui_labels_en_have_no_cjk() {
        let labels = tui::labels(Locale::En);
        let fields = [
            labels.threads,
            labels.delete_on,
            labels.scan_hint,
            labels.total,
            labels.files,
            labels.folders,
            labels.unit,
            labels.sort_order,
            labels.size,
            labels.share,
            labels.name,
            labels.file_count,
            labels.modified,
            labels.skipped_mark,
            labels.footer_scanning,
            labels.footer_scanning_paused,
            labels.no_errors,
            labels.confirm_title,
            labels.confirm_quit_body,
            labels.confirm_quit_keys,
            labels.delete_title,
            labels.recursive_delete_title,
            labels.recursive_mode,
            labels.dir_recursive_kind,
            labels.target_label,
            labels.kind_label,
            labels.size_label,
            labels.contents_label,
            labels.dir_kind,
            labels.file_kind,
            labels.link_kind,
            labels.blocked_kind,
            labels.close_hint,
            labels.irreversible,
            labels.dir_empty_only,
            labels.truncated_delete_warn,
            labels.link_target_kept,
            labels.blocked_delete_note,
            labels.network_item,
            labels.server_enforced_note,
            labels.confirm_yes,
            labels.confirm_delete,
            labels.enter_delete_esc_cancel,
            labels.y_delete_esc_cancel,
            labels.export_title,
            labels.export_save_active,
            labels.export_save_idle,
            labels.format_label,
            labels.count_label,
            labels.unlimited,
            labels.depth_label,
            labels.no_tree,
            labels.save_dest,
            labels.export_keys_1,
            labels.export_keys_2,
            labels.export_keys_compact_1,
            labels.export_keys_compact_2,
            labels.export_keys_min,
            labels.body_scanning,
            labels.body_no_results,
            labels.truncated_children,
            labels.no_children,
            // 一覧ヘッダ / フッタ / 走査状況 (描画テストと重なるが、
            // ラベル単体でも CJK を出さないことを固定する)。
            labels.status_paused,
            labels.status_cancel_requested,
            labels.status_scanning,
            labels.status_deleting,
            labels.status_rescanning,
            labels.deleting_hint,
            labels.rescan_hint,
            labels.footer_deleting,
            labels.footer_rescanning,
            labels.body_deleting,
            labels.body_rescanning,
            labels.sort_hint,
            labels.sort_asc,
            labels.sort_desc,
            labels.move_wide,
            labels.move_compact,
            labels.move_list,
            labels.unit_hint,
            labels.filter_hint,
            labels.filter_prompt,
            labels.filter_keys,
            labels.filter_clear_hint,
            labels.errors_hint,
            labels.save_hint,
            labels.delete_hint,
            labels.delete_compact,
            labels.help_hint,
            labels.quit_hint,
            labels.clear_hint,
            labels.errors_brief,
            labels.errors_list_hint,
            labels.count_unit,
            labels.shown_brief,
            labels.close_hint_short,
            labels.help_title,
        ];
        for f in fields {
            assert!(!has_cjk(f), "en ラベルに CJK: {f}");
        }
        let help_options = [
            tui::HelpOptions {
                allow_delete: false,
                allow_recursive_delete: false,
                delete_blocked: false,
                metric_toggle_enabled: false,
                shared_once_enabled: false,
            },
            tui::HelpOptions {
                allow_delete: true,
                allow_recursive_delete: false,
                delete_blocked: false,
                metric_toggle_enabled: true,
                shared_once_enabled: false,
            },
            tui::HelpOptions {
                allow_delete: true,
                allow_recursive_delete: true,
                delete_blocked: false,
                metric_toggle_enabled: true,
                shared_once_enabled: false,
            },
            tui::HelpOptions {
                allow_delete: true,
                allow_recursive_delete: false,
                delete_blocked: true,
                metric_toggle_enabled: false,
                shared_once_enabled: false,
            },
        ];
        for options in help_options {
            for line in tui::help_lines(Locale::En, options) {
                assert!(!has_cjk(line), "en ヘルプに CJK: {line} ({options:?})");
            }
        }
        // 削除確認のスクロールキーがヘルプに記載されていること。
        let delete_help = tui::HelpOptions {
            allow_delete: true,
            allow_recursive_delete: false,
            delete_blocked: false,
            metric_toggle_enabled: true,
            shared_once_enabled: false,
        };
        assert!(tui::help_lines(Locale::Ja, delete_help)
            .iter()
            .any(|l| l.contains("Up/Down") && l.contains("スクロール")));
        assert!(tui::help_lines(Locale::En, delete_help)
            .iter()
            .any(|l| l.contains("Up/Down") && l.contains("scroll")));

        // shared-once を切り替えられる場合だけ 3 種類の表記を出す。
        let shared_help = tui::HelpOptions {
            allow_delete: false,
            allow_recursive_delete: false,
            delete_blocked: false,
            metric_toggle_enabled: true,
            shared_once_enabled: true,
        };
        assert!(tui::help_lines(Locale::Ja, shared_help)
            .iter()
            .any(|l| l.contains("共有ブロック")));
        assert!(tui::help_lines(Locale::En, shared_help)
            .iter()
            .any(|l| l.contains("shared blocks")));
        assert!(!tui::help_lines(Locale::Ja, delete_help)
            .iter()
            .any(|l| l.contains("共有ブロック")));
    }

    #[test]
    fn help_reflects_runtime_state() {
        let no_delete = tui::help_lines(Locale::En, tui::HelpOptions::default()).join("\n");
        assert!(!no_delete.contains("Delete selection"), "{no_delete}");
        assert!(no_delete.contains("--allow-delete"), "{no_delete}");
        assert!(
            no_delete.contains("--allow-recursive-delete"),
            "{no_delete}"
        );

        let ja_no_delete = tui::help_lines(Locale::Ja, tui::HelpOptions::default()).join("\n");
        assert!(!ja_no_delete.contains("選択項目を削除"), "{ja_no_delete}");
        assert!(ja_no_delete.contains("--allow-delete"), "{ja_no_delete}");

        let ja_recursive = tui::help_lines(
            Locale::Ja,
            tui::HelpOptions {
                allow_delete: true,
                allow_recursive_delete: true,
                delete_blocked: false,
                metric_toggle_enabled: false,
                shared_once_enabled: false,
            },
        )
        .join("\n");
        assert!(ja_recursive.contains("delete の入力"), "{ja_recursive}");
        assert!(ja_recursive.contains("OS 標準の再帰削除"), "{ja_recursive}");
        assert!(
            ja_recursive.contains("割当サイズを取得できない"),
            "{ja_recursive}"
        );

        let ja_blocked = tui::help_lines(
            Locale::Ja,
            tui::HelpOptions {
                allow_delete: true,
                allow_recursive_delete: false,
                delete_blocked: true,
                metric_toggle_enabled: true,
                shared_once_enabled: false,
            },
        )
        .join("\n");
        assert!(
            ja_blocked.contains("このルートでは削除できません"),
            "{ja_blocked}"
        );

        let empty_only = tui::help_lines(
            Locale::En,
            tui::HelpOptions {
                allow_delete: true,
                allow_recursive_delete: false,
                delete_blocked: false,
                metric_toggle_enabled: true,
                shared_once_enabled: false,
            },
        )
        .join("\n");
        assert!(empty_only.contains("Delete selection"), "{empty_only}");
        assert!(empty_only.contains("only when empty"), "{empty_only}");
        assert!(
            empty_only.contains("--allow-recursive-delete"),
            "{empty_only}"
        );
        assert!(!empty_only.contains("type delete"), "{empty_only}");

        let recursive = tui::help_lines(
            Locale::En,
            tui::HelpOptions {
                allow_delete: true,
                allow_recursive_delete: true,
                delete_blocked: false,
                metric_toggle_enabled: true,
                shared_once_enabled: false,
            },
        )
        .join("\n");
        assert!(recursive.contains("type delete"), "{recursive}");
        assert!(
            recursive.contains("OS-standard recursive deletion"),
            "{recursive}"
        );
        assert!(!recursive.contains("only when empty"), "{recursive}");

        let blocked = tui::help_lines(
            Locale::En,
            tui::HelpOptions {
                allow_delete: true,
                allow_recursive_delete: false,
                delete_blocked: true,
                metric_toggle_enabled: true,
                shared_once_enabled: false,
            },
        )
        .join("\n");
        assert!(
            blocked.contains("Deletion is unavailable for this root"),
            "{blocked}"
        );
        assert!(
            blocked.contains("Show why deletion is unavailable"),
            "{blocked}"
        );
        assert!(!blocked.contains("Files: y"), "{blocked}");

        let no_metric = tui::help_lines(
            Locale::En,
            tui::HelpOptions {
                allow_delete: true,
                allow_recursive_delete: false,
                delete_blocked: false,
                metric_toggle_enabled: false,
                shared_once_enabled: false,
            },
        )
        .join("\n");
        assert!(!no_metric.contains("Total kind"), "{no_metric}");
        assert!(
            no_metric.contains("Allocated size is unavailable"),
            "{no_metric}"
        );
    }

    #[test]
    fn app_message_en_has_no_cjk_and_ja_is_canonical() {
        use crate::path::RootKind;
        let messages = [
            AppMsg::ScanCancelledPartial,
            AppMsg::NotFolder,
            AppMsg::CannotGoUp,
            AppMsg::DeleteRequiresOption,
            AppMsg::DeleteWhileScanning,
            AppMsg::DeleteNoItem,
            AppMsg::DeleteNoResult,
            AppMsg::DeleteRefusedViaLink,
            AppMsg::DeleteRefused {
                detail: "cannot inspect".into(),
            },
            AppMsg::DeleteOutsideRoot,
            AppMsg::DeleteAncestorCheckFailed {
                source: "os error".into(),
            },
            AppMsg::DeleteDone {
                path: "/tmp/x".into(),
                bytes: "1 B".into(),
            },
            AppMsg::DeleteCancelled,
            AppMsg::ConfirmYesRequired,
            AppMsg::RecursiveDeleteRequiresOption,
            AppMsg::ConfirmDeleteRequired,
            AppMsg::RecursiveDeleteStarted {
                path: "/tmp/x".into(),
            },
            AppMsg::RecursiveDeleteDone {
                path: "/tmp/x".into(),
            },
            AppMsg::RecursiveDeleteFailed {
                path: "/tmp/x".into(),
                detail: "err".into(),
            },
            AppMsg::RecursiveDeleteUnknown {
                path: "/tmp/x".into(),
                detail: "err".into(),
            },
            AppMsg::RecursiveDeleteStartFailed {
                detail: "err".into(),
            },
            AppMsg::RecursiveDeleteRescanning,
            AppMsg::RecursiveDeleteRescanFailed {
                detail: "err".into(),
            },
            AppMsg::RecursiveDeleteWorkerPanicked,
            AppMsg::FollowedLinkNotDeletable,
            AppMsg::SaveNoResult,
            AppMsg::SaveDone {
                path: "/tmp/x".into(),
                format: "JSON".into(),
            },
            AppMsg::SaveFailed {
                detail: "err".into(),
            },
            AppMsg::SaveAlreadyExists {
                path: "/tmp/x".into(),
            },
            AppMsg::ExportInputRequired { field: "Count" },
            AppMsg::ExportInputTooLarge { field: "Count" },
            AppMsg::ExportPathUnavailable,
            AppMsg::FilterApplied {
                filter: "a".into(),
                count: 1,
            },
            AppMsg::FilterCleared,
            AppMsg::Resumed,
            AppMsg::Paused,
            AppMsg::CancelRequested,
            AppMsg::SortChanged {
                label: "Sizev".into(),
                hint: true,
            },
            AppMsg::UnitChanged {
                label: "KiB".into(),
            },
            AppMsg::UnitSystemChanged {
                base: "IEC",
                description: "1024 base",
            },
            AppMsg::NetworkMetricNote,
            AppMsg::MetricChanged {
                label: "Disk usage".into(),
            },
            AppMsg::ScanWorkerPanicked,
        ];
        for msg in &messages {
            let en = app_message(Locale::En, msg);
            assert!(!has_cjk(&en), "en メッセージに CJK: {en}");

            let ja = app_message(Locale::Ja, msg);
            assert!(has_cjk(&ja), "ja メッセージが日本語でない: {ja}");
        }

        // en の削除ブロック理由。
        for reason in [
            crate::delete::DeleteBlockReason::CapabilityUnavailable,
            crate::delete::DeleteBlockReason::NetworkRoot,
            crate::delete::DeleteBlockReason::RootContainsParentDir,
            crate::delete::DeleteBlockReason::RootIsLink,
        ] {
            let en = delete_block_reason_message(Locale::En, &reason);
            assert!(!has_cjk(en), "en ブロック理由に CJK: {en}");
            let ja = delete_block_reason_message(Locale::Ja, &reason);
            if matches!(
                reason,
                crate::delete::DeleteBlockReason::RootContainsParentDir
                    | crate::delete::DeleteBlockReason::RootIsLink
            ) {
                assert_eq!(ja.matches('\n').count(), 1);
                assert_eq!(ja.replace('\n', ""), reason.message());
            } else {
                assert_eq!(ja, reason.message());
            }
        }

        // ルート種別。ja/en とも既知の表示名と一致することを固定する。
        let cases = [
            (RootKind::Local, "ローカル", "Local"),
            (RootKind::Unc, "ネットワーク (UNC)", "Network (UNC)"),
            (
                RootKind::MappedNetwork,
                "ネットワークドライブ",
                "Network drive",
            ),
        ];
        for (kind, ja, en) in cases {
            assert_eq!(tui::root_kind_label(Locale::Ja, kind), ja);
            assert_eq!(tui::root_kind_label(Locale::En, kind), en);
        }
    }
}
