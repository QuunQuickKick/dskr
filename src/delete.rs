//! TUI からの削除処理。シンボリックリンク / ジャンクションはリンク先を
//! 辿らず、リンク自体だけを削除する。

pub mod capability;

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::protected;
#[cfg(windows)]
use crate::scan::node::IdentitySource;
use crate::scan::node::{FileId, NodeKind};
use crate::scan::platform;
use capability::{CapabilityScope, DeleteCapabilities, DeleteOperation};

#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
#[cfg(windows)]
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FileAttributeTagInfo, FileDispositionInfo, GetFileInformationByHandle,
    GetFileInformationByHandleEx, GetVolumeInformationByHandleW, SetFileInformationByHandle,
    BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_READONLY,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TAG_INFO, FILE_DISPOSITION_INFO,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};

/// 再解析タグ。windows-sys の追加 feature を要求しないよう局所定義する。
#[cfg(windows)]
const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
#[cfg(windows)]
const IO_REPARSE_TAG_SYMLINK: u32 = 0xA000_000C;

/// Windows の `RemoveDirectoryW` が非空ディレクトリで返すエラー。
#[cfg(windows)]
const ERROR_DIR_NOT_EMPTY: i32 = 145;
/// Windows の使用中 / マウントポイント関連のエラー。
#[cfg(windows)]
const ERROR_BUSY: i32 = 170;
/// Windows の書き込み保護ボリューム。
#[cfg(windows)]
const ERROR_WRITE_PROTECT: i32 = 19;
/// 削除後の状態確認で「対象が存在しない」と判定するエラー。
#[cfg(windows)]
const ERROR_FILE_NOT_FOUND: i32 = 2;
#[cfg(windows)]
const ERROR_PATH_NOT_FOUND: i32 = 3;
/// 削除保留中・共有違反・ロック違反。成功とは扱わない。
#[cfg(windows)]
const ERROR_ACCESS_DENIED: i32 = 5;
#[cfg(windows)]
const ERROR_SHARING_VIOLATION: i32 = 32;
#[cfg(windows)]
const ERROR_LOCK_VIOLATION: i32 = 33;

/// OS のエラー情報 (`crate::oserror::OsError`)。削除の拒否・失敗理由のパラメータ
/// として使う。生メッセージは JSON に出力しない。
pub use crate::oserror::OsError;

/// 削除の状態。
///
/// - `Refused`: 安全性条件を満たさず、削除処理を実行していない。
/// - `Failed`: 削除処理を実行したが、失敗を確認できた。
/// - `PendingDelete`: 削除要求は受理されたが、対象が残っている / 他の
///   ハンドルが開いているため完了を確認できない。
/// - `Partial`: 複数対象のうち一部だけ削除された。0.5.x では発生しない。
/// - `Unknown`: 削除指示後の状態を確定できない。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteState {
    Refused,
    Failed,
    PendingDelete,
    Partial,
    Unknown,
}

/// 削除の状態ごとの詳細理由。
///
/// reason code (`DeleteReason::code()`) とパラメータだけを持ち、自然言語の
/// 文言は持たない。Locale 別の表示は l10n (`crate::l10n`) が担当する。
/// reason code は dskr 独自の識別子であり、OS のエラーコード
/// (`OsError::code()`) とは別物である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteReason {
    /// リンク経由で到達した項目。
    ThroughLink,
    /// 対象が存在しない。
    NotFound { path: String },
    /// 対象の状態を確認できない。
    StatFailed { source: OsError },
    /// 走査時にファイル識別情報を取得できていない (ネットワーク FS 上を含む)。
    ScanFileIdMissing,
    /// ネットワーク上の削除が明示 opt-in されていない。
    NetworkDeleteDisabled,
    /// ネットワーク共有上のリンク / 再解析ポイント削除は未対応。
    NetworkLinkUnsupported,
    /// この環境では削除能力を確認できない。
    CapabilityUnavailable,
    /// 現在のファイル識別情報を取得できない。
    FileIdUnavailable,
    /// 走査時から対象が置き換わっている。
    Replaced,
    /// 対象がリンクに変わっている。
    BecameLink,
    /// 対象がリンクではなくなっている。
    BecameNotLink,
    /// 保護対象パス (Exact / Subtree ルール)。
    ProtectedPath { mode: &'static str, path: PathBuf },
    /// ホームディレクトリ本体。
    ProtectedHomeRoot { path: PathBuf },
    /// リンクの親ディレクトリを判定できない。
    ProtectedLinkParentUnknown,
    /// リンク名を判定できない。
    ProtectedLinkNameUnknown,
    /// リンクの親ディレクトリを確認できない。
    ProtectedLinkParentFailed { source: OsError },
    /// 保護対象かを確認できない。
    ProtectedStatFailed { source: OsError },
    /// パスを絶対パスにできない。
    ProtectedAbsoluteFailed { source: OsError },
    /// パスを正規化できない。
    ProtectedNormalizeFailed,
    /// 親ディレクトリの識別情報を取得できなかった。
    ParentIdentityMissing,
    /// 親ディレクトリが走査時から置き換わっている。
    ParentIdentityMismatch,
    /// 親ディレクトリのハンドルを取得できない。
    ParentHandleUnavailable { source: OsError },
    /// 親ディレクトリの情報を取得できない。
    ParentInfoUnavailable { source: OsError },
    /// 対象がフォルダではなくなっている。
    KindNotDir,
    /// 対象がフォルダに変わっている。
    KindNotFile,
    /// 対象の種類が変わっている。
    KindNotSpecial,
    /// リンク / 再解析ポイントが通常のフォルダ削除の経路に流れ込んだ。
    ReparseInDirPath,
    /// フォルダが空ではない (表示されていない項目を含む可能性がある)。
    NotEmpty,
    /// マウントポイントまたは使用中。
    MountBusy,
    /// 読み取り専用ファイルシステム上。
    ReadOnlyFilesystem,
    /// 対象は既に存在しない (他のプロセスが削除した可能性)。
    AlreadyGone { source: OsError },
    /// 削除に失敗した。
    RemoveFailed { source: OsError },
    /// 削除用ハンドルを取得できない。
    HandleUnavailable { source: OsError },
    /// 削除対象のハンドル情報を取得できない。
    HandleInfoUnavailable { source: OsError },
    /// ファイルシステム名を取得できない。
    FsNameUnavailable { source: OsError },
    /// 対象がリンク / 再解析ポイントである。
    ReparsePoint,
    /// 読み取り専用ファイル。
    ReadOnly,
    /// ハードリンクがある通常ファイル。
    HardLinked { links: u32 },
    /// NTFS 以外のファイルシステム。
    UnsupportedFs { fs: String },
    /// 削除指示 (disposition) に失敗した。
    DispositionFailed {
        source: OsError,
        close: Option<OsError>,
    },
    /// 削除指示後のハンドル解放に失敗した。
    CloseFailed { source: OsError },
    /// 削除指示後に対象パスの状態を確認できない。
    StatusCheckFailed { source: OsError },
    /// 削除指示後に対象が残っている (最終状態を確定できない)。
    DeleteStatusUnknown { detail: DeleteStatusDetail },
    /// リンクの削除用ハンドルを取得できない。
    LinkHandleUnavailable { source: OsError },
    /// リンクのハンドル情報を取得できない。
    LinkInfoUnavailable { source: OsError },
    /// リンクの再解析情報を取得できない。
    LinkTagUnavailable { source: OsError },
    /// 対象がリンク / 再解析ポイントではない。
    NotReparsePoint,
    /// リンクの DIRECTORY 属性が一致しない。
    LinkDirectoryMismatch,
    /// 走査時の種別とリンクの DIRECTORY 属性が一致しない。
    LinkKindMismatch,
    /// 読み取り専用のリンク。
    LinkReadOnly,
    /// ハードリンクがあるリンク。
    LinkHardLinked { links: u32 },
    /// NTFS 以外のファイルシステム上のリンク。
    LinkUnsupportedFs { fs: String },
    /// ジャンクションに DIRECTORY 属性がない。
    JunctionNotDirectory,
    /// 未対応の再解析タグ。
    UnknownReparseTag { tag: u32 },
    /// リンクの削除指示 (disposition) に失敗した。
    LinkDispositionFailed {
        source: OsError,
        close: Option<OsError>,
    },
    /// リンクの削除指示後のハンドル解放に失敗した。
    LinkCloseFailed { source: OsError },
}

/// 削除機能がブロックされている理由。
///
/// 安全性の判定自体は変更しない。reason code とパラメータだけを持ち、
/// 正本 (日本語) の文言は `message()` が生成する。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteBlockReason {
    /// 対象の環境では削除能力を確認できない。
    CapabilityUnavailable,
    /// ネットワーク上のパスで、削除の明示 opt-in がない。
    NetworkRoot,
    /// 走査ルートに `..` を含むため、リンク判定を単純化できない。
    RootContainsParentDir,
    /// 走査ルートがシンボリックリンク / ジャンクション。
    RootIsLink,
}

impl DeleteBlockReason {
    /// 安定した reason code (英語のスネークケース)。
    pub fn code(&self) -> &'static str {
        match self {
            DeleteBlockReason::CapabilityUnavailable => "delete_blocked_capability_unavailable",
            DeleteBlockReason::NetworkRoot => "delete_blocked_network_root",
            DeleteBlockReason::RootContainsParentDir => "delete_blocked_root_parent_dir",
            DeleteBlockReason::RootIsLink => "delete_blocked_root_link",
        }
    }

    /// 正本 (日本語) の文言。Locale に依存しない固定文言。
    pub fn message(&self) -> &'static str {
        match self {
            DeleteBlockReason::CapabilityUnavailable => {
                "この環境では削除能力を確認できないため削除できません"
            }
            DeleteBlockReason::NetworkRoot => {
                "ネットワーク上のパスは削除できません (Windows のネットワーク共有のみ --allow-network-delete で有効化できます)"
            }
            DeleteBlockReason::RootContainsParentDir => {
                "走査ルートに `..` を含むため削除できません。正規化したパスを指定してください"
            }
            DeleteBlockReason::RootIsLink => {
                "走査ルートがシンボリックリンク / ジャンクションのため削除できません。実体のパスを指定してください"
            }
        }
    }
}

/// 削除指示後の最終状態を best-effort で確認するための詳細。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteStatusDetail {
    /// 対象の種類が変わっている。
    KindChanged,
    /// 同じ FileId が残っている (他のハンドルが開いている可能性)。
    SameFileId,
    /// 削除は保留中、または共有違反で状態を確認できない。
    PendingDelete,
    /// 別の FileId に置き換わっている。
    ReplacedFileId,
    /// FileId を取得できない。
    FileIdUnavailable,
}

impl DeleteStatusDetail {
    pub(crate) fn message(self) -> &'static str {
        match self {
            DeleteStatusDetail::KindChanged => "対象の種類が変わっています",
            DeleteStatusDetail::SameFileId => {
                "同じ FileId が残っています (他のハンドルが開いている可能性があります)"
            }
            DeleteStatusDetail::PendingDelete => {
                "削除は保留中、または他のハンドルが開いている可能性があります"
            }
            DeleteStatusDetail::ReplacedFileId => "別の FileId に置き換わっています",
            DeleteStatusDetail::FileIdUnavailable => "FileId を取得できません",
        }
    }
}

impl DeleteReason {
    /// 安定した reason code (英語のスネークケース)。
    ///
    /// dskr 独自の識別子であり、OS のエラーコード (`OsError::code()`) や
    /// 分類とは別物。0.5.x の JSON には削除エラーを出力しないため、
    /// 内部識別とテストに使う。
    pub fn code(&self) -> &'static str {
        match self {
            DeleteReason::ThroughLink => "through_link",
            DeleteReason::NotFound { .. } => "not_found",
            DeleteReason::StatFailed { .. } => "stat_failed",
            DeleteReason::ScanFileIdMissing => "scan_file_id_missing",
            DeleteReason::NetworkDeleteDisabled => "network_delete_disabled",
            DeleteReason::NetworkLinkUnsupported => "network_link_unsupported",
            DeleteReason::CapabilityUnavailable => "capability_unavailable",
            DeleteReason::FileIdUnavailable => "file_id_unavailable",
            DeleteReason::Replaced => "replaced",
            DeleteReason::BecameLink => "became_link",
            DeleteReason::BecameNotLink => "became_not_link",
            DeleteReason::ProtectedPath { .. } => "protected_path",
            DeleteReason::ProtectedHomeRoot { .. } => "protected_home_root",
            DeleteReason::ProtectedLinkParentUnknown => "protected_link_parent_unknown",
            DeleteReason::ProtectedLinkNameUnknown => "protected_link_name_unknown",
            DeleteReason::ProtectedLinkParentFailed { .. } => "protected_link_parent_failed",
            DeleteReason::ProtectedStatFailed { .. } => "protected_stat_failed",
            DeleteReason::ProtectedAbsoluteFailed { .. } => "protected_absolute_failed",
            DeleteReason::ProtectedNormalizeFailed => "protected_normalize_failed",
            DeleteReason::ParentIdentityMissing => "parent_identity_missing",
            DeleteReason::ParentIdentityMismatch => "parent_identity_mismatch",
            DeleteReason::ParentHandleUnavailable { .. } => "parent_handle_unavailable",
            DeleteReason::ParentInfoUnavailable { .. } => "parent_info_unavailable",
            DeleteReason::KindNotDir => "kind_not_dir",
            DeleteReason::KindNotFile => "kind_not_file",
            DeleteReason::KindNotSpecial => "kind_not_special",
            DeleteReason::ReparseInDirPath => "reparse_in_dir_path",
            DeleteReason::NotEmpty => "not_empty",
            DeleteReason::MountBusy => "mount_busy",
            DeleteReason::ReadOnlyFilesystem => "read_only_filesystem",
            DeleteReason::AlreadyGone { .. } => "already_gone",
            DeleteReason::RemoveFailed { .. } => "remove_failed",
            DeleteReason::HandleUnavailable { .. } => "handle_unavailable",
            DeleteReason::HandleInfoUnavailable { .. } => "handle_info_unavailable",
            DeleteReason::FsNameUnavailable { .. } => "fs_name_unavailable",
            DeleteReason::ReparsePoint => "reparse_point",
            DeleteReason::ReadOnly => "read_only",
            DeleteReason::HardLinked { .. } => "hard_linked",
            DeleteReason::UnsupportedFs { .. } => "unsupported_fs",
            DeleteReason::DispositionFailed { .. } => "disposition_failed",
            DeleteReason::CloseFailed { .. } => "close_failed",
            DeleteReason::StatusCheckFailed { .. } => "status_check_failed",
            DeleteReason::DeleteStatusUnknown { .. } => "delete_status_unknown",
            DeleteReason::LinkHandleUnavailable { .. } => "link_handle_unavailable",
            DeleteReason::LinkInfoUnavailable { .. } => "link_info_unavailable",
            DeleteReason::LinkTagUnavailable { .. } => "link_tag_unavailable",
            DeleteReason::NotReparsePoint => "not_reparse_point",
            DeleteReason::LinkDirectoryMismatch => "link_directory_mismatch",
            DeleteReason::LinkKindMismatch => "link_kind_mismatch",
            DeleteReason::LinkReadOnly => "link_read_only",
            DeleteReason::LinkHardLinked { .. } => "link_hard_linked",
            DeleteReason::LinkUnsupportedFs { .. } => "link_unsupported_fs",
            DeleteReason::JunctionNotDirectory => "junction_not_directory",
            DeleteReason::UnknownReparseTag { .. } => "unknown_reparse_tag",
            DeleteReason::LinkDispositionFailed { .. } => "link_disposition_failed",
            DeleteReason::LinkCloseFailed { .. } => "link_close_failed",
        }
    }

    /// 正本 (日本語) の文言。
    ///
    /// Locale に依存しない固定文言であり、Locale 別の表示は l10n (`crate::l10n`)
    /// が担当する。OS の生メッセージ (`OsError::message()`) は翻訳単位として扱わず、
    /// 補足情報としてそのまま添える。
    pub(crate) fn message(&self) -> String {
        match self {
            DeleteReason::ThroughLink => {
                "リンク経由で到達した項目は削除できません (リンク先を直接開いてください)".into()
            }
            DeleteReason::NotFound { path } => format!("対象が存在しません: {path}"),
            DeleteReason::StatFailed { source } => {
                format!("対象を確認できません: {}", source.message())
            }
            DeleteReason::ScanFileIdMissing => {
                "走査時にファイル識別情報を取得できなかったため (ネットワークファイルシステム上を含む)、削除を中止しました"
                    .into()
            }
            DeleteReason::NetworkDeleteDisabled => {
                "ネットワーク上の削除は無効です (Windows のネットワーク共有のみ --allow-network-delete で有効化できます)"
                    .into()
            }
            DeleteReason::NetworkLinkUnsupported => {
                "ネットワーク共有上のリンク / 再解析ポイントの削除は未対応です".into()
            }
            DeleteReason::CapabilityUnavailable => {
                "この環境では削除能力を確認できないため、削除を中止しました".into()
            }
            DeleteReason::FileIdUnavailable => {
                "削除対象のファイル識別情報を取得できないため、削除を中止しました".into()
            }
            DeleteReason::Replaced => {
                "走査時から対象が置き換わっています (削除を中止しました)".into()
            }
            DeleteReason::BecameLink => "対象がリンクに変わっています (削除を中止しました)".into(),
            DeleteReason::BecameNotLink => {
                "対象がリンクではなくなっています (削除を中止しました)".into()
            }
            DeleteReason::ProtectedPath { mode, path } => {
                format!("保護対象のパスです ({mode}): {}", path.display())
            }
            DeleteReason::ProtectedHomeRoot { path } => {
                format!("ホームディレクトリ本体は削除できません: {}", path.display())
            }
            DeleteReason::ProtectedLinkParentUnknown => {
                "リンクの親ディレクトリを判定できません".into()
            }
            DeleteReason::ProtectedLinkNameUnknown => "リンク名を判定できません".into(),
            DeleteReason::ProtectedLinkParentFailed { source } => {
                format!(
                    "リンクの親ディレクトリを確認できません: {}",
                    source.message()
                )
            }
            DeleteReason::ProtectedStatFailed { source } => {
                format!("保護対象かを確認できません: {}", source.message())
            }
            DeleteReason::ProtectedAbsoluteFailed { source } => {
                format!("パスを絶対パスにできません: {}", source.message())
            }
            DeleteReason::ProtectedNormalizeFailed => "パスを正規化できません".into(),
            DeleteReason::ParentIdentityMissing => {
                "親ディレクトリの識別情報を取得できなかったため、削除を中止しました".into()
            }
            DeleteReason::ParentIdentityMismatch => {
                "親ディレクトリが走査時から置き換わっているため、削除を中止しました".into()
            }
            DeleteReason::ParentHandleUnavailable { source } => format!(
                "親ディレクトリのハンドルを取得できないため、削除を中止しました: {}",
                source.message()
            ),
            DeleteReason::ParentInfoUnavailable { source } => format!(
                "親ディレクトリの情報を取得できないため、削除を中止しました: {}",
                source.message()
            ),
            DeleteReason::KindNotDir => "対象がフォルダではなくなっています".into(),
            DeleteReason::KindNotFile => {
                "対象がフォルダに変わっています (削除を中止しました)".into()
            }
            DeleteReason::KindNotSpecial => "対象の種類が変わっています (削除を中止しました)".into(),
            DeleteReason::ReparseInDirPath => {
                "リンク / 再解析ポイントは通常のフォルダ削除では削除できません".into()
            }
            DeleteReason::NotEmpty => {
                "フォルダが空ではないため削除しませんでした (表示されていない項目を含む可能性があります)"
                    .into()
            }
            DeleteReason::MountBusy => {
                "マウントポイントまたは使用中のため削除しませんでした".into()
            }
            DeleteReason::ReadOnlyFilesystem => {
                "読み取り専用ファイルシステムのため削除しませんでした".into()
            }
            DeleteReason::AlreadyGone { source } => format!(
                "対象は既に存在しません。他のプロセスが削除した可能性があります: {}",
                source.message()
            ),
            DeleteReason::RemoveFailed { source } => {
                format!("削除に失敗: {}", source.message())
            }
            DeleteReason::HandleUnavailable { source } => format!(
                "削除用ハンドルを取得できないため、削除を中止しました: {}",
                source.message()
            ),
            DeleteReason::HandleInfoUnavailable { source } => format!(
                "削除対象のファイル情報を取得できないため、削除を中止しました: {}",
                source.message()
            ),
            DeleteReason::FsNameUnavailable { source } => format!(
                "ファイルシステムを確認できないため、削除を中止しました: {}",
                source.message()
            ),
            DeleteReason::ReparsePoint => {
                "対象がリンク / 再解析ポイントのため、削除を中止しました".into()
            }
            DeleteReason::ReadOnly => {
                "読み取り専用ファイルは削除できません (属性は変更しません)".into()
            }
            DeleteReason::HardLinked { links } => {
                format!("ハードリンク数が {links} のため、削除を中止しました")
            }
            DeleteReason::UnsupportedFs { fs } => {
                format!("このファイルシステムでは削除できません: {fs}")
            }
            DeleteReason::DispositionFailed { source, close } => {
                let mut message = format!("削除指示に失敗しました: {}", source.message());
                if let Some(close) = close {
                    message.push_str(&format!(
                        " / ハンドルの解放にも失敗しました: {}",
                        close.message()
                    ));
                }
                message
            }
            DeleteReason::CloseFailed { source } => format!(
                "削除指示は成功しましたが、ハンドルの解放に失敗しました。ファイルの状態を確認できません: {}",
                source.message()
            ),
            DeleteReason::StatusCheckFailed { source } => format!(
                "削除指示は成功しましたが、対象パスの状態を確認できません: {}",
                source.message()
            ),
            DeleteReason::DeleteStatusUnknown { detail } => {
                format!("削除指示は成功しましたが、最終状態を確認できません: {}", detail.message())
            }
            DeleteReason::LinkHandleUnavailable { source } => format!(
                "リンクの削除用ハンドルを取得できないため、削除を中止しました: {}",
                source.message()
            ),
            DeleteReason::LinkInfoUnavailable { source } => format!(
                "リンクのファイル情報を取得できないため、削除を中止しました: {}",
                source.message()
            ),
            DeleteReason::LinkTagUnavailable { source } => format!(
                "リンクの再解析情報を取得できないため、削除を中止しました: {}",
                source.message()
            ),
            DeleteReason::NotReparsePoint => {
                "対象がリンク / 再解析ポイントではないため、削除を中止しました".into()
            }
            DeleteReason::LinkDirectoryMismatch => {
                "リンクの DIRECTORY 属性が一致しないため、削除を中止しました".into()
            }
            DeleteReason::LinkKindMismatch => {
                "走査時の種別とリンクの DIRECTORY 属性が一致しないため、削除を中止しました".into()
            }
            DeleteReason::LinkReadOnly => {
                "読み取り専用のリンクは削除できません (属性は変更しません)".into()
            }
            DeleteReason::LinkHardLinked { links } => {
                format!("ハードリンク数が {links} のリンクは削除できません")
            }
            DeleteReason::LinkUnsupportedFs { fs } => {
                format!("このファイルシステム上のリンクは削除できません: {fs}")
            }
            DeleteReason::JunctionNotDirectory => {
                "ジャンクションの DIRECTORY 属性がないため、削除を中止しました".into()
            }
            DeleteReason::UnknownReparseTag { tag } => {
                format!("未対応の再解析ポイント (タグ {tag:#010x}) のため、削除を中止しました")
            }
            DeleteReason::LinkDispositionFailed { source, close } => {
                let mut message = format!("リンクの削除指示に失敗しました: {}", source.message());
                if let Some(close) = close {
                    message.push_str(&format!(
                        " / ハンドルの解放にも失敗しました: {}",
                        close.message()
                    ));
                }
                message
            }
            DeleteReason::LinkCloseFailed { source } => format!(
                "リンクの削除指示は成功しましたが、ハンドルの解放に失敗しました。リンクの状態を確認できません: {}",
                source.message()
            ),
        }
    }
}

/// 削除処理の結果。安全性条件を満たさない場合と、実行して失敗した場合、
/// 最終状態を確定できない場合を区別する。
///
/// ペイロードは `DeleteReason` に型付き化した (A案)。移行ガイド:
/// `Refused(String)` 等の構築は `Refused(DeleteReason::...)` への変更が必要。
/// 判定ロジック (削除可否・状態) は型化前後で不変である。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteError {
    /// 安全性条件を満たさず、削除処理を実行していない。
    Refused(DeleteReason),
    /// 削除処理を実行したが、失敗を確認できた。
    Failed(DeleteReason),
    /// 複数対象のうち一部だけ削除された。0.5.x では発生しない。
    Partial(DeleteReason),
    /// 削除指示後の状態を確定できない。
    Unknown(DeleteReason),
}

impl DeleteError {
    /// 削除の状態。
    pub fn state(&self) -> DeleteState {
        match self {
            DeleteError::Refused(_) => DeleteState::Refused,
            DeleteError::Failed(_) => DeleteState::Failed,
            DeleteError::Partial(_) => DeleteState::Partial,
            DeleteError::Unknown(reason) => match reason {
                // 削除要求後に同じ FileId が残っている / 保留中と確認できた
                // 場合は、単なる Unknown ではなく PendingDelete として扱う。
                DeleteReason::DeleteStatusUnknown {
                    detail: DeleteStatusDetail::SameFileId | DeleteStatusDetail::PendingDelete,
                } => DeleteState::PendingDelete,
                _ => DeleteState::Unknown,
            },
        }
    }

    /// 正本 (日本語) の文言。
    ///
    /// Locale に依存しない固定文言。Locale 別の表示は l10n (`crate::l10n`) が担当する。
    /// JSON には出力しない。
    pub fn message(&self) -> String {
        match self {
            DeleteError::Refused(reason)
            | DeleteError::Failed(reason)
            | DeleteError::Partial(reason)
            | DeleteError::Unknown(reason) => reason.message(),
        }
    }

    /// 理由の詳細。
    pub fn reason(&self) -> &DeleteReason {
        match self {
            DeleteError::Refused(reason)
            | DeleteError::Failed(reason)
            | DeleteError::Partial(reason)
            | DeleteError::Unknown(reason) => reason,
        }
    }

    /// 安定した reason code (英語のスネークケース)。
    ///
    /// dskr 独自の識別子であり、OS のエラーコードとは別物。
    pub fn code(&self) -> &'static str {
        self.reason().code()
    }

    /// メッセージに指定した文字列が含まれるか。テストと表示用。
    pub fn contains(&self, needle: &str) -> bool {
        self.message().contains(needle)
    }

    fn refused(reason: DeleteReason) -> Self {
        DeleteError::Refused(reason)
    }

    fn failed(reason: DeleteReason) -> Self {
        DeleteError::Failed(reason)
    }

    #[allow(dead_code)]
    fn unknown(reason: DeleteReason) -> Self {
        DeleteError::Unknown(reason)
    }
}

impl fmt::Display for DeleteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for DeleteError {}

/// Windows の長いパスでも削除できるように変換する。
fn deletable_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        crate::path::to_extended(path)
    }
    #[cfg(not(windows))]
    {
        path.to_path_buf()
    }
}

/// 削除確認で「隠しファイル / フォルダ」と表示するための判定。
///
/// 走査と同じ基準 (名前のドット始まり、Windows の HIDDEN / SYSTEM 属性、
/// macOS の UF_HIDDEN) を使う。属性を取得できない場合は false とし、
/// 削除の可否判定には影響させない。
pub(crate) fn is_hidden_target(path: &Path) -> bool {
    if path.file_name().is_some_and(platform::is_hidden_name) {
        return true;
    }
    fs::symlink_metadata(deletable_path(path))
        .map(|md| platform::has_hidden_or_system_attribute(&md))
        .unwrap_or(false)
}

/// 種別に対応する削除操作。リンク / 特殊ファイルは通常ファイルと同じ
/// 葉ノード削除として扱う。
pub(crate) fn operation_for_kind(kind: NodeKind) -> DeleteOperation {
    match kind {
        NodeKind::File | NodeKind::Other => DeleteOperation::File,
        NodeKind::Dir | NodeKind::Blocked => DeleteOperation::EmptyDir,
    }
}

/// 現在の能力で指定操作を許可してよいか確認する。
///
/// ネットワーク / 未知の環境は、対象が存在し ID が一致していても拒否する。
fn ensure_capability(
    path: &Path,
    kind: NodeKind,
    link_like: bool,
    allow_network: bool,
) -> Result<(), DeleteError> {
    let capabilities = DeleteCapabilities::for_target_with_policy(path, link_like, allow_network);
    if capabilities.allows(operation_for_kind(kind)) {
        return Ok(());
    }
    let reason = if capabilities.scope == CapabilityScope::NetworkShare {
        DeleteReason::NetworkDeleteDisabled
    } else {
        DeleteReason::CapabilityUnavailable
    };
    Err(DeleteError::refused(reason))
}

/// 親ディレクトリの同一性を確認する。
///
/// 走査時に記録した親の FileId と、削除時の親を照合する。Windows は親を
/// ハンドルで開き、再解析ポイントでないことを確認する。Unix は
/// `symlink_metadata` によるベストエフォート判定である。
fn verify_parent_identity(path: &Path, expected: FileId) -> Result<(), DeleteError> {
    if !expected.is_known() {
        return Err(DeleteError::refused(DeleteReason::ParentIdentityMissing));
    }
    let Some(parent) = path.parent() else {
        return Err(DeleteError::refused(DeleteReason::ParentIdentityMissing));
    };
    verify_parent_handle(parent, expected)
}

#[cfg(windows)]
fn verify_parent_handle(parent: &Path, expected: FileId) -> Result<(), DeleteError> {
    let parent_path = deletable_path(parent);
    let wide = to_wide(&parent_path);
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE || raw.is_null() {
        return Err(DeleteError::refused(
            DeleteReason::ParentHandleUnavailable {
                source: OsError::from_raw(last_error()),
            },
        ));
    }
    let mut handle = DeleteHandle::new(raw);

    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(handle.raw(), &mut info) } == 0 {
        let code = last_error();
        let _ = handle.close();
        return Err(DeleteError::refused(DeleteReason::ParentInfoUnavailable {
            source: OsError::from_raw(code),
        }));
    }

    let is_dir = info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0;
    let is_reparse = info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
    let identity_ok = match expected.source {
        IdentitySource::WindowsFileId128 => match platform::file_id_128_from_handle(handle.raw()) {
            Ok(id) => id.volume == expected.volume && id.index == expected.index,
            Err(code) => {
                return Err(DeleteError::refused(DeleteReason::ParentInfoUnavailable {
                    source: OsError::from_raw(code),
                }));
            }
        },
        IdentitySource::WindowsFileIndex64 => platform::file_id_64_from_info(&info)
            .is_some_and(|id| id.volume == expected.volume && id.index == expected.index),
        IdentitySource::UnixDevIno | IdentitySource::Unknown => false,
    };
    let mismatch = !is_dir || is_reparse || !identity_ok;

    let result = if mismatch {
        Err(DeleteError::refused(DeleteReason::ParentIdentityMismatch))
    } else {
        Ok(())
    };
    match handle.close() {
        Ok(()) => result,
        Err(code) => Err(DeleteError::refused(DeleteReason::ParentInfoUnavailable {
            source: OsError::from_raw(code),
        })),
    }
}

#[cfg(not(windows))]
fn verify_parent_handle(parent: &Path, expected: FileId) -> Result<(), DeleteError> {
    let parent_path = deletable_path(parent);
    let md = fs::symlink_metadata(&parent_path).map_err(|e| {
        DeleteError::refused(DeleteReason::ParentInfoUnavailable {
            source: OsError::from_io(&e),
        })
    })?;
    if !md.file_type().is_dir() {
        return Err(DeleteError::refused(DeleteReason::ParentIdentityMismatch));
    }
    let Some(id) = platform::file_id(&md, &parent_path, false) else {
        return Err(DeleteError::refused(DeleteReason::ParentIdentityMismatch));
    };
    if id != expected {
        return Err(DeleteError::refused(DeleteReason::ParentIdentityMismatch));
    }
    Ok(())
}

/// 削除前の検証だけを行い、実際に削除する種別を返す。
///
/// 走査時の ID と現在の ID が一致しない場合、どちらかが取得できない場合は
/// エラーにする。確認ダイアログを開く前の事前チェックにも使う。
pub fn check_target(
    path: &Path,
    kind: NodeKind,
    expected: FileId,
    expected_link_like: bool,
    through_link: bool,
) -> Result<NodeKind, DeleteError> {
    check_target_with_parent(path, kind, expected, expected_link_like, through_link, None)
}

/// 親ディレクトリの識別情報も含めて削除前の検証を行う。
///
/// `parent_expected` が `Some` のとき、走査時に記録した親の FileId と
/// 削除時の親を照合する。`None` は互換用で、親の照合を行わない。
pub fn check_target_with_parent(
    path: &Path,
    kind: NodeKind,
    expected: FileId,
    expected_link_like: bool,
    through_link: bool,
    parent_expected: Option<FileId>,
) -> Result<NodeKind, DeleteError> {
    check_target_with_options(
        path,
        kind,
        expected,
        expected_link_like,
        through_link,
        parent_expected,
        false,
    )
}

/// 親ディレクトリとネットワーク削除ポリシーを含めて削除前の検証を行う。
///
/// `allow_network` は `--allow-network-delete` の明示 opt-in に対応する。
pub fn check_target_with_options(
    path: &Path,
    kind: NodeKind,
    expected: FileId,
    expected_link_like: bool,
    through_link: bool,
    parent_expected: Option<FileId>,
    allow_network: bool,
) -> Result<NodeKind, DeleteError> {
    if through_link {
        return Err(DeleteError::refused(DeleteReason::ThroughLink));
    }
    // ネットワーク上の削除は opt-in がない限り無効。確認ダイアログを開く前の
    // stat も行わない。
    #[cfg(windows)]
    if !allow_network && platform::is_network_path(path) {
        return Err(DeleteError::refused(DeleteReason::NetworkDeleteDisabled));
    }
    // ネットワーク上のリンク / 再解析ポイント削除は未対応。確認画面を開く前に
    // 拒否し、path-based 削除へ流れないようにする。
    #[cfg(windows)]
    if allow_network && expected_link_like && platform::is_network_path(path) {
        return Err(DeleteError::refused(DeleteReason::NetworkLinkUnsupported));
    }
    let (effective, _) = verify_target(path, kind, expected, expected_link_like)?;
    ensure_capability(path, effective, expected_link_like, allow_network)?;
    if let Some(parent) = parent_expected {
        verify_parent_identity(path, parent)?;
    }
    Ok(effective)
}

/// 対象を検証し、削除に使う種別とメタデータを返す。
///
/// ファイル種別だけでなく、走査時に記録したファイル ID を再取得して照合する。
/// ID の取得・照合に失敗した場合は、意図しない削除を避けるため必ず拒否する。
fn verify_target(
    path: &Path,
    kind: NodeKind,
    expected: FileId,
    expected_link_like: bool,
) -> Result<(NodeKind, fs::Metadata), DeleteError> {
    let fs_path = deletable_path(path);
    let md = fs::symlink_metadata(&fs_path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            DeleteError::refused(DeleteReason::NotFound {
                path: path.display().to_string(),
            })
        } else {
            DeleteError::refused(DeleteReason::StatFailed {
                source: OsError::from_io(&e),
            })
        }
    })?;
    let ft = md.file_type();
    let link_like = ft.is_symlink() || platform::is_reparse_point(&md);

    if !expected.is_known() {
        return Err(DeleteError::refused(DeleteReason::ScanFileIdMissing));
    }
    let Some(current) = platform::file_id_with_source(&md, &fs_path, link_like, expected.source)
    else {
        return Err(DeleteError::refused(DeleteReason::FileIdUnavailable));
    };
    if current != expected {
        return Err(DeleteError::refused(DeleteReason::Replaced));
    }
    if link_like != expected_link_like {
        return Err(DeleteError::refused(if link_like {
            DeleteReason::BecameLink
        } else {
            DeleteReason::BecameNotLink
        }));
    }

    // ネットワーク / Unknown は上の ID 検査で拒否済み。ここではローカルと
    // 確認できた対象だけを canonicalize し、保護パスを判定する。
    protected::check_protected_path(path, link_like).map_err(DeleteError::Refused)?;

    // リンク・ジャンクションは、記録上の種別にかかわらずリンク自身だけを消す。
    // 走査後に通常ファイルからリンクへ変わった場合は、上の ID 照合で拒否される。
    let effective = if link_like {
        NodeKind::Other
    } else {
        match kind {
            NodeKind::Dir => {
                if !ft.is_dir() {
                    return Err(DeleteError::refused(DeleteReason::KindNotDir));
                }
                NodeKind::Dir
            }
            NodeKind::File => {
                if ft.is_dir() {
                    return Err(DeleteError::refused(DeleteReason::KindNotFile));
                }
                NodeKind::File
            }
            NodeKind::Blocked => {
                if !ft.is_dir() {
                    return Err(DeleteError::refused(DeleteReason::KindNotDir));
                }
                NodeKind::Blocked
            }
            NodeKind::Other => {
                // 特殊ファイルが通常ファイルに置き換わった場合は削除しない。
                // ディレクトリは、リンク追従の重複として Other になった実体を
                // 空のときだけ削除できる既存動作を維持する。
                if ft.is_file() {
                    return Err(DeleteError::refused(DeleteReason::KindNotSpecial));
                }
                NodeKind::Other
            }
        }
    };
    Ok((effective, md))
}

/// 選択された項目を削除する。`kind` は走査時に記録した種別。
///
/// - Windows の通常ファイル: 同一ハンドルで検証して disposition を設定
/// - ファイル (Windows 以外): ファイルを削除
/// - フォルダ: 空のときだけ削除する (再帰削除はしない)
/// - リンク / ジャンクション / 特殊ファイル: リンク先を辿らず実体だけ削除
///
/// 走査後に種類やファイル ID が変わっていた場合は、意図しない削除を避けるため
/// エラーにする。`remove_dir_all` は使わない。
pub fn remove_target(
    path: &Path,
    kind: NodeKind,
    expected: FileId,
    expected_link_like: bool,
    through_link: bool,
) -> Result<(), DeleteError> {
    remove_target_with_parent(path, kind, expected, expected_link_like, through_link, None)
}

/// 親ディレクトリの識別情報も含めて対象を削除する。
///
/// `parent_expected` が `Some` のとき、走査時に記録した親の FileId と
/// 削除時の親を照合する。`None` は互換用で、親の照合を行わない。
pub fn remove_target_with_parent(
    path: &Path,
    kind: NodeKind,
    expected: FileId,
    expected_link_like: bool,
    through_link: bool,
    parent_expected: Option<FileId>,
) -> Result<(), DeleteError> {
    remove_target_with_options(
        path,
        kind,
        expected,
        expected_link_like,
        through_link,
        parent_expected,
        false,
    )
}

/// 親ディレクトリとネットワーク削除ポリシーを含めて対象を削除する。
///
/// `allow_network` は `--allow-network-delete` の明示 opt-in に対応する。
/// リンク / 特殊ファイル / 非 NTFS のパスベース経路はネットワークで許可しない。
pub fn remove_target_with_options(
    path: &Path,
    kind: NodeKind,
    expected: FileId,
    expected_link_like: bool,
    through_link: bool,
    parent_expected: Option<FileId>,
    allow_network: bool,
) -> Result<(), DeleteError> {
    #[cfg(windows)]
    let recorded_kind = kind;
    if through_link {
        return Err(DeleteError::refused(DeleteReason::ThroughLink));
    }
    // ネットワーク上の削除は opt-in がない限り無効。対象種別にかかわらず、
    // パス解決より前に拒否して不要なネットワークアクセスを行わない。
    #[cfg(windows)]
    if !allow_network && platform::is_network_path(path) {
        return Err(DeleteError::refused(DeleteReason::NetworkDeleteDisabled));
    }
    // ネットワーク上のリンク / 再解析ポイント削除は未対応。path-based 削除へ
    // フォールバックしないよう、対象を開く前に拒否する。
    #[cfg(windows)]
    if allow_network && expected_link_like && platform::is_network_path(path) {
        return Err(DeleteError::refused(DeleteReason::NetworkLinkUnsupported));
    }
    probe_pause("before-verify");
    let (kind, md) = verify_target(path, kind, expected, expected_link_like)?;
    ensure_capability(path, kind, expected_link_like, allow_network)?;
    if let Some(parent) = parent_expected {
        verify_parent_identity(path, parent)?;
    }

    // Phase 2-C: Windows のリンク / ジャンクションは、リンク自身の
    // ハンドルを開いて検証・削除する。リンク先は開かない。
    #[cfg(windows)]
    if expected_link_like {
        return remove_link_by_handle(path, expected, recorded_kind);
    }

    // Phase 2-B: Windows の通常ファイルだけをハンドルベースで削除する。
    // 対象外の種別は従来の削除経路を維持する。
    #[cfg(windows)]
    if kind == NodeKind::File && !expected_link_like {
        return remove_file_by_handle_impl(path, expected, allow_network);
    }

    // Phase 2: Windows のローカル NTFS / ReFS 空ディレクトリは、同一ハンドルで
    // 検証して disposition を設定する。それ以外の FS は、走査時の FileId と
    // ハンドルの対応をまだ検証していないため、従来の非再帰 rmdir を
    // 能力選択として使う。ハンドル削除の失敗後にこの経路へ切り替えるのでは
    // ない (フォールバック禁止)。
    #[cfg(windows)]
    if matches!(kind, NodeKind::Dir | NodeKind::Blocked)
        && !platform::is_network_path(path)
        && platform::filesystem_name(path).is_some_and(|name| HandleFsPolicy::Local.allows(&name))
    {
        return remove_empty_dir_by_handle_impl(path, expected, allow_network);
    }

    // ネットワーク上でハンドルベース削除の対象外になった種別は、
    // path-based 削除へフォールバックしない。FS 名が取得でき、ネットワーク
    // 方針で許可されない FS と確認できる場合は UnsupportedFs で拒否する。
    #[cfg(windows)]
    if allow_network && platform::is_network_path(path) {
        if let Some(fs) = platform::filesystem_name(path) {
            if !HandleFsPolicy::NetworkServerEnforced.allows(&fs) {
                return Err(DeleteError::refused(DeleteReason::UnsupportedFs { fs }));
            }
        }
        return Err(DeleteError::refused(DeleteReason::CapabilityUnavailable));
    }

    // 再解析ポイントが通常のディレクトリ経路に流れ込んだ場合は削除しない。
    if platform::is_reparse_point(&md) {
        return Err(DeleteError::refused(DeleteReason::ReparseInDirPath));
    }

    let fs_path = deletable_path(path);

    // マウントポイントは OS の rmdir が EBUSY を返す前に明確に拒否する。
    // 親ディレクトリの権限が不足している環境でも理由を一定にする。
    if kind == NodeKind::Dir && platform::is_mount_point(&fs_path) {
        return Err(DeleteError::refused(DeleteReason::MountBusy));
    }

    // 読み取り専用マウントでは削除 API を呼ばずに拒否する。対象がリンクの
    // 場合にリンク先の FS を誤って見ないよう、親ディレクトリの FS を使う。
    let ro_check = path.parent().unwrap_or(path);
    if platform::is_read_only_fs(ro_check) {
        return Err(DeleteError::refused(DeleteReason::ReadOnlyFilesystem));
    }

    match kind {
        NodeKind::Dir | NodeKind::Blocked => remove_empty_dir_for_target(&fs_path, expected),
        NodeKind::File => fs::remove_file(&fs_path).map_err(map_remove_file_error),
        NodeKind::Other => {
            // リンク追従の重複などで実ディレクトリが Other として残った場合も、
            // Windows では空ディレクトリ削除の状態確認を通す。
            #[cfg(windows)]
            if !platform::is_reparse_point(&md) && md.file_type().is_dir() {
                return remove_empty_dir_for_target(&fs_path, expected);
            }
            remove_link_or_leaf(&fs_path, &md)
        }
    }
}

/// 空のディレクトリだけを削除する。
///
/// `remove_dir` は非再帰なので、非空ディレクトリ、マウントポイント、
/// マウント境界を含むディレクトリは OS が拒否する。これにより、
/// スキャン時に見えていないマウントや隠しファイルへ削除範囲が広がらない。
fn remove_empty_dir(path: &Path) -> Result<(), DeleteError> {
    match fs::remove_dir(path) {
        Ok(()) => Ok(()),
        Err(e) if is_dir_not_empty(&e) => Err(DeleteError::refused(DeleteReason::NotEmpty)),
        Err(e) if is_mount_busy(&e) => Err(DeleteError::refused(DeleteReason::MountBusy)),
        Err(e) => Err(map_remove_file_error(e)),
    }
}

/// 空ディレクトリ削除の結果を確認する。
///
/// Windows では `RemoveDirectoryW` が成功しても、他のハンドルが開いている
/// 場合は delete-pending になることがある。そのため、削除後に新しい
/// ハンドルで状態を確認する。Unix は `rmdir` の成功をそのまま完了とする。
#[cfg(windows)]
fn remove_empty_dir_for_target(path: &Path, expected: FileId) -> Result<(), DeleteError> {
    remove_empty_dir(path)?;
    verify_deleted_status(path, expected, false, Some(true))
}

#[cfg(not(windows))]
fn remove_empty_dir_for_target(path: &Path, _expected: FileId) -> Result<(), DeleteError> {
    remove_empty_dir(path)
}

fn map_remove_file_error(e: std::io::Error) -> DeleteError {
    #[cfg(unix)]
    if e.raw_os_error() == Some(libc::EROFS) {
        return DeleteError::refused(DeleteReason::ReadOnlyFilesystem);
    }
    #[cfg(windows)]
    if e.raw_os_error() == Some(ERROR_WRITE_PROTECT) {
        return DeleteError::refused(DeleteReason::ReadOnlyFilesystem);
    }
    if e.kind() == std::io::ErrorKind::NotFound {
        DeleteError::failed(DeleteReason::AlreadyGone {
            source: OsError::from_io(&e),
        })
    } else {
        DeleteError::failed(DeleteReason::RemoveFailed {
            source: OsError::from_io(&e),
        })
    }
}

fn is_dir_not_empty(e: &std::io::Error) -> bool {
    if e.kind() == std::io::ErrorKind::DirectoryNotEmpty {
        return true;
    }
    match e.raw_os_error() {
        #[cfg(unix)]
        Some(code) => code == libc::ENOTEMPTY || code == libc::EEXIST,
        #[cfg(windows)]
        Some(code) => code == ERROR_DIR_NOT_EMPTY,
        _ => false,
    }
}

fn is_mount_busy(e: &std::io::Error) -> bool {
    match e.raw_os_error() {
        #[cfg(unix)]
        Some(code) => code == libc::EBUSY,
        #[cfg(windows)]
        Some(code) => code == ERROR_BUSY,
        _ => false,
    }
}

/// ハンドルベース削除を許可するファイルシステム方針。
///
/// ローカルでは NTFS / ReFS / exFAT / FAT32 を許可する。ネットワーク共有では
/// 従来どおり NTFS だけを許可し、ReFS / exFAT / FAT32 共有は拒否する。
#[cfg(windows)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HandleFsPolicy {
    Local,
    NetworkServerEnforced,
}

#[cfg(windows)]
impl HandleFsPolicy {
    /// 実際のパスがネットワーク上かを判定して方針を選ぶ。
    ///
    /// `allow_network` は呼び出し可否のゲートであり、ローカル / ネットワークの
    /// 分類には使わない (プローブはローカル ReFS にも使われるため)。
    fn for_path(path: &Path) -> Self {
        if platform::is_network_path(path) {
            Self::NetworkServerEnforced
        } else {
            Self::Local
        }
    }

    /// 通常の削除で許可する FS 名か。
    fn allows(self, fs_name: &str) -> bool {
        let kind = platform::LocalFsKind::from_name(fs_name);
        match self {
            Self::Local => kind.supports_local_handle_delete(),
            Self::NetworkServerEnforced => kind.supports_network_handle_delete(),
        }
    }

    /// リンク削除で許可する FS 名か。リンクはネットワークで許可しない。
    fn allows_link(self, fs_name: &str) -> bool {
        self == Self::Local
            && platform::LocalFsKind::from_name(fs_name).supports_local_link_delete()
    }

    /// ローカル ReFS のように 128-bit 取得源を必須とする FS か。
    /// exFAT / FAT32 は 64-bit file index を取得源付きで照合する。
    fn requires_128_bit_identity(self, fs_name: &str) -> bool {
        self == Self::Local && platform::LocalFsKind::from_name(fs_name).is_refs()
    }
}

/// 読み取り専用ボリュームでは削除用ハンドルを開く前に拒否する。
#[cfg(windows)]
fn reject_read_only_volume(check_path: &Path) -> Result<(), DeleteError> {
    if platform::is_read_only_fs(check_path) {
        Err(DeleteError::refused(DeleteReason::ReadOnlyFilesystem))
    } else {
        Ok(())
    }
}

/// disposition 失敗の一部を、path-based 削除と同じ拒否理由へ対応付ける。
#[cfg(windows)]
fn disposition_refusal_reason(code: u32, is_directory: bool) -> Option<DeleteReason> {
    match code as i32 {
        ERROR_WRITE_PROTECT => Some(DeleteReason::ReadOnlyFilesystem),
        ERROR_DIR_NOT_EMPTY if is_directory => Some(DeleteReason::NotEmpty),
        ERROR_BUSY if is_directory => Some(DeleteReason::MountBusy),
        _ => None,
    }
}

/// ハンドルから取得した同一性情報を、走査時の FileId と照合する。
#[cfg(windows)]
fn validate_handle_identity(
    info: &BY_HANDLE_FILE_INFORMATION,
    actual_128: Option<FileId>,
    expected: FileId,
) -> Result<(), DeleteReason> {
    if !expected.is_known() {
        return Err(DeleteReason::ScanFileIdMissing);
    }
    let actual = match expected.source {
        IdentitySource::WindowsFileId128 => actual_128.ok_or(DeleteReason::Replaced)?,
        IdentitySource::WindowsFileIndex64 => {
            platform::file_id_64_from_info(info).ok_or(DeleteReason::Replaced)?
        }
        IdentitySource::UnixDevIno | IdentitySource::Unknown => {
            return Err(DeleteReason::Replaced);
        }
    };
    if actual.volume != expected.volume || actual.index != expected.index {
        return Err(DeleteReason::Replaced);
    }
    Ok(())
}

/// ハンドルベース削除の対象検証。
///
/// 実際の削除を行う前に、同じハンドルから取得した情報だけを使って
/// FileId・種別・属性・ハードリンク数・ファイルシステムを確認する。
#[cfg(windows)]
fn validate_handle_info(
    info: &BY_HANDLE_FILE_INFORMATION,
    actual_128: Option<FileId>,
    expected: FileId,
    fs_name: &str,
    policy: HandleFsPolicy,
) -> Result<(), DeleteReason> {
    validate_handle_identity(info, actual_128, expected)?;

    if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        return Err(DeleteReason::KindNotFile);
    }
    if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(DeleteReason::ReparsePoint);
    }
    if info.dwFileAttributes & FILE_ATTRIBUTE_READONLY != 0 {
        return Err(DeleteReason::ReadOnly);
    }
    if info.nNumberOfLinks != 1 {
        return Err(DeleteReason::HardLinked {
            links: info.nNumberOfLinks,
        });
    }
    if !policy.allows(fs_name) {
        return Err(DeleteReason::UnsupportedFs {
            fs: fs_name.to_owned(),
        });
    }
    if policy.requires_128_bit_identity(fs_name)
        && expected.source != IdentitySource::WindowsFileId128
    {
        return Err(DeleteReason::FileIdUnavailable);
    }
    Ok(())
}

/// 空ディレクトリのハンドル検証。
///
/// ファイル用の検証とは異なり、DIRECTORY 属性を要求し、ハードリンク数の
/// 確認は行わない (NTFS / ReFS のディレクトリに通常のハードリンクは作れない)。
#[cfg(windows)]
fn validate_dir_handle_info(
    info: &BY_HANDLE_FILE_INFORMATION,
    actual_128: Option<FileId>,
    expected: FileId,
    fs_name: &str,
    policy: HandleFsPolicy,
) -> Result<(), DeleteReason> {
    validate_handle_identity(info, actual_128, expected)?;

    if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(DeleteReason::KindNotDir);
    }
    if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(DeleteReason::ReparsePoint);
    }
    if info.dwFileAttributes & FILE_ATTRIBUTE_READONLY != 0 {
        return Err(DeleteReason::ReadOnly);
    }
    if !policy.allows(fs_name) {
        return Err(DeleteReason::UnsupportedFs {
            fs: fs_name.to_owned(),
        });
    }
    if policy.requires_128_bit_identity(fs_name)
        && expected.source != IdentitySource::WindowsFileId128
    {
        return Err(DeleteReason::FileIdUnavailable);
    }
    Ok(())
}

/// Windows のエラーを表示用の文字列にする (テストのアサートメッセージ用)。
#[cfg(all(windows, test))]
fn windows_error(code: u32) -> String {
    std::io::Error::from_raw_os_error(code as i32).to_string()
}

#[cfg(windows)]
fn to_wide(path: &Path) -> Vec<u16> {
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(windows)]
fn last_error() -> u32 {
    unsafe { GetLastError() }
}

/// ハンドルの閉鎖を 1 回だけ行うためのガード。
/// 早期 return でもハンドルを解放し、明示 close 後は Drop で再試行しない。
#[cfg(windows)]
struct DeleteHandle(Option<HANDLE>);

#[cfg(windows)]
impl DeleteHandle {
    fn new(handle: HANDLE) -> Self {
        Self(Some(handle))
    }

    fn raw(&self) -> HANDLE {
        self.0.expect("delete handle already closed")
    }

    fn close(&mut self) -> Result<(), u32> {
        match self.0.take() {
            Some(handle) => {
                if unsafe { CloseHandle(handle) } == 0 {
                    Err(last_error())
                } else {
                    Ok(())
                }
            }
            None => Ok(()),
        }
    }
}

#[cfg(windows)]
impl Drop for DeleteHandle {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take() {
            unsafe {
                let _ = CloseHandle(handle);
            }
        }
    }
}

#[cfg(windows)]
fn volume_fs_name(handle: HANDLE) -> Result<String, DeleteReason> {
    let mut serial: u32 = 0;
    let mut max_component: u32 = 0;
    let mut fs_flags: u32 = 0;
    let mut volume_name = [0u16; 64];
    let mut fs_name = [0u16; 64];
    let ok = unsafe {
        GetVolumeInformationByHandleW(
            handle,
            volume_name.as_mut_ptr(),
            volume_name.len() as u32,
            &mut serial,
            &mut max_component,
            &mut fs_flags,
            fs_name.as_mut_ptr(),
            fs_name.len() as u32,
        )
    };
    if ok == 0 {
        return Err(DeleteReason::FsNameUnavailable {
            source: OsError::from_raw(last_error()),
        });
    }
    let len = fs_name
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(fs_name.len());
    Ok(String::from_utf16_lossy(&fs_name[..len]))
}

#[cfg(windows)]
fn set_delete_disposition(handle: HANDLE) -> Result<(), u32> {
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: 1 };
    let ok = unsafe {
        SetFileInformationByHandle(
            handle,
            FileDispositionInfo,
            &disposition as *const _ as *const c_void,
            std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    };
    if ok == 0 {
        Err(last_error())
    } else {
        Ok(())
    }
}

/// 削除後の状態確認で、対象パスを開けなかったときの分類。
///
/// - 最終コンポーネントが存在しない (`ERROR_FILE_NOT_FOUND`) だけを削除完了と
///   する。
/// - 親パスが存在しない (`ERROR_PATH_NOT_FOUND`) は、親の差し替え・移動を
///   含むため削除完了としない。
/// - アクセス拒否・共有違反・ロック違反は pending delete として扱う。
#[cfg(windows)]
fn status_open_failure(code: u32) -> Result<(), DeleteError> {
    match code as i32 {
        ERROR_FILE_NOT_FOUND => Ok(()),
        ERROR_PATH_NOT_FOUND => Err(DeleteError::unknown(DeleteReason::StatusCheckFailed {
            source: OsError::from_raw(code),
        })),
        ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION => {
            Err(DeleteError::unknown(DeleteReason::DeleteStatusUnknown {
                detail: DeleteStatusDetail::PendingDelete,
            }))
        }
        _ => Err(DeleteError::unknown(DeleteReason::StatusCheckFailed {
            source: OsError::from_raw(code),
        })),
    }
}

/// 削除後の最終状態を、新しいハンドルで確認する。
///
/// - 対象パスを開いて `NotFound` の場合だけ削除完了とする。
/// - 削除保留中・共有違反・ロック違反は `PendingDelete` として `Unknown` に
///   する。成功とは扱わない。
/// - 同じ FileId が残っている場合も `PendingDelete` として扱う。
/// - 別の FileId・別の種類に変わっている場合は `Unknown` にする。
///
/// `symlink_metadata` の属性キャッシュに依存せず、新規ハンドルで確認する。
/// TOCTOU を完全には排除しない。
#[cfg(windows)]
fn verify_deleted_status(
    fs_path: &Path,
    expected: FileId,
    expected_link_like: bool,
    expected_dir: Option<bool>,
) -> Result<(), DeleteError> {
    let wide = to_wide(fs_path);
    // 通常ファイルにも OPEN_REPARSE_POINT を付けて、置換後のリンクを
    // リンク自身として開き、種類の変化を検出できるようにする。
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE || raw.is_null() {
        return status_open_failure(last_error());
    }
    let mut handle = DeleteHandle::new(raw);

    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(handle.raw(), &mut info) } == 0 {
        let code = last_error();
        let _ = handle.close();
        return Err(DeleteError::unknown(DeleteReason::StatusCheckFailed {
            source: OsError::from_raw(code),
        }));
    }

    let current_link_like = info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
    let current_dir = info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0;
    let current = match expected.source {
        IdentitySource::WindowsFileId128 => platform::file_id_128_from_handle(handle.raw()).ok(),
        IdentitySource::WindowsFileIndex64 => platform::file_id_64_from_info(&info),
        IdentitySource::UnixDevIno | IdentitySource::Unknown => None,
    };
    let kind_changed = current_link_like != expected_link_like
        || expected_dir.is_some_and(|dir| dir != current_dir);
    let detail = if kind_changed {
        DeleteStatusDetail::KindChanged
    } else {
        match current {
            Some(id) if id == expected => DeleteStatusDetail::SameFileId,
            Some(_) => DeleteStatusDetail::ReplacedFileId,
            None => DeleteStatusDetail::FileIdUnavailable,
        }
    };

    match handle.close() {
        Ok(()) => Err(DeleteError::unknown(DeleteReason::DeleteStatusUnknown {
            detail,
        })),
        // 状態確認用の読み取りハンドルの解放失敗。削除用ハンドルの
        // CloseFailed と混同せず、状態確認失敗として扱う。
        Err(code) => Err(DeleteError::unknown(DeleteReason::StatusCheckFailed {
            source: OsError::from_raw(code),
        })),
    }
}

/// 削除プローブ限定で、指定した段階の処理を一時停止する。
///
/// `DSKR_PROBE_PAUSE_STAGE` が `stage` と一致するとき、ローカルパスの
/// `DSKR_PROBE_PAUSE_FILE` にマーカーを作成し、そのファイルが消えるまで
/// 最大 600 秒待つ。サーバー再起動・フェイルオーバー・共有設定変更中の
/// 削除挙動を手動で確認するためだけに使う。通常ビルドでは何もしない。
fn probe_pause(stage: &str) {
    #[cfg(all(windows, feature = "probe", debug_assertions))]
    {
        use std::time::{Duration, Instant};
        let Some(expected) = std::env::var_os("DSKR_PROBE_PAUSE_STAGE") else {
            return;
        };
        if expected.to_string_lossy() != stage {
            return;
        }
        let Some(marker) = std::env::var_os("DSKR_PROBE_PAUSE_FILE") else {
            return;
        };
        let marker = std::path::PathBuf::from(marker);
        if std::fs::write(&marker, stage.as_bytes()).is_err() {
            return;
        }
        let deadline = Instant::now() + Duration::from_secs(600);
        while marker.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = std::fs::remove_file(&marker);
    }
    #[cfg(not(all(windows, feature = "probe", debug_assertions)))]
    {
        let _ = stage;
    }
}

/// `probe` feature 専用のハンドルベース通常ファイル削除テスト。
///
/// 通常ビルドには公開されない。専用のテスト共有での API 調査だけに使う。
#[cfg(all(windows, feature = "probe", debug_assertions))]
pub fn remove_file_for_probe(path: &Path, expected: FileId) -> Result<(), DeleteError> {
    remove_file_by_handle_impl(path, expected, true)
}

/// Windows の通常ファイルを、同一ハンドルで検証して削除する。
///
/// `CreateFileW` 失敗時も、検証失敗時も、path-based 削除へはフォールバックしない。
/// ネットワークでは読み取り専用属性が観測できた場合だけ拒否し、観測できない
/// 場合はサーバーの ACL / パーミッションに従う (`allow_network` 時)。
#[cfg(windows)]
fn remove_file_by_handle_impl(
    path: &Path,
    expected: FileId,
    allow_network: bool,
) -> Result<(), DeleteError> {
    if !expected.is_known() {
        return Err(DeleteError::refused(DeleteReason::ScanFileIdMissing));
    }
    if !allow_network && platform::is_network_path(path) {
        return Err(DeleteError::refused(DeleteReason::NetworkDeleteDisabled));
    }
    reject_read_only_volume(path.parent().unwrap_or(path))?;

    let fs_path = deletable_path(path);
    let wide = to_wide(&fs_path);
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            DELETE | FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE || raw.is_null() {
        return Err(DeleteError::refused(DeleteReason::HandleUnavailable {
            source: OsError::from_raw(last_error()),
        }));
    }
    let mut handle = DeleteHandle::new(raw);

    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(handle.raw(), &mut info) } == 0 {
        return Err(DeleteError::refused(DeleteReason::HandleInfoUnavailable {
            source: OsError::from_raw(last_error()),
        }));
    }
    let fs_name = volume_fs_name(handle.raw()).map_err(DeleteError::Refused)?;
    let id_128 = if expected.source == IdentitySource::WindowsFileId128 {
        match platform::file_id_128_from_handle(handle.raw()) {
            Ok(id) => Some(id),
            Err(code) => {
                return Err(DeleteError::refused(DeleteReason::HandleInfoUnavailable {
                    source: OsError::from_raw(code),
                }));
            }
        }
    } else {
        None
    };
    validate_handle_info(
        &info,
        id_128,
        expected,
        &fs_name,
        HandleFsPolicy::for_path(path),
    )
    .map_err(DeleteError::Refused)?;

    probe_pause("before-disposition");
    if let Err(code) = set_delete_disposition(handle.raw()) {
        if let Some(reason) = disposition_refusal_reason(code, false) {
            let _ = handle.close();
            return Err(DeleteError::refused(reason));
        }
        let close = handle.close();
        return Err(DeleteError::failed(DeleteReason::DispositionFailed {
            source: OsError::from_raw(code),
            close: close.err().map(OsError::from_raw),
        }));
    }
    probe_pause("after-disposition");

    match handle.close() {
        Ok(()) => {
            probe_pause("after-close");
            verify_deleted_status(&fs_path, expected, false, Some(false))
        }
        Err(code) => Err(DeleteError::unknown(DeleteReason::CloseFailed {
            source: OsError::from_raw(code),
        })),
    }
}

/// `probe` feature と debug ビルド限定の空ディレクトリ削除テスト。
#[cfg(all(windows, feature = "probe", debug_assertions))]
pub fn remove_empty_dir_for_probe(path: &Path, expected: FileId) -> Result<(), DeleteError> {
    remove_empty_dir_by_handle_impl(path, expected, true)
}

/// Windows の空ディレクトリを、同一ハンドルで検証して削除する。
///
/// `FILE_FLAG_BACKUP_SEMANTICS` でディレクトリを開き、
/// `FILE_FLAG_OPEN_REPARSE_POINT` でリンク先を辿らない。非空ディレクトリは
/// OS が `ERROR_DIR_NOT_EMPTY` で拒否する。ハンドル取得失敗時も検証失敗時も、
/// `RemoveDirectoryW` / `fs::remove_dir` のパスベース削除へはフォールバック
/// しない。ネットワークでは読み取り専用属性が観測できた場合だけ拒否する。
#[cfg(windows)]
fn remove_empty_dir_by_handle_impl(
    path: &Path,
    expected: FileId,
    allow_network: bool,
) -> Result<(), DeleteError> {
    if !expected.is_known() {
        return Err(DeleteError::refused(DeleteReason::ScanFileIdMissing));
    }
    if !allow_network && platform::is_network_path(path) {
        return Err(DeleteError::refused(DeleteReason::NetworkDeleteDisabled));
    }
    reject_read_only_volume(path)?;

    let fs_path = deletable_path(path);
    let wide = to_wide(&fs_path);
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            DELETE | FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE || raw.is_null() {
        return Err(DeleteError::refused(DeleteReason::HandleUnavailable {
            source: OsError::from_raw(last_error()),
        }));
    }
    let mut handle = DeleteHandle::new(raw);

    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(handle.raw(), &mut info) } == 0 {
        return Err(DeleteError::refused(DeleteReason::HandleInfoUnavailable {
            source: OsError::from_raw(last_error()),
        }));
    }
    let fs_name = volume_fs_name(handle.raw()).map_err(DeleteError::Refused)?;
    let id_128 = if expected.source == IdentitySource::WindowsFileId128 {
        match platform::file_id_128_from_handle(handle.raw()) {
            Ok(id) => Some(id),
            Err(code) => {
                return Err(DeleteError::refused(DeleteReason::HandleInfoUnavailable {
                    source: OsError::from_raw(code),
                }));
            }
        }
    } else {
        None
    };
    validate_dir_handle_info(
        &info,
        id_128,
        expected,
        &fs_name,
        HandleFsPolicy::for_path(path),
    )
    .map_err(DeleteError::Refused)?;

    probe_pause("before-disposition");
    if let Err(code) = set_delete_disposition(handle.raw()) {
        if let Some(reason) = disposition_refusal_reason(code, true) {
            let _ = handle.close();
            return Err(DeleteError::refused(reason));
        }
        let close = handle.close();
        return Err(DeleteError::failed(DeleteReason::DispositionFailed {
            source: OsError::from_raw(code),
            close: close.err().map(OsError::from_raw),
        }));
    }
    probe_pause("after-disposition");

    match handle.close() {
        Ok(()) => {
            probe_pause("after-close");
            verify_deleted_status(&fs_path, expected, false, Some(true))
        }
        Err(code) => Err(DeleteError::unknown(DeleteReason::CloseFailed {
            source: OsError::from_raw(code),
        })),
    }
}

/// Windows ローカル NTFS / ReFS のリンク / ジャンクションの検証。
///
/// 走査時の `NodeKind::Other` はファイルリンク・ディレクトリリンク・
/// ジャンクションをまとめて表すため、再解析タグと DIRECTORY 属性の
/// 組み合わせが次のいずれかであることを確認する。
///
/// - `IO_REPARSE_TAG_SYMLINK` + DIRECTORY なし (ファイルリンク)
/// - `IO_REPARSE_TAG_SYMLINK` + DIRECTORY あり (ディレクトリリンク)
/// - `IO_REPARSE_TAG_MOUNT_POINT` + DIRECTORY あり (ジャンクション)
///
/// それ以外のタグや組み合わせは、OneDrive プレースホルダ等の未知の
/// 再解析ポイントとして拒否する。
#[cfg(windows)]
fn validate_link_handle_info(
    info: &BY_HANDLE_FILE_INFORMATION,
    tag: &FILE_ATTRIBUTE_TAG_INFO,
    actual_128: Option<FileId>,
    expected: FileId,
    fs_name: &str,
    policy: HandleFsPolicy,
    recorded_kind: NodeKind,
) -> Result<(), DeleteReason> {
    validate_handle_identity(info, actual_128, expected)?;

    let info_reparse = info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
    let tag_reparse = tag.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
    if !info_reparse || !tag_reparse {
        return Err(DeleteReason::NotReparsePoint);
    }

    let info_directory = info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0;
    let tag_directory = tag.FileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0;
    if info_directory != tag_directory {
        return Err(DeleteReason::LinkDirectoryMismatch);
    }

    // `NodeKind::Other` はファイルリンク・ディレクトリリンク・ジャンクションを
    // まとめて表すため、DIRECTORY 属性の期待値を固定しない。`--follow-links`
    // で File / Dir として記録されたリンクは、走査時の種別と矛盾しないことを
    // 追加で確認する。
    let expected_directory = match recorded_kind {
        NodeKind::File => Some(false),
        NodeKind::Dir => Some(true),
        NodeKind::Other | NodeKind::Blocked => None,
    };
    if expected_directory.is_some_and(|expected| expected != info_directory) {
        return Err(DeleteReason::LinkKindMismatch);
    }

    if info.dwFileAttributes & FILE_ATTRIBUTE_READONLY != 0
        || tag.FileAttributes & FILE_ATTRIBUTE_READONLY != 0
    {
        return Err(DeleteReason::LinkReadOnly);
    }
    if info.nNumberOfLinks != 1 {
        return Err(DeleteReason::LinkHardLinked {
            links: info.nNumberOfLinks,
        });
    }
    if !policy.allows_link(fs_name) {
        return Err(DeleteReason::LinkUnsupportedFs {
            fs: fs_name.to_owned(),
        });
    }
    if policy.requires_128_bit_identity(fs_name)
        && expected.source != IdentitySource::WindowsFileId128
    {
        return Err(DeleteReason::FileIdUnavailable);
    }

    match tag.ReparseTag {
        IO_REPARSE_TAG_SYMLINK => {
            // ファイルリンク / ディレクトリリンクの両方を許可する。
            // DIRECTORY 属性とタグ属性の一致は上で確認済み。
        }
        IO_REPARSE_TAG_MOUNT_POINT => {
            if !info_directory {
                return Err(DeleteReason::JunctionNotDirectory);
            }
        }
        other => {
            return Err(DeleteReason::UnknownReparseTag { tag: other });
        }
    }
    Ok(())
}

/// Windows ローカル NTFS のリンク / ジャンクションを、リンク自身の
/// 同一ハンドルで検証して削除する。
///
/// `FILE_FLAG_OPEN_REPARSE_POINT` によりリンク先は開かない。
/// `FILE_FLAG_BACKUP_SEMANTICS` はディレクトリリンク / ジャンクションの
/// ハンドル取得に必要。`CreateFileW` 失敗時も検証失敗時も、
/// path-based 削除へはフォールバックしない。
#[cfg(windows)]
fn remove_link_by_handle(
    path: &Path,
    expected: FileId,
    recorded_kind: NodeKind,
) -> Result<(), DeleteError> {
    if !expected.is_known() {
        return Err(DeleteError::refused(DeleteReason::ScanFileIdMissing));
    }
    if platform::is_network_path(path) {
        return Err(DeleteError::refused(DeleteReason::NetworkLinkUnsupported));
    }
    reject_read_only_volume(path.parent().unwrap_or(path))?;

    let fs_path = deletable_path(path);
    let wide = to_wide(&fs_path);
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            DELETE | FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            std::ptr::null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE || raw.is_null() {
        return Err(DeleteError::refused(DeleteReason::LinkHandleUnavailable {
            source: OsError::from_raw(last_error()),
        }));
    }
    let mut handle = DeleteHandle::new(raw);

    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(handle.raw(), &mut info) } == 0 {
        return Err(DeleteError::refused(DeleteReason::LinkInfoUnavailable {
            source: OsError::from_raw(last_error()),
        }));
    }

    let mut tag: FILE_ATTRIBUTE_TAG_INFO = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle.raw(),
            FileAttributeTagInfo,
            &mut tag as *mut _ as *mut c_void,
            std::mem::size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    };
    if ok == 0 {
        return Err(DeleteError::refused(DeleteReason::LinkTagUnavailable {
            source: OsError::from_raw(last_error()),
        }));
    }

    let fs_name = volume_fs_name(handle.raw()).map_err(DeleteError::Refused)?;
    let id_128 = if expected.source == IdentitySource::WindowsFileId128 {
        match platform::file_id_128_from_handle(handle.raw()) {
            Ok(id) => Some(id),
            Err(code) => {
                return Err(DeleteError::refused(DeleteReason::LinkInfoUnavailable {
                    source: OsError::from_raw(code),
                }));
            }
        }
    } else {
        None
    };
    validate_link_handle_info(
        &info,
        &tag,
        id_128,
        expected,
        &fs_name,
        HandleFsPolicy::for_path(path),
        recorded_kind,
    )
    .map_err(DeleteError::Refused)?;

    if let Err(code) = set_delete_disposition(handle.raw()) {
        if let Some(reason) = disposition_refusal_reason(code, false) {
            let _ = handle.close();
            return Err(DeleteError::refused(reason));
        }
        let close = handle.close();
        return Err(DeleteError::failed(DeleteReason::LinkDispositionFailed {
            source: OsError::from_raw(code),
            close: close.err().map(OsError::from_raw),
        }));
    }

    let expected_dir = match recorded_kind {
        NodeKind::File => Some(false),
        NodeKind::Dir => Some(true),
        NodeKind::Other | NodeKind::Blocked => None,
    };
    match handle.close() {
        Ok(()) => verify_deleted_status(&fs_path, expected, true, expected_dir),
        Err(code) => Err(DeleteError::unknown(DeleteReason::LinkCloseFailed {
            source: OsError::from_raw(code),
        })),
    }
}

/// リンク / ジャンクション / 特殊ファイル自体を削除する。再帰はしない。
#[cfg(windows)]
fn remove_link_or_leaf(path: &Path, md: &fs::Metadata) -> Result<(), DeleteError> {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    if md.file_attributes() & FILE_ATTRIBUTE_DIRECTORY != 0 {
        remove_empty_dir(path)
    } else {
        fs::remove_file(path).map_err(map_remove_file_error)
    }
}

#[cfg(not(windows))]
fn remove_link_or_leaf(path: &Path, md: &fs::Metadata) -> Result<(), DeleteError> {
    // リンクは symlink_metadata 上で is_dir() が false になるため、
    // ここで true になるのは実体のディレクトリ (別FSなどで中身を
    // 走査していない項目) だけ。再帰せず空のときだけ削除する。
    if md.file_type().is_dir() {
        remove_empty_dir(path)
    } else {
        fs::remove_file(path).map_err(map_remove_file_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id_of(path: &Path) -> (FileId, bool) {
        let md = fs::symlink_metadata(path).unwrap();
        let link_like = md.file_type().is_symlink() || platform::is_reparse_point(&md);
        let id = platform::file_id(&md, path, link_like).expect("ファイル ID を取得できる");
        (id, link_like)
    }

    fn parent_id_of(path: &Path) -> FileId {
        id_of(path.parent().expect("親ディレクトリがある")).0
    }

    #[test]
    fn detects_hidden_target_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let visible = dir.path().join("visible.txt");
        let hidden = dir.path().join(".hidden");
        fs::write(&visible, b"x").unwrap();
        fs::write(&hidden, b"x").unwrap();
        assert!(!is_hidden_target(&visible));
        assert!(is_hidden_target(&hidden));
    }

    #[cfg(windows)]
    #[test]
    fn detects_hidden_target_by_windows_attribute() {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{
            SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM,
        };

        let dir = tempfile::tempdir().unwrap();
        for (name, attr) in [
            ("hidden.bin", FILE_ATTRIBUTE_HIDDEN),
            ("system.bin", FILE_ATTRIBUTE_SYSTEM),
        ] {
            let path = dir.path().join(name);
            fs::write(&path, b"x").unwrap();
            let mut wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            let ok = unsafe { SetFileAttributesW(wide.as_mut_ptr(), attr) };
            assert_ne!(ok, 0, "SetFileAttributesW failed for {name}");
            assert!(is_hidden_target(&path), "{name}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn detects_hidden_target_by_macos_flag() {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("flagged.bin");
        fs::write(&path, b"x").unwrap();
        let c_path = CString::new(path.as_os_str().as_bytes()).unwrap();
        let rc = unsafe { libc::chflags(c_path.as_ptr(), 0x8000) }; // UF_HIDDEN
        assert_eq!(rc, 0, "chflags(UF_HIDDEN) failed");
        assert!(is_hidden_target(&path));
    }

    #[test]
    fn removes_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victim.txt");
        fs::write(&file, b"x").unwrap();
        let (id, link_like) = id_of(&file);

        remove_target(&file, NodeKind::File, id, link_like, false).unwrap();
        assert!(!file.exists());
    }

    #[test]
    fn removes_file_with_matching_parent() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victim.txt");
        fs::write(&file, b"x").unwrap();
        let (id, link_like) = id_of(&file);
        let parent = parent_id_of(&file);

        remove_target_with_parent(&file, NodeKind::File, id, link_like, false, Some(parent))
            .unwrap();
        assert!(!file.exists());
    }

    #[test]
    fn refuses_file_with_wrong_parent_id() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victim.txt");
        fs::write(&file, b"x").unwrap();
        let (id, link_like) = id_of(&file);
        let parent = parent_id_of(&file);
        let wrong = FileId {
            index: parent.index.wrapping_add(1).max(1),
            ..parent
        };

        let err =
            remove_target_with_parent(&file, NodeKind::File, id, link_like, false, Some(wrong))
                .unwrap_err();
        assert!(matches!(err, DeleteError::Refused(_)), "{err:?}");
        assert_eq!(err.code(), "parent_identity_mismatch");
        assert!(file.exists());

        let err =
            check_target_with_parent(&file, NodeKind::File, id, link_like, false, Some(wrong))
                .unwrap_err();
        assert_eq!(err.code(), "parent_identity_mismatch");
    }

    #[test]
    fn refuses_file_with_missing_parent_id() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victim.txt");
        fs::write(&file, b"x").unwrap();
        let (id, link_like) = id_of(&file);

        let err = remove_target_with_parent(
            &file,
            NodeKind::File,
            id,
            link_like,
            false,
            Some(FileId::UNKNOWN),
        )
        .unwrap_err();
        assert!(matches!(err, DeleteError::Refused(_)), "{err:?}");
        assert_eq!(err.code(), "parent_identity_missing");
        assert!(file.exists());
    }

    #[test]
    fn removes_empty_directory() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        fs::create_dir_all(&victim).unwrap();
        let (id, link_like) = id_of(&victim);

        remove_target(&victim, NodeKind::Dir, id, link_like, false).unwrap();
        assert!(!victim.exists());
    }

    #[test]
    fn refuses_empty_directory_with_wrong_parent_id() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        fs::create_dir_all(&victim).unwrap();
        let (id, link_like) = id_of(&victim);
        let parent = parent_id_of(&victim);
        let wrong = FileId {
            index: parent.index.wrapping_add(1).max(1),
            ..parent
        };

        let err =
            remove_target_with_parent(&victim, NodeKind::Dir, id, link_like, false, Some(wrong))
                .unwrap_err();
        assert!(matches!(err, DeleteError::Refused(_)), "{err:?}");
        assert_eq!(err.code(), "parent_identity_mismatch");
        assert!(victim.exists());
    }

    #[cfg(windows)]
    #[test]
    fn removes_empty_directory_by_handle() {
        let dir = tempfile::tempdir().unwrap();
        if !platform::filesystem_name(dir.path())
            .is_some_and(|name| HandleFsPolicy::Local.allows(&name))
        {
            // ハンドルベースの空ディレクトリ削除はローカル NTFS / ReFS を対象にする。
            return;
        }
        let victim = dir.path().join("victim");
        fs::create_dir_all(&victim).unwrap();
        let (id, _) = id_of(&victim);

        remove_empty_dir_by_handle_impl(&victim, id, false).unwrap();
        assert!(!victim.exists());
    }

    #[cfg(windows)]
    #[test]
    fn path_based_empty_directory_delete_is_confirmed() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        fs::create_dir_all(&victim).unwrap();
        let (id, _) = id_of(&victim);

        remove_empty_dir_for_target(&victim, id).unwrap();
        assert!(!victim.exists());
    }

    #[cfg(windows)]
    #[test]
    fn refuses_empty_directory_with_wrong_file_id() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        fs::create_dir_all(&victim).unwrap();
        let (id, link_like) = id_of(&victim);
        let wrong = FileId {
            index: id.index.wrapping_add(1).max(1),
            ..id
        };

        let err = remove_target(&victim, NodeKind::Dir, wrong, link_like, false).unwrap_err();
        assert!(matches!(err, DeleteError::Refused(_)), "{err:?}");
        assert!(err.contains("置き換わ"), "{err}");
        assert!(victim.exists());
    }

    #[test]
    fn refuses_non_empty_directory_without_deleting_children() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        fs::create_dir_all(victim.join("nested")).unwrap();
        let child = victim.join("nested").join("a.bin");
        fs::write(&child, b"x").unwrap();
        let (id, link_like) = id_of(&victim);

        let err = remove_target(&victim, NodeKind::Dir, id, link_like, false).unwrap_err();
        assert!(matches!(err, DeleteError::Refused(_)), "{err:?}");
        assert!(err.contains("空ではない"), "{err}");
        assert!(victim.exists());
        assert!(child.exists());
    }

    #[test]
    fn refuses_directory_with_file_added_after_scan() {
        // 走査後に追加されたファイルがあっても、再帰削除はしない。
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        fs::create_dir_all(&victim).unwrap();
        let (id, link_like) = id_of(&victim);
        let added = victim.join("added-after-scan.txt");
        fs::write(&added, b"x").unwrap();

        let err = remove_target(&victim, NodeKind::Dir, id, link_like, false).unwrap_err();
        assert!(matches!(err, DeleteError::Refused(_)), "{err:?}");
        assert!(victim.exists());
        assert!(added.exists());
    }

    #[test]
    fn refuses_directory_with_hidden_child_not_in_tree() {
        // 走査ツリーに出ていない隠しファイル / フォルダも、rmdir が拒否する。
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        fs::create_dir_all(&victim).unwrap();
        let (id, link_like) = id_of(&victim);
        let hidden = victim.join(".hidden");
        fs::write(&hidden, b"x").unwrap();

        let err = remove_target(&victim, NodeKind::Dir, id, link_like, false).unwrap_err();
        assert!(matches!(err, DeleteError::Refused(_)), "{err:?}");
        assert!(victim.exists());
        assert!(hidden.exists());
    }

    #[test]
    fn refuses_through_link_without_deleting() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victim.txt");
        fs::write(&file, b"x").unwrap();
        let (id, link_like) = id_of(&file);

        let err = remove_target(&file, NodeKind::File, id, link_like, true).unwrap_err();
        assert!(matches!(err, DeleteError::Refused(_)), "{err:?}");
        assert!(err.contains("リンク経由"), "{err}");
        assert!(file.exists());
    }

    #[cfg(windows)]
    #[test]
    fn network_paths_are_refused_before_any_access() {
        let path = Path::new(r"\\server\share\missing.txt");
        let err = check_target(path, NodeKind::File, FileId::UNKNOWN, false, false).unwrap_err();
        assert_eq!(err.code(), "network_delete_disabled");
        let err = remove_target(path, NodeKind::File, FileId::UNKNOWN, false, false).unwrap_err();
        assert_eq!(err.code(), "network_delete_disabled");
    }

    #[cfg(windows)]
    #[test]
    fn network_capability_requires_explicit_opt_in() {
        let path = Path::new(r"\\server\share\file.bin");
        let err = ensure_capability(path, NodeKind::File, false, false).unwrap_err();
        assert_eq!(err.code(), "network_delete_disabled");
        let err = ensure_capability(path, NodeKind::Dir, false, false).unwrap_err();
        assert_eq!(err.code(), "network_delete_disabled");

        ensure_capability(path, NodeKind::File, false, true).unwrap();
        ensure_capability(path, NodeKind::Dir, false, true).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn network_link_delete_is_refused_without_access() {
        let path = Path::new(r"\\server\share\link");
        let err = check_target_with_options(
            path,
            NodeKind::File,
            FileId::UNKNOWN,
            true,
            false,
            None,
            true,
        )
        .unwrap_err();
        assert_eq!(err.code(), "network_link_unsupported");

        let err = remove_target_with_options(
            path,
            NodeKind::File,
            FileId::UNKNOWN,
            true,
            false,
            None,
            true,
        )
        .unwrap_err();
        assert_eq!(err.code(), "network_link_unsupported");
    }

    #[cfg(unix)]
    #[test]
    fn refuses_protected_system_path() {
        let path = Path::new("/usr");
        let Ok(md) = fs::symlink_metadata(path) else {
            return;
        };
        let id = platform::file_id(&md, path, false).expect("ID を取得できる");

        let err = check_target(path, NodeKind::Dir, id, false, false).unwrap_err();
        assert!(matches!(err, DeleteError::Refused(_)), "{err:?}");
        assert!(err.contains("保護対象"), "{err}");
    }

    #[test]
    fn missing_target_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.txt");
        let err =
            remove_target(&missing, NodeKind::File, FileId::UNKNOWN, false, false).unwrap_err();
        assert!(err.contains("存在しません"), "{err}");
    }

    #[test]
    fn refuses_recursive_delete_when_kind_changed() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        fs::create_dir_all(victim.join("nested")).unwrap();
        fs::write(victim.join("nested").join("a.bin"), b"x").unwrap();
        let (id, link_like) = id_of(&victim);

        let err = remove_target(&victim, NodeKind::File, id, link_like, false).unwrap_err();
        assert!(err.contains("フォルダ"), "{err}");
        assert!(victim.exists());
    }

    #[cfg(unix)]
    #[test]
    fn removes_symlink_without_following_target() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("keep.txt"), b"keep").unwrap();
        let link = dir.path().join("link");
        symlink(&target, &link).unwrap();
        let (id, link_like) = id_of(&link);

        remove_target(&link, NodeKind::Other, id, link_like, false).unwrap();

        assert!(!link.exists());
        assert!(target.exists());
        assert!(target.join("keep.txt").exists());
    }

    #[test]
    fn refuses_directory_delete_when_target_is_file() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim.txt");
        fs::write(&victim, b"x").unwrap();
        let (id, link_like) = id_of(&victim);

        let err = remove_target(&victim, NodeKind::Dir, id, link_like, false).unwrap_err();
        assert!(err.contains("フォルダではなく"), "{err}");
        assert!(victim.exists());
    }

    #[cfg(unix)]
    #[test]
    fn removes_symlink_recorded_as_file_without_following_target() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        fs::write(&target, b"keep").unwrap();
        let link = dir.path().join("link");
        symlink(&target, &link).unwrap();
        let (id, link_like) = id_of(&link);

        remove_target(&link, NodeKind::File, id, link_like, false).unwrap();

        assert!(!link.exists());
        assert!(target.exists());
    }

    #[test]
    fn delete_error_exposes_state_and_reason_code() {
        // 状態 (Refused / Failed / Unknown) と reason code は、文言と別に安定して
        // 参照できる。文言の一部一致 (contains) から code 比較への移行先。
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        fs::create_dir_all(victim.join("nested")).unwrap();
        fs::write(victim.join("nested").join("a.bin"), b"x").unwrap();
        let (id, link_like) = id_of(&victim);

        let err = remove_target(&victim, NodeKind::Dir, id, link_like, false).unwrap_err();
        assert_eq!(err.state(), DeleteState::Refused);
        assert_eq!(err.code(), "not_empty");
        assert!(matches!(err.reason(), DeleteReason::NotEmpty));

        assert_eq!(
            DeleteReason::ReadOnlyFilesystem.code(),
            "read_only_filesystem"
        );
        assert!(DeleteReason::ReadOnlyFilesystem
            .message()
            .contains("読み取り専用"));
        assert_eq!(
            DeleteReason::NetworkDeleteDisabled.code(),
            "network_delete_disabled"
        );
        assert_eq!(
            DeleteReason::NetworkLinkUnsupported.code(),
            "network_link_unsupported"
        );
        assert_eq!(
            DeleteReason::CapabilityUnavailable.code(),
            "capability_unavailable"
        );
        assert_eq!(
            DeleteReason::ParentIdentityMismatch.code(),
            "parent_identity_mismatch"
        );

        let missing = dir.path().join("missing.txt");
        let err =
            remove_target(&missing, NodeKind::File, FileId::UNKNOWN, false, false).unwrap_err();
        // 存在確認は ID 照合より先に行われる。
        assert_eq!(err.state(), DeleteState::Refused);
        assert_eq!(err.code(), "not_found");

        let existing = dir.path().join("existing.txt");
        fs::write(&existing, b"x").unwrap();
        let err =
            remove_target(&existing, NodeKind::File, FileId::UNKNOWN, false, false).unwrap_err();
        // 走査時に ID を取得できていない対象は拒否する。
        assert_eq!(err.state(), DeleteState::Refused);
        assert_eq!(err.code(), "scan_file_id_missing");

        let link_err =
            remove_target(&dir.path().join("x"), NodeKind::File, id, link_like, true).unwrap_err();
        assert_eq!(link_err.code(), "through_link");
        assert_eq!(link_err.reason().code(), "through_link");
        // reason code は OS のエラーコードや存在確認の結果とは別物。
        assert!(link_err.reason().code() != "not_found");
    }

    #[test]
    fn delete_status_detail_messages_are_stable() {
        // Windows の pending delete 等で使う詳細文言。OS 固有のテストは cfg で分岐する。
        let detail = DeleteStatusDetail::SameFileId.message();
        assert!(detail.contains("FileId"), "{detail}");
        let detail = DeleteStatusDetail::PendingDelete.message();
        assert!(detail.contains("保留"), "{detail}");
        assert_eq!(
            DeleteStatusDetail::KindChanged.message(),
            "対象の種類が変わっています"
        );
    }

    #[test]
    fn delete_block_reason_codes_are_stable() {
        assert_eq!(
            DeleteBlockReason::CapabilityUnavailable.code(),
            "delete_blocked_capability_unavailable"
        );
        assert_eq!(
            DeleteBlockReason::NetworkRoot.code(),
            "delete_blocked_network_root"
        );
    }

    #[test]
    fn pending_delete_details_map_to_pending_state() {
        for detail in [
            DeleteStatusDetail::SameFileId,
            DeleteStatusDetail::PendingDelete,
        ] {
            let err = DeleteError::Unknown(DeleteReason::DeleteStatusUnknown { detail });
            assert_eq!(err.state(), DeleteState::PendingDelete, "{detail:?}");
        }
        for detail in [
            DeleteStatusDetail::KindChanged,
            DeleteStatusDetail::ReplacedFileId,
            DeleteStatusDetail::FileIdUnavailable,
        ] {
            let err = DeleteError::Unknown(DeleteReason::DeleteStatusUnknown { detail });
            assert_eq!(err.state(), DeleteState::Unknown, "{detail:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn blocked_kind_refuses_recursive_delete() {
        // Blocked (走査対象外の実ディレクトリ) は中身ごと削除しない。
        // 空でないフォルダは削除に失敗する。
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        fs::create_dir_all(&victim).unwrap();
        fs::write(victim.join("a.bin"), b"x").unwrap();
        let (id, link_like) = id_of(&victim);

        let err = remove_target(&victim, NodeKind::Blocked, id, link_like, false).unwrap_err();
        assert!(!err.message().is_empty(), "{err}");
        assert!(victim.exists());
    }

    #[test]
    fn file_replacement_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim.txt");
        fs::write(&victim, b"old").unwrap();
        let (id, link_like) = id_of(&victim);

        let replacement = dir.path().join("replacement.txt");
        fs::write(&replacement, b"new").unwrap();
        fs::remove_file(&victim).unwrap();
        fs::rename(&replacement, &victim).unwrap();

        let err = remove_target(&victim, NodeKind::File, id, link_like, false).unwrap_err();
        assert!(err.contains("置き換わっています"), "{err}");
        assert_eq!(fs::read(&victim).unwrap(), b"new");
    }

    #[test]
    fn replacement_between_check_and_delete_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim.txt");
        fs::write(&victim, b"old").unwrap();
        let (id, link_like) = id_of(&victim);
        // 確認ダイアログを開く時点の事前チェック。
        check_target(&victim, NodeKind::File, id, link_like, false).unwrap();

        let replacement = dir.path().join("replacement.txt");
        fs::write(&replacement, b"new").unwrap();
        fs::remove_file(&victim).unwrap();
        fs::rename(&replacement, &victim).unwrap();

        // 実際の削除時点では別ファイルになっている。
        let err = remove_target(&victim, NodeKind::File, id, link_like, false).unwrap_err();
        assert!(err.contains("置き換わっています"), "{err}");
        assert_eq!(fs::read(&victim).unwrap(), b"new");
    }

    #[cfg(unix)]
    #[test]
    fn file_to_symlink_replacement_is_refused() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim.txt");
        fs::write(&victim, b"old").unwrap();
        let (id, link_like) = id_of(&victim);

        let target = dir.path().join("target.txt");
        fs::write(&target, b"keep").unwrap();
        fs::remove_file(&victim).unwrap();
        symlink(&target, &victim).unwrap();

        let err = remove_target(&victim, NodeKind::File, id, link_like, false).unwrap_err();
        assert!(
            err.contains("リンクに変わっています") || err.contains("置き換わっています"),
            "{err}"
        );
        assert!(target.exists());
        assert!(fs::symlink_metadata(&victim)
            .unwrap()
            .file_type()
            .is_symlink());
    }

    #[cfg(unix)]
    #[test]
    fn symlink_to_file_replacement_is_refused() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target.txt");
        fs::write(&target, b"keep").unwrap();
        let victim = dir.path().join("victim.txt");
        symlink(&target, &victim).unwrap();
        let (id, link_like) = id_of(&victim);

        // 置き換え用ファイルを先に作り、inode の再利用を避ける。
        let replacement = dir.path().join("replacement.txt");
        fs::write(&replacement, b"new").unwrap();
        fs::remove_file(&victim).unwrap();
        fs::rename(&replacement, &victim).unwrap();

        let err = remove_target(&victim, NodeKind::Other, id, link_like, false).unwrap_err();
        assert!(
            err.contains("リンクではなくなっています") || err.contains("置き換わっています"),
            "{err}"
        );
        assert_eq!(fs::read(&victim).unwrap(), b"new");
    }

    #[test]
    fn file_to_directory_replacement_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        fs::write(&victim, b"old").unwrap();
        let (id, link_like) = id_of(&victim);

        fs::remove_file(&victim).unwrap();
        fs::create_dir(&victim).unwrap();

        let err = remove_target(&victim, NodeKind::File, id, link_like, false).unwrap_err();
        assert!(
            err.contains("フォルダに変わっています") || err.contains("置き換わっています"),
            "{err}"
        );
        assert!(victim.is_dir());
    }

    #[test]
    fn directory_replacement_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        fs::create_dir(&victim).unwrap();
        let (id, link_like) = id_of(&victim);

        let replacement = dir.path().join("replacement");
        fs::create_dir(&replacement).unwrap();
        fs::write(replacement.join("keep.txt"), b"keep").unwrap();
        fs::remove_dir(&victim).unwrap();
        fs::rename(&replacement, &victim).unwrap();

        let err = remove_target(&victim, NodeKind::Dir, id, link_like, false).unwrap_err();
        assert!(err.contains("置き換わっています"), "{err}");
        assert!(victim.join("keep.txt").exists());
    }

    #[test]
    fn unknown_expected_id_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim.txt");
        fs::write(&victim, b"x").unwrap();

        let err =
            remove_target(&victim, NodeKind::File, FileId::UNKNOWN, false, false).unwrap_err();
        assert!(err.contains("走査時"), "{err}");
        assert!(victim.exists());
    }

    #[test]
    fn hardlink_deletion_keeps_other_link() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim.txt");
        fs::write(&victim, b"x").unwrap();
        let twin = dir.path().join("twin.txt");
        fs::hard_link(&victim, &twin).unwrap();
        let (id, link_like) = id_of(&victim);

        #[cfg(windows)]
        {
            // Phase 2-B: Windows のハンドルベース削除はハードリンクを拒否する。
            let err = remove_target(&victim, NodeKind::File, id, link_like, false).unwrap_err();
            assert!(err.contains("ハードリンク"), "{err}");
            assert!(victim.exists());
            assert_eq!(fs::read(&victim).unwrap(), b"x");
            assert_eq!(fs::read(&twin).unwrap(), b"x");
        }
        #[cfg(not(windows))]
        {
            remove_target(&victim, NodeKind::File, id, link_like, false).unwrap();
            assert!(!victim.exists());
            assert_eq!(fs::read(&twin).unwrap(), b"x");
        }
    }

    #[cfg(windows)]
    #[test]
    fn file_symlink_replacement_is_refused() {
        use std::os::windows::fs::symlink_file;

        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim.txt");
        fs::write(&victim, b"old").unwrap();
        let (id, link_like) = id_of(&victim);

        let target = dir.path().join("target.txt");
        fs::write(&target, b"keep").unwrap();
        fs::remove_file(&victim).unwrap();
        symlink_file(&target, &victim).expect("置き換え用のファイルシンボリックリンクを作成できる");

        let err = remove_target(&victim, NodeKind::File, id, link_like, false).unwrap_err();
        assert!(
            err.contains("リンクに変わっています") || err.contains("置き換わっています"),
            "{err}"
        );
        assert!(target.exists());
        assert!(fs::symlink_metadata(&victim)
            .unwrap()
            .file_type()
            .is_symlink());
    }

    #[cfg(windows)]
    #[test]
    fn junction_delete_keeps_target() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("keep.txt"), b"keep").unwrap();
        let link = dir.path().join("link");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .status()
            .expect("mklink /J を起動できる");
        assert!(status.success(), "ジャンクションを作成できません");
        let (id, link_like) = id_of(&link);

        remove_target(&link, NodeKind::Other, id, link_like, false).unwrap();
        assert!(fs::symlink_metadata(&link).is_err());
        assert!(target.join("keep.txt").exists());
    }

    #[cfg(windows)]
    mod windows_handle_tests {
        // Windows の読み取り専用属性を解除するテスト操作。Unix の
        // set_readonly(false) とは意味が異なるため明示的に許可する。
        #![allow(clippy::permissions_set_readonly_false)]

        use super::*;
        use windows_sys::Win32::Foundation::GENERIC_READ;
        use windows_sys::Win32::Storage::FileSystem::{
            CreateHardLinkW, FileBasicInfo, FILE_ATTRIBUTE_ARCHIVE, FILE_BASIC_INFO,
            FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_WRITE_ATTRIBUTES,
        };

        #[test]
        fn status_open_errors_are_classified() {
            assert!(status_open_failure(ERROR_FILE_NOT_FOUND as u32).is_ok());

            let err = status_open_failure(ERROR_PATH_NOT_FOUND as u32).unwrap_err();
            assert_eq!(err.state(), DeleteState::Unknown);

            for code in [
                ERROR_ACCESS_DENIED,
                ERROR_SHARING_VIOLATION,
                ERROR_LOCK_VIOLATION,
            ] {
                let err = status_open_failure(code as u32).unwrap_err();
                assert_eq!(err.state(), DeleteState::PendingDelete, "{code}");
            }

            let err = status_open_failure(1234).unwrap_err();
            assert_eq!(err.state(), DeleteState::Unknown);
        }

        #[test]
        fn refuses_parent_directory_replaced_by_symlink() {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("target");
            fs::create_dir(&target).unwrap();
            let file = target.join("victim.txt");
            fs::write(&file, b"x").unwrap();
            let link = dir.path().join("link");
            create_dir_symlink(&target, &link);

            let via_link = link.join("victim.txt");
            let (id, link_like) = id_of(&via_link);
            let (parent_id, _) = id_of(&link);

            let err = remove_target_with_parent(
                &via_link,
                NodeKind::File,
                id,
                link_like,
                false,
                Some(parent_id),
            )
            .unwrap_err();
            assert!(matches!(err, DeleteError::Refused(_)), "{err:?}");
            assert_eq!(err.code(), "parent_identity_mismatch");
            assert!(file.exists(), "リンク先のファイルが削除されました");
        }

        fn create_file_symlink(target: &Path, link: &Path) {
            std::os::windows::fs::symlink_file(target, link)
                .unwrap_or_else(|e| panic!("ファイルシンボリックリンクを作成できません: {e}"));
        }

        fn create_dir_symlink(target: &Path, link: &Path) {
            std::os::windows::fs::symlink_dir(target, link)
                .unwrap_or_else(|e| panic!("ディレクトリシンボリックリンクを作成できません: {e}"));
        }

        fn create_junction(target: &Path, link: &Path) {
            let status = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .status()
                .expect("mklink /J を起動できる");
            assert!(status.success(), "ジャンクションを作成できません");
        }

        /// pending delete を作るため、DELETE 共有を許可する別ハンドルを開く。
        fn open_share_delete_handle(path: &Path) -> HANDLE {
            let raw = unsafe {
                CreateFileW(
                    to_wide(path).as_ptr(),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
                    std::ptr::null_mut(),
                )
            };
            assert!(
                raw != INVALID_HANDLE_VALUE && !raw.is_null(),
                "共有ハンドルを取得できません: {}",
                windows_error(last_error())
            );
            raw
        }

        fn wait_until_gone(path: &Path) {
            for _ in 0..100 {
                if fs::symlink_metadata(path).is_err() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("削除が完了しません: {}", path.display());
        }

        fn link_info(
            id: FileId,
            directory: bool,
            readonly: bool,
            links: u32,
        ) -> BY_HANDLE_FILE_INFORMATION {
            let mut info = info_for(id);
            info.dwFileAttributes = FILE_ATTRIBUTE_REPARSE_POINT;
            if directory {
                info.dwFileAttributes |= FILE_ATTRIBUTE_DIRECTORY;
            }
            if readonly {
                info.dwFileAttributes |= FILE_ATTRIBUTE_READONLY;
            }
            info.nNumberOfLinks = links;
            info
        }

        fn link_tag(tag: u32, directory: bool, readonly: bool) -> FILE_ATTRIBUTE_TAG_INFO {
            let mut attrs = FILE_ATTRIBUTE_REPARSE_POINT;
            if directory {
                attrs |= FILE_ATTRIBUTE_DIRECTORY;
            }
            if readonly {
                attrs |= FILE_ATTRIBUTE_READONLY;
            }
            FILE_ATTRIBUTE_TAG_INFO {
                FileAttributes: attrs,
                ReparseTag: tag,
            }
        }

        fn set_link_readonly(path: &Path, readonly: bool) -> Result<(), String> {
            let raw = unsafe {
                CreateFileW(
                    to_wide(path).as_ptr(),
                    FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
                    std::ptr::null_mut(),
                )
            };
            assert!(
                raw != INVALID_HANDLE_VALUE && !raw.is_null(),
                "属性用ハンドルを取得できません: {}",
                windows_error(last_error())
            );
            let mut handle = DeleteHandle::new(raw);
            let mut info: FILE_BASIC_INFO = unsafe { std::mem::zeroed() };
            let ok = unsafe {
                GetFileInformationByHandleEx(
                    handle.raw(),
                    FileBasicInfo,
                    &mut info as *mut _ as *mut c_void,
                    std::mem::size_of::<FILE_BASIC_INFO>() as u32,
                )
            };
            if ok == 0 {
                return Err(format!(
                    "リンク属性を取得できません: {}",
                    windows_error(last_error())
                ));
            }
            if readonly {
                info.FileAttributes |= FILE_ATTRIBUTE_READONLY;
            } else {
                info.FileAttributes &= !FILE_ATTRIBUTE_READONLY;
            }
            let ok = unsafe {
                SetFileInformationByHandle(
                    handle.raw(),
                    FileBasicInfo,
                    &info as *const _ as *const c_void,
                    std::mem::size_of::<FILE_BASIC_INFO>() as u32,
                )
            };
            if ok == 0 {
                return Err(format!(
                    "リンク属性を設定できません: {}",
                    windows_error(last_error())
                ));
            }
            handle.close().map_err(windows_error)
        }

        fn info_for(id: FileId) -> BY_HANDLE_FILE_INFORMATION {
            let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
            let low = id.index as u64;
            info.dwVolumeSerialNumber = id.volume as u32;
            info.nFileIndexHigh = (low >> 32) as u32;
            info.nFileIndexLow = low as u32;
            info.nNumberOfLinks = 1;
            info
        }

        fn id() -> FileId {
            let mut bytes = [0u8; 16];
            bytes[..8].copy_from_slice(&0x0000_0001_2345_6789u64.to_le_bytes());
            FileId::windows_id_128(0x1234_5678, bytes)
        }

        fn id_64() -> FileId {
            FileId::windows_index_64(0x1234_5678, 0x0000_0001_2345_6789)
        }

        fn local_validate(
            info: &BY_HANDLE_FILE_INFORMATION,
            actual_128: Option<FileId>,
            expected: FileId,
            fs: &str,
        ) -> Result<(), DeleteReason> {
            validate_handle_info(info, actual_128, expected, fs, HandleFsPolicy::Local)
        }

        fn validate_link(
            info: &BY_HANDLE_FILE_INFORMATION,
            tag: &FILE_ATTRIBUTE_TAG_INFO,
            expected: FileId,
            fs: &str,
            kind: NodeKind,
        ) -> Result<(), DeleteReason> {
            validate_link_handle_info(
                info,
                tag,
                Some(id()),
                expected,
                fs,
                HandleFsPolicy::Local,
                kind,
            )
        }

        #[test]
        fn disposition_errors_map_to_refusal_reasons() {
            assert_eq!(
                disposition_refusal_reason(ERROR_WRITE_PROTECT as u32, false).map(|r| r.code()),
                Some("read_only_filesystem")
            );
            assert_eq!(
                disposition_refusal_reason(ERROR_WRITE_PROTECT as u32, true).map(|r| r.code()),
                Some("read_only_filesystem")
            );
            assert_eq!(
                disposition_refusal_reason(ERROR_DIR_NOT_EMPTY as u32, true).map(|r| r.code()),
                Some("not_empty")
            );
            assert_eq!(
                disposition_refusal_reason(ERROR_BUSY as u32, true).map(|r| r.code()),
                Some("mount_busy")
            );
            assert_eq!(
                disposition_refusal_reason(ERROR_DIR_NOT_EMPTY as u32, false),
                None
            );
            assert_eq!(disposition_refusal_reason(5, false), None);
        }

        #[test]
        fn handle_fs_policy_is_path_based_for_local_and_network() {
            assert_eq!(
                HandleFsPolicy::for_path(Path::new(r"C:\data\file.txt")),
                HandleFsPolicy::Local
            );
            assert_eq!(
                HandleFsPolicy::for_path(Path::new(r"\\server\share\file.txt")),
                HandleFsPolicy::NetworkServerEnforced
            );
            assert!(HandleFsPolicy::Local.allows("NTFS"));
            assert!(HandleFsPolicy::Local.allows("ReFS"));
            assert!(HandleFsPolicy::Local.allows("exFAT"));
            assert!(HandleFsPolicy::Local.allows("FAT32"));
            assert!(HandleFsPolicy::Local.allows_link("ReFS"));
            assert!(!HandleFsPolicy::Local.allows_link("FAT32"));
            assert!(!HandleFsPolicy::Local.allows_link("exFAT"));
            assert!(!HandleFsPolicy::Local.allows("FAT"));
            assert!(HandleFsPolicy::NetworkServerEnforced.allows("NTFS"));
            assert!(!HandleFsPolicy::NetworkServerEnforced.allows("ReFS"));
            assert!(!HandleFsPolicy::NetworkServerEnforced.allows("FAT32"));
            assert!(!HandleFsPolicy::NetworkServerEnforced.allows("exFAT"));
            assert!(!HandleFsPolicy::NetworkServerEnforced.allows_link("NTFS"));
        }

        #[test]
        fn handle_validation_accepts_ntfs_and_refs_regular_file() {
            let info = info_for(id());
            local_validate(&info, Some(id()), id(), "NTFS").unwrap();
            local_validate(&info, Some(id()), id(), "ReFS").unwrap();
            // ローカル ReFS は 128-bit 取得源を必須とし、64-bit では許可しない。
            assert_eq!(
                local_validate(&info, None, id_64(), "ReFS")
                    .unwrap_err()
                    .code(),
                "file_id_unavailable"
            );
        }

        #[test]
        fn handle_validation_rejects_source_or_value_mismatch() {
            let info = info_for(id());
            let other = FileId {
                index: id().index + 1,
                ..id()
            };
            assert!(local_validate(&info, Some(id()), other, "ReFS").is_err());
            let other_volume = FileId {
                volume: id().volume + 1,
                ..id()
            };
            assert!(local_validate(&info, Some(id()), other_volume, "ReFS").is_err());
            // 128-bit を要求されたのに 128-bit が取得できない場合は拒否する。
            assert!(local_validate(&info, None, id(), "ReFS").is_err());
            // 64-bit を要求された場合は 64-bit 情報で照合する。
            local_validate(&info, None, id_64(), "NTFS").unwrap();
            // 64-bit 情報は一致しない。
            let wrong_64 = FileId {
                index: id_64().index + 1,
                ..id_64()
            };
            assert!(local_validate(&info, None, wrong_64, "NTFS").is_err());
        }

        #[test]
        fn handle_validation_rejects_unknown_expected_id() {
            let info = info_for(id());
            assert!(local_validate(&info, Some(id()), FileId::UNKNOWN, "NTFS").is_err());
        }

        #[test]
        fn handle_validation_rejects_directory_reparse_readonly_and_links() {
            let mut info = info_for(id());
            info.dwFileAttributes = FILE_ATTRIBUTE_DIRECTORY;
            assert_eq!(
                local_validate(&info, Some(id()), id(), "ReFS")
                    .unwrap_err()
                    .code(),
                "kind_not_file"
            );

            info = info_for(id());
            info.dwFileAttributes = FILE_ATTRIBUTE_REPARSE_POINT;
            assert_eq!(
                local_validate(&info, Some(id()), id(), "ReFS")
                    .unwrap_err()
                    .code(),
                "reparse_point"
            );

            info = info_for(id());
            info.dwFileAttributes = FILE_ATTRIBUTE_READONLY;
            assert_eq!(
                local_validate(&info, Some(id()), id(), "ReFS")
                    .unwrap_err()
                    .code(),
                "read_only"
            );

            info = info_for(id());
            info.nNumberOfLinks = 2;
            assert_eq!(
                local_validate(&info, Some(id()), id(), "ReFS")
                    .unwrap_err()
                    .code(),
                "hard_linked"
            );
        }

        #[test]
        fn handle_validation_accepts_fat_family_and_rejects_unknown_filesystems() {
            let info = info_for(id());
            // exFAT / FAT32 は取得源付き 64-bit file index で許可する。
            local_validate(&info, None, id_64(), "FAT32").unwrap();
            local_validate(&info, None, id_64(), "exFAT").unwrap();
            for fs in ["", "FAT", "BTRFS"] {
                assert_eq!(
                    local_validate(&info, Some(id()), id(), fs)
                        .unwrap_err()
                        .code(),
                    "unsupported_fs"
                );
            }
            // ネットワーク方針では ReFS / exFAT / FAT32 を許可しない (NTFS のみ)。
            assert_eq!(
                validate_handle_info(
                    &info,
                    Some(id()),
                    id(),
                    "ReFS",
                    HandleFsPolicy::NetworkServerEnforced
                )
                .unwrap_err()
                .code(),
                "unsupported_fs"
            );
            validate_handle_info(
                &info,
                Some(id()),
                id(),
                "NTFS",
                HandleFsPolicy::NetworkServerEnforced,
            )
            .unwrap();
        }

        #[test]
        fn handle_validation_accepts_local_refs_empty_directory() {
            let mut info = info_for(id());
            info.dwFileAttributes = FILE_ATTRIBUTE_DIRECTORY;
            validate_dir_handle_info(&info, Some(id()), id(), "ReFS", HandleFsPolicy::Local)
                .unwrap();
            assert_eq!(
                validate_dir_handle_info(
                    &info,
                    Some(id()),
                    id(),
                    "ReFS",
                    HandleFsPolicy::NetworkServerEnforced
                )
                .unwrap_err()
                .code(),
                "unsupported_fs"
            );
            validate_dir_handle_info(&info, None, id_64(), "FAT32", HandleFsPolicy::Local).unwrap();
            validate_dir_handle_info(&info, None, id_64(), "exFAT", HandleFsPolicy::Local).unwrap();
        }

        #[test]
        fn removes_regular_file_by_handle() {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("victim.txt");
            fs::write(&file, b"x").unwrap();
            let (id, link_like) = id_of(&file);

            remove_target(&file, NodeKind::File, id, link_like, false).unwrap();
            assert!(!file.exists());
        }

        #[test]
        fn rejects_readonly_file_without_changing_attribute() {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("readonly.txt");
            fs::write(&file, b"x").unwrap();
            let (id, link_like) = id_of(&file);

            let mut permissions = fs::metadata(&file).unwrap().permissions();
            permissions.set_readonly(true);
            fs::set_permissions(&file, permissions).unwrap();

            let err = remove_target(&file, NodeKind::File, id, link_like, false).unwrap_err();
            assert!(err.contains("読み取り専用"), "{err}");
            assert!(file.exists());
            assert_eq!(fs::read(&file).unwrap(), b"x");
            assert!(fs::metadata(&file).unwrap().permissions().readonly());

            let mut permissions = fs::metadata(&file).unwrap().permissions();
            permissions.set_readonly(false);
            fs::set_permissions(&file, permissions).unwrap();
        }

        #[test]
        fn disposition_failure_is_reported_and_file_remains() {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("readonly-disposition.txt");
            fs::write(&file, b"x").unwrap();
            let mut permissions = fs::metadata(&file).unwrap().permissions();
            permissions.set_readonly(true);
            fs::set_permissions(&file, permissions).unwrap();

            let handle = unsafe {
                CreateFileW(
                    to_wide(&file).as_ptr(),
                    DELETE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OPEN_REPARSE_POINT,
                    std::ptr::null_mut(),
                )
            };
            assert!(handle != INVALID_HANDLE_VALUE && !handle.is_null());

            let err = set_delete_disposition(handle).unwrap_err();
            assert_eq!(err, 5, "read-only disposition should be ACCESS_DENIED");
            unsafe {
                let _ = CloseHandle(handle);
            }
            assert!(file.exists());
            assert_eq!(fs::read(&file).unwrap(), b"x");

            let mut permissions = fs::metadata(&file).unwrap().permissions();
            permissions.set_readonly(false);
            fs::set_permissions(&file, permissions).unwrap();
        }

        #[test]
        fn rejects_create_file_sharing_conflict_without_path_fallback() {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("locked.txt");
            fs::write(&file, b"x").unwrap();
            let (id, link_like) = id_of(&file);

            // Existing handle requests read access and shares read/write but not delete.
            let lock = unsafe {
                CreateFileW(
                    to_wide(&file).as_ptr(),
                    GENERIC_READ,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                )
            };
            assert!(lock != INVALID_HANDLE_VALUE && !lock.is_null());

            let err = remove_target(&file, NodeKind::File, id, link_like, false).unwrap_err();
            assert!(
                err.contains("ハンドル") || err.contains("共有") || err.contains("sharing"),
                "{err}"
            );
            assert!(file.exists());
            assert_eq!(fs::read(&file).unwrap(), b"x");

            unsafe {
                let _ = CloseHandle(lock);
            }
        }

        #[test]
        fn delete_handle_close_is_single_shot() {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("handle.txt");
            fs::write(&file, b"x").unwrap();
            let raw = unsafe {
                CreateFileW(
                    to_wide(&file).as_ptr(),
                    DELETE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OPEN_REPARSE_POINT,
                    std::ptr::null_mut(),
                )
            };
            assert!(raw != INVALID_HANDLE_VALUE && !raw.is_null());
            let mut handle = DeleteHandle::new(raw);
            handle.close().unwrap();
            // 明示 close 後の Drop は再試行しない。2 回目の close も成功扱い。
            handle.close().unwrap();
            assert!(file.exists());
        }

        #[test]
        fn link_validation_accepts_supported_combinations() {
            for (directory, tag) in [
                (false, IO_REPARSE_TAG_SYMLINK),
                (true, IO_REPARSE_TAG_SYMLINK),
                (true, IO_REPARSE_TAG_MOUNT_POINT),
            ] {
                let info = link_info(id(), directory, false, 1);
                let tag = link_tag(tag, directory, false);
                validate_link(&info, &tag, id(), "NTFS", NodeKind::Other).unwrap();
            }

            // --follow-links で File / Dir として記録されたリンクは、
            // 走査時の種別と DIRECTORY 属性が一致する必要がある。
            let info = link_info(id(), false, false, 1);
            let tag = link_tag(IO_REPARSE_TAG_SYMLINK, false, false);
            validate_link(&info, &tag, id(), "NTFS", NodeKind::File).unwrap();
            let info = link_info(id(), true, false, 1);
            let tag = link_tag(IO_REPARSE_TAG_SYMLINK, true, false);
            validate_link(&info, &tag, id(), "NTFS", NodeKind::Dir).unwrap();
            validate_link(&info, &tag, id(), "ReFS", NodeKind::Dir).unwrap();
        }

        #[test]
        fn link_validation_rejects_mount_point_without_directory() {
            let info = link_info(id(), false, false, 1);
            let tag = link_tag(IO_REPARSE_TAG_MOUNT_POINT, false, false);
            let err = validate_link(&info, &tag, id(), "NTFS", NodeKind::Other).unwrap_err();
            assert_eq!(err.code(), "junction_not_directory");
        }

        #[test]
        fn link_validation_rejects_unknown_tag() {
            let info = link_info(id(), true, false, 1);
            let tag = link_tag(0x9000_001A, true, false);
            let err = validate_link(&info, &tag, id(), "NTFS", NodeKind::Other).unwrap_err();
            assert_eq!(err.code(), "unknown_reparse_tag");
        }

        #[test]
        fn link_validation_rejects_missing_reparse_point() {
            let mut info = link_info(id(), false, false, 1);
            info.dwFileAttributes = FILE_ATTRIBUTE_ARCHIVE;
            let tag = FILE_ATTRIBUTE_TAG_INFO {
                FileAttributes: FILE_ATTRIBUTE_ARCHIVE,
                ReparseTag: IO_REPARSE_TAG_SYMLINK,
            };
            let err = validate_link(&info, &tag, id(), "NTFS", NodeKind::Other).unwrap_err();
            assert_eq!(err.code(), "not_reparse_point");
        }

        #[test]
        fn link_validation_rejects_directory_attribute_mismatch() {
            let info = link_info(id(), true, false, 1);
            let tag = link_tag(IO_REPARSE_TAG_SYMLINK, false, false);
            let err = validate_link(&info, &tag, id(), "NTFS", NodeKind::Other).unwrap_err();
            assert_eq!(err.code(), "link_directory_mismatch");

            let tag = link_tag(IO_REPARSE_TAG_SYMLINK, true, false);
            let err = validate_link(&info, &tag, id(), "NTFS", NodeKind::File).unwrap_err();
            assert_eq!(err.code(), "link_kind_mismatch");
            let info = link_info(id(), false, false, 1);
            let tag = link_tag(IO_REPARSE_TAG_SYMLINK, false, false);
            let err = validate_link(&info, &tag, id(), "NTFS", NodeKind::Dir).unwrap_err();
            assert_eq!(err.code(), "link_kind_mismatch");
        }

        #[test]
        fn link_validation_rejects_readonly_hardlink_and_non_ntfs() {
            let info = link_info(id(), false, true, 1);
            let tag = link_tag(IO_REPARSE_TAG_SYMLINK, false, true);
            assert_eq!(
                validate_link(&info, &tag, id(), "NTFS", NodeKind::Other)
                    .unwrap_err()
                    .code(),
                "link_read_only"
            );

            let info = link_info(id(), false, false, 2);
            let tag = link_tag(IO_REPARSE_TAG_SYMLINK, false, false);
            assert_eq!(
                validate_link(&info, &tag, id(), "NTFS", NodeKind::Other)
                    .unwrap_err()
                    .code(),
                "link_hard_linked"
            );

            let info = link_info(id(), false, false, 1);
            let tag = link_tag(IO_REPARSE_TAG_SYMLINK, false, false);
            assert_eq!(
                validate_link(&info, &tag, id(), "FAT32", NodeKind::Other)
                    .unwrap_err()
                    .code(),
                "link_unsupported_fs"
            );
        }

        #[test]
        fn link_validation_rejects_id_mismatch_and_unknown() {
            let info = link_info(id(), false, false, 1);
            let tag = link_tag(IO_REPARSE_TAG_SYMLINK, false, false);
            let other = FileId {
                index: id().index + 1,
                ..id()
            };
            assert!(validate_link(&info, &tag, other, "NTFS", NodeKind::Other).is_err());
            assert!(validate_link(&info, &tag, FileId::UNKNOWN, "NTFS", NodeKind::Other).is_err());
            // ローカル ReFS のリンクは 128-bit 取得源を必須とする。
            assert_eq!(
                validate_link_handle_info(
                    &info,
                    &tag,
                    None,
                    id_64(),
                    "ReFS",
                    HandleFsPolicy::Local,
                    NodeKind::Other
                )
                .unwrap_err()
                .code(),
                "file_id_unavailable"
            );
            // ネットワーク方針では ReFS のリンクを許可しない。
            assert_eq!(
                validate_link_handle_info(
                    &info,
                    &tag,
                    Some(id()),
                    id(),
                    "ReFS",
                    HandleFsPolicy::NetworkServerEnforced,
                    NodeKind::Other
                )
                .unwrap_err()
                .code(),
                "link_unsupported_fs"
            );
        }

        #[test]
        fn removes_file_symlink_by_handle_keeping_target() {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("target.txt");
            fs::write(&target, b"keep").unwrap();
            let link = dir.path().join("link.txt");
            create_file_symlink(&target, &link);
            let (id, link_like) = id_of(&link);

            remove_target(&link, NodeKind::Other, id, link_like, false).unwrap();

            assert!(fs::symlink_metadata(&link).is_err());
            assert_eq!(fs::read(&target).unwrap(), b"keep");
        }

        #[test]
        fn removes_followed_file_symlink_recorded_as_file() {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("target.txt");
            fs::write(&target, b"keep").unwrap();
            let link = dir.path().join("link.txt");
            create_file_symlink(&target, &link);
            let (id, link_like) = id_of(&link);

            remove_target(&link, NodeKind::File, id, link_like, false).unwrap();

            assert!(fs::symlink_metadata(&link).is_err());
            assert_eq!(fs::read(&target).unwrap(), b"keep");
        }

        #[test]
        fn removes_directory_symlink_recorded_as_dir_keeping_target() {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("target");
            fs::create_dir(&target).unwrap();
            fs::write(target.join("keep.txt"), b"keep").unwrap();
            let link = dir.path().join("link");
            create_dir_symlink(&target, &link);
            let (id, link_like) = id_of(&link);

            remove_target(&link, NodeKind::Dir, id, link_like, false).unwrap();

            assert!(fs::symlink_metadata(&link).is_err());
            assert!(target.is_dir());
            assert_eq!(fs::read(target.join("keep.txt")).unwrap(), b"keep");
        }

        #[test]
        fn removes_junction_recorded_as_dir_keeping_target() {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("target");
            fs::create_dir(&target).unwrap();
            fs::write(target.join("keep.txt"), b"keep").unwrap();
            let link = dir.path().join("link");
            create_junction(&target, &link);
            let (id, link_like) = id_of(&link);

            remove_target(&link, NodeKind::Dir, id, link_like, false).unwrap();

            assert!(fs::symlink_metadata(&link).is_err());
            assert!(target.is_dir());
            assert_eq!(fs::read(target.join("keep.txt")).unwrap(), b"keep");
        }

        #[test]
        fn rejects_readonly_symlink_without_changing_attribute() {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("target.txt");
            fs::write(&target, b"keep").unwrap();
            let link = dir.path().join("link.txt");
            create_file_symlink(&target, &link);
            set_link_readonly(&link, true).unwrap();
            let (id, link_like) = id_of(&link);

            let err = remove_target(&link, NodeKind::Other, id, link_like, false).unwrap_err();
            assert!(err.contains("読み取り専用"), "{err}");
            assert!(fs::symlink_metadata(&link).is_ok());
            assert_eq!(fs::read(&target).unwrap(), b"keep");

            set_link_readonly(&link, false).unwrap();
        }

        #[test]
        fn rejects_hardlinked_symlink() {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("target.txt");
            fs::write(&target, b"keep").unwrap();
            let link = dir.path().join("link.txt");
            create_file_symlink(&target, &link);
            let hard = dir.path().join("hard.txt");
            let ok = unsafe {
                CreateHardLinkW(
                    to_wide(&hard).as_ptr(),
                    to_wide(&link).as_ptr(),
                    std::ptr::null(),
                )
            };
            assert!(
                ok != 0,
                "リンクへのハードリンクを作成できません: {}",
                windows_error(last_error())
            );
            let (id, link_like) = id_of(&link);

            let err = remove_target(&link, NodeKind::Other, id, link_like, false).unwrap_err();
            assert!(err.contains("ハードリンク"), "{err}");
            assert!(fs::symlink_metadata(&link).is_ok());
            assert!(fs::symlink_metadata(&hard).is_ok());
            assert_eq!(fs::read(&target).unwrap(), b"keep");

            let _ = fs::remove_file(&hard);
        }

        #[test]
        fn rejects_link_sharing_conflict_without_path_fallback() {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("target.txt");
            fs::write(&target, b"keep").unwrap();
            let link = dir.path().join("link.txt");
            create_file_symlink(&target, &link);
            let (id, link_like) = id_of(&link);

            let lock = unsafe {
                CreateFileW(
                    to_wide(&link).as_ptr(),
                    GENERIC_READ,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
                    std::ptr::null_mut(),
                )
            };
            assert!(lock != INVALID_HANDLE_VALUE && !lock.is_null());

            let err = remove_target(&link, NodeKind::Other, id, link_like, false).unwrap_err();
            assert!(
                err.contains("ハンドル") || err.contains("共有") || err.contains("sharing"),
                "{err}"
            );
            assert!(fs::symlink_metadata(&link).is_ok());
            assert_eq!(fs::read(&target).unwrap(), b"keep");

            unsafe {
                let _ = CloseHandle(lock);
            }
        }

        #[test]
        fn rejects_link_replacement_by_file_id() {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("target.txt");
            fs::write(&target, b"keep").unwrap();
            let link = dir.path().join("link.txt");
            create_file_symlink(&target, &link);
            let (id, link_like) = id_of(&link);

            fs::remove_file(&link).unwrap();
            create_file_symlink(&target, &link);

            let err = remove_target(&link, NodeKind::Other, id, link_like, false).unwrap_err();
            assert!(err.contains("置き換わっています"), "{err}");
            assert!(fs::symlink_metadata(&link).is_ok());
            assert_eq!(fs::read(&target).unwrap(), b"keep");
        }

        #[test]
        fn pending_delete_file_is_unknown() {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("pending.txt");
            fs::write(&file, b"x").unwrap();
            let (id, link_like) = id_of(&file);
            let raw = open_share_delete_handle(&file);

            let err = remove_target(&file, NodeKind::File, id, link_like, false).unwrap_err();
            assert!(matches!(err, DeleteError::Unknown(_)), "{err:?}");
            assert_eq!(err.state(), DeleteState::PendingDelete);
            assert!(file.exists(), "pending delete のファイルが消えています");

            unsafe {
                let _ = CloseHandle(raw);
            }
            wait_until_gone(&file);
        }

        #[test]
        fn pending_delete_file_symlink_is_unknown() {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("target.txt");
            fs::write(&target, b"keep").unwrap();
            let link = dir.path().join("link.txt");
            create_file_symlink(&target, &link);
            let (id, link_like) = id_of(&link);
            assert!(link_like);
            let raw = open_share_delete_handle(&link);

            let err = remove_target(&link, NodeKind::Other, id, link_like, false).unwrap_err();
            assert!(matches!(err, DeleteError::Unknown(_)), "{err:?}");
            assert_eq!(err.state(), DeleteState::PendingDelete);
            assert!(
                fs::symlink_metadata(&link).is_ok(),
                "pending delete のリンクが消えています"
            );
            assert!(target.exists());

            unsafe {
                let _ = CloseHandle(raw);
            }
            wait_until_gone(&link);
            assert!(target.exists(), "リンク先の実ファイルが削除されました");
        }

        #[test]
        fn pending_delete_dir_symlink_is_unknown() {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("target");
            fs::create_dir(&target).unwrap();
            let keep = target.join("keep.txt");
            fs::write(&keep, b"keep").unwrap();
            let link = dir.path().join("link");
            create_dir_symlink(&target, &link);
            let (id, link_like) = id_of(&link);
            assert!(link_like);
            let raw = open_share_delete_handle(&link);

            let err = remove_target(&link, NodeKind::Dir, id, link_like, false).unwrap_err();
            assert!(matches!(err, DeleteError::Unknown(_)), "{err:?}");
            assert_eq!(err.state(), DeleteState::PendingDelete);
            assert!(
                fs::symlink_metadata(&link).is_ok(),
                "pending delete のリンクが消えています"
            );
            assert!(keep.exists());

            unsafe {
                let _ = CloseHandle(raw);
            }
            wait_until_gone(&link);
            assert!(keep.exists(), "リンク先の内容が削除されました");
        }
    }
}
