//! 起動時の警告・エラーの型と reason code (L1.5-C)。
//!
//! - reason code とパラメータだけを持ち、自然言語の文言は持たない。
//!   ただし、起動後の実行時エラー (出力失敗など) はまだ文言として保持する
//!   (`StartupError::Runtime`)。L2-A で表示変換を行う際に型付けを検討する。
//! - 正本 (日本語) の文言は `message()` が生成する。Locale 別の表示は L1.5-D /
//!   L2-A で l10n に置き換える。
//! - 終了コードと意味は変更しない (起動時エラーは exit 1、警告は stderr)。

use std::fmt;

pub use crate::path::PathError;
pub use crate::sort::SortError;

/// ルートに関わる走査開始の拒否。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RootError {
    /// `--local-only` 指定のため、ネットワークパス (UNC / ネットワークドライブ) を
    /// 走査しない。
    LocalOnlyNetworkPath,
    /// `--local-only` 指定のため、ネットワークファイルシステム上のパスを走査しない。
    LocalOnlyNetworkFs,
}

impl RootError {
    /// 安定した reason code (英語のスネークケース)。
    pub fn code(&self) -> &'static str {
        match self {
            RootError::LocalOnlyNetworkPath => "local_only_network_path",
            RootError::LocalOnlyNetworkFs => "local_only_network_fs",
        }
    }

    /// 正本 (日本語) の文言。Locale に依存しない固定文言。
    pub(crate) fn message(&self) -> &'static str {
        match self {
            RootError::LocalOnlyNetworkPath => {
                "--local-only 指定のためネットワークパス (UNC/ネットワークドライブ) は走査しません"
            }
            RootError::LocalOnlyNetworkFs => {
                "--local-only 指定のためネットワークファイルシステム上のパスは走査しません"
            }
        }
    }
}

/// 起動時エラー。main が exit 1 で表示する。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupError {
    /// パスに関わるエラー。
    Path(PathError),
    /// ルートに関わる走査開始の拒否。
    Root(RootError),
    /// ソート指定のエラー。
    Sort(SortError),
    /// `--format` とその別名 (`--json` / `--csv`) の同時指定。
    FormatAliasConflict { alias: &'static str },
    /// `--allow-delete` が画面なし出力と併用された。
    AllowDeleteHeadless,
    /// `--min-size` の形式が不正。
    MinSizeInvalid { input: String },
    /// 起動後の実行時エラー (出力失敗など)。L2-A で型付けを検討する。
    Runtime { detail: String },
}

impl StartupError {
    /// 安定した reason code (英語のスネークケース)。
    pub fn code(&self) -> &'static str {
        match self {
            StartupError::Path(error) => error.code(),
            StartupError::Root(error) => error.code(),
            StartupError::Sort(error) => error.code(),
            StartupError::FormatAliasConflict { .. } => "format_alias_conflict",
            StartupError::AllowDeleteHeadless => "allow_delete_headless",
            StartupError::MinSizeInvalid { .. } => "min_size_invalid",
            StartupError::Runtime { .. } => "runtime",
        }
    }

    /// 正本 (日本語) の文言。Locale に依存しない固定文言。
    pub fn message(&self) -> String {
        match self {
            StartupError::Path(error) => error.message(),
            StartupError::Root(error) => error.message().to_string(),
            StartupError::Sort(error) => error.message(),
            StartupError::FormatAliasConflict { alias } => {
                format!("--format {alias} と --{alias} は同時に指定できません")
            }
            StartupError::AllowDeleteHeadless => {
                "--allow-delete は TUI でのみ使用できます (--no-tui / --format などとは併用できません)"
                    .into()
            }
            StartupError::MinSizeInvalid { input } => {
                format!("--min-size の形式が不正です: {input}")
            }
            StartupError::Runtime { detail } => detail.clone(),
        }
    }
}

impl From<PathError> for StartupError {
    fn from(error: PathError) -> Self {
        StartupError::Path(error)
    }
}

impl From<RootError> for StartupError {
    fn from(error: RootError) -> Self {
        StartupError::Root(error)
    }
}

impl From<SortError> for StartupError {
    fn from(error: SortError) -> Self {
        StartupError::Sort(error)
    }
}

impl fmt::Display for StartupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for StartupError {}

/// 起動時の警告 (stderr)。走査・出力の結果には影響しない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupWarning {
    /// `--nice` は Windows では使用できない。
    NiceUnsupportedOnWindows,
    /// `--skip-cloud-placeholders` は Windows のみ対応。
    SkipCloudPlaceholdersUnsupported,
    /// `--local-only` 指定のためシンボリックリンクを辿らない。
    FollowLinksDisabledByLocalOnly,
    /// `-x` 指定のためシンボリックリンクを辿らない。
    FollowLinksDisabledByOneFileSystem,
    /// `--threads` を上限に制限した。
    ThreadsClamped { max: u32 },
    /// `--max-nodes` を上限に制限した。
    MaxNodesClamped { max: u32 },
    /// 削除機能がブロックされている。詳細は文言に含む (安全性の判定は変更しない)。
    DeleteBlocked { detail: String },
}

impl StartupWarning {
    /// 安定した reason code (英語のスネークケース)。
    pub fn code(&self) -> &'static str {
        match self {
            StartupWarning::NiceUnsupportedOnWindows => "nice_unsupported_on_windows",
            StartupWarning::SkipCloudPlaceholdersUnsupported => {
                "skip_cloud_placeholders_unsupported"
            }
            StartupWarning::FollowLinksDisabledByLocalOnly => "follow_links_disabled_by_local_only",
            StartupWarning::FollowLinksDisabledByOneFileSystem => {
                "follow_links_disabled_by_one_file_system"
            }
            StartupWarning::ThreadsClamped { .. } => "threads_clamped",
            StartupWarning::MaxNodesClamped { .. } => "max_nodes_clamped",
            StartupWarning::DeleteBlocked { .. } => "delete_blocked",
        }
    }

    /// 正本 (日本語) の文言。Locale に依存しない固定文言。
    pub fn message(&self) -> String {
        match self {
            StartupWarning::NiceUnsupportedOnWindows => {
                "--nice は Windows では使用できません".into()
            }
            StartupWarning::SkipCloudPlaceholdersUnsupported => {
                "--skip-cloud-placeholders は Windows のみ対応です".into()
            }
            StartupWarning::FollowLinksDisabledByLocalOnly => {
                "--local-only 指定のためシンボリックリンクは辿りません".into()
            }
            StartupWarning::FollowLinksDisabledByOneFileSystem => {
                "-x 指定のためシンボリックリンクは辿りません".into()
            }
            StartupWarning::ThreadsClamped { max } => {
                format!("--threads は最大 {max} に制限します")
            }
            StartupWarning::MaxNodesClamped { max } => {
                format!("--max-nodes は {max} に制限します")
            }
            StartupWarning::DeleteBlocked { detail } => detail.clone(),
        }
    }
}

/// 警告を stderr に出す。stdout はレポート / JSON / CSV の出力専用である。
pub fn warn(warning: &StartupWarning) {
    eprintln!("警告: {}", warning.message());
}
