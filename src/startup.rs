//! 起動時の警告・エラーの型と reason code (L1.5-C)。
//!
//! - reason code とパラメータだけを持ち、自然言語の文言は持たない。
//!   ただし、起動後の実行時エラー (TUI の端末操作など) はまだ文言として保持
//!   する (`StartupError::Runtime`)。detail は OS 由来の文字列であり、
//!   Locale に依存しない。
//! - 正本 (日本語) の文言は `message()` が生成する。Locale 別の表示は
//!   l10n (`crate::l10n`) が担当する。
//! - 終了コードと意味は変更しない (起動時エラーは exit 1、警告は stderr)。

use std::fmt;

use crate::oserror::OsError;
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
    /// `--metric shared-once` の値を公開できなかった。
    SharedBlocksUnavailable,
    /// 出力 (ファイル書き出し / stdout) のエラー。
    Output(OutputError),
    /// 起動後の実行時エラー (TUI の端末操作など)。detail は OS 由来の文字列。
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
            StartupError::SharedBlocksUnavailable => "shared_blocks_unavailable",
            StartupError::Output(error) => error.code(),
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
            StartupError::SharedBlocksUnavailable => {
                "--metric shared-once の共有ブロック値を公開できませんでした".into()
            }
            StartupError::Output(error) => error.message(),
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
    /// `--allow-network-delete` は Windows のみ対応。
    NetworkDeleteUnsupported,
    /// `--local-only` 指定のためシンボリックリンクを辿らない。
    FollowLinksDisabledByLocalOnly,
    /// `-x` 指定のためシンボリックリンクを辿らない。
    FollowLinksDisabledByOneFileSystem,
    /// `--threads` を上限に制限した。
    ThreadsClamped { max: u32 },
    /// `--max-nodes` を上限に制限した。
    MaxNodesClamped { max: u32 },
    /// `--pause-on-start` は画面なし出力では使用できないため無視した。
    PauseOnStartIgnored,
}

impl StartupWarning {
    /// 安定した reason code (英語のスネークケース)。
    pub fn code(&self) -> &'static str {
        match self {
            StartupWarning::NiceUnsupportedOnWindows => "nice_unsupported_on_windows",
            StartupWarning::SkipCloudPlaceholdersUnsupported => {
                "skip_cloud_placeholders_unsupported"
            }
            StartupWarning::NetworkDeleteUnsupported => "network_delete_unsupported",
            StartupWarning::FollowLinksDisabledByLocalOnly => "follow_links_disabled_by_local_only",
            StartupWarning::FollowLinksDisabledByOneFileSystem => {
                "follow_links_disabled_by_one_file_system"
            }
            StartupWarning::ThreadsClamped { .. } => "threads_clamped",
            StartupWarning::MaxNodesClamped { .. } => "max_nodes_clamped",
            StartupWarning::PauseOnStartIgnored => "pause_on_start_ignored",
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
            StartupWarning::NetworkDeleteUnsupported => {
                "--allow-network-delete は Windows のみ対応のため無視します".into()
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
            StartupWarning::PauseOnStartIgnored => {
                "--pause-on-start は TUI 専用のため無視します (画面なし出力では一時停止できません)"
                    .into()
            }
        }
    }
}

/// 出力 (ファイル書き出し / stdout への書き出し) のエラー。
///
/// reason code とパラメータだけを持ち、正本 (日本語) の文言は `message()` が
/// 生成する。Locale 別の表示は l10n が担当する。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputError {
    /// 出力先ファイルを開けなかった。
    OpenFailed { path: String, source: OsError },
    /// 出力先への書き出しに失敗した。
    WriteFailed { path: String, source: OsError },
    /// stdout への書き出しに失敗した。
    StdoutFailed { source: OsError },
}

impl OutputError {
    /// 安定した reason code (英語のスネークケース)。
    pub fn code(&self) -> &'static str {
        match self {
            OutputError::OpenFailed { .. } => "output_open_failed",
            OutputError::WriteFailed { .. } => "output_write_failed",
            OutputError::StdoutFailed { .. } => "output_stdout_failed",
        }
    }

    /// 正本 (日本語) の文言。Locale に依存しない固定文言。
    pub fn message(&self) -> String {
        match self {
            OutputError::OpenFailed { path, source } => {
                format!("出力先を開けません {}: {}", path, source.message())
            }
            OutputError::WriteFailed { path, source } => {
                format!("書き出しに失敗 {}: {}", path, source.message())
            }
            OutputError::StdoutFailed { source } => {
                format!("出力に失敗: {}", source.message())
            }
        }
    }
}

/// 警告を stderr に出すヘルパは表示層 (l10n) とともに呼び出し側で用意する
/// (`main` の `startup_warn` など)。固定文言を出すだけのヘルパは置かない。
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_error_messages_are_canonical_japanese() {
        let error = OutputError::OpenFailed {
            path: "/tmp/out.json".into(),
            source: OsError::new(Some(13), "Permission denied"),
        };
        assert_eq!(error.code(), "output_open_failed");
        assert_eq!(
            error.message(),
            "出力先を開けません /tmp/out.json: Permission denied"
        );

        let error = OutputError::WriteFailed {
            path: "/tmp/out.json".into(),
            source: OsError::new(None, "disk full"),
        };
        assert_eq!(error.code(), "output_write_failed");
        assert!(error.message().contains("書き出しに失敗"));

        let error = OutputError::StdoutFailed {
            source: OsError::new(None, "broken pipe"),
        };
        assert_eq!(error.code(), "output_stdout_failed");
        assert!(error.message().contains("出力に失敗"));
    }

    #[test]
    fn startup_error_delegates_output_codes() {
        let error = StartupError::Output(OutputError::StdoutFailed {
            source: OsError::new(None, "x"),
        });
        assert_eq!(error.code(), "output_stdout_failed");
    }

    #[test]
    fn pause_on_start_warning_describes_tui_only() {
        let warning = StartupWarning::PauseOnStartIgnored;
        assert_eq!(warning.code(), "pause_on_start_ignored");
        assert!(warning.message().contains("TUI 専用"));
    }
}
