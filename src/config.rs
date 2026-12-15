//! ユーザー既定値の設定ファイル。
//!
//! `--config` で指定したファイル、または OS のユーザー設定パスにあるファイルを
//! 読み込む。CLI で明示した値が常に優先し、設定ファイルは組み込み既定値より
//! 優先する。削除の許可など安全系オプションは設定ファイルで指定できない。
//!
//! 書式は 1 行 1 項目の `key = value`。`#` / `;` で始まる行はコメント、
//! 空行は無視する。値はクォートせず、CLI と同じ表記を使う。

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use clap::parser::ValueSource;
use clap::{ArgMatches, ValueEnum};

use crate::cli::{
    Cli, ColorArg, LangArg, LoadPreset, MetricOpt, ProfileOpt, UnitArg, UnitSystemArg,
};
use crate::oserror::OsError;

/// 設定ファイルから読み込んだ既定値。`None` の項目は組み込み既定値を使う。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub load: Option<LoadPreset>,
    pub profile: Option<ProfileOpt>,
    pub metric: Option<MetricOpt>,
    pub lang: Option<LangArg>,
    pub units: Option<UnitSystemArg>,
    pub unit: Option<UnitArg>,
    pub color: Option<ColorArg>,
    pub sort: Option<String>,
}

/// 設定ファイルの読み込み / 解析エラー。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigError {
    pub path: PathBuf,
    pub line: Option<usize>,
    pub kind: ConfigErrorKind,
}

/// エラーの種類。自然言語の文言は `ConfigError::message` と l10n が担当する。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigErrorKind {
    ReadFailed(OsError),
    InvalidLine,
    MissingValue { key: String },
    UnknownKey { key: String },
    UnsupportedSafetyKey { key: String },
    DuplicateKey { key: String },
    InvalidValue { key: String, value: String },
}

impl ConfigError {
    /// 安定した reason code (英語のスネークケース)。
    pub fn code(&self) -> &'static str {
        match self.kind {
            ConfigErrorKind::ReadFailed(_) => "config_read_failed",
            ConfigErrorKind::InvalidLine => "config_invalid_line",
            ConfigErrorKind::MissingValue { .. } => "config_missing_value",
            ConfigErrorKind::UnknownKey { .. } => "config_unknown_key",
            ConfigErrorKind::UnsupportedSafetyKey { .. } => "config_unsupported_safety_key",
            ConfigErrorKind::DuplicateKey { .. } => "config_duplicate_key",
            ConfigErrorKind::InvalidValue { .. } => "config_invalid_value",
        }
    }

    /// 日本語の正本文言。
    pub fn message(&self) -> String {
        let location = self.location();
        match &self.kind {
            ConfigErrorKind::ReadFailed(source) => format!(
                "設定ファイルを読めません: {}: {}",
                self.path.display(),
                source.message()
            ),
            ConfigErrorKind::InvalidLine => {
                format!("設定ファイルの書式が不正です: {location}")
            }
            ConfigErrorKind::MissingValue { key } => {
                format!("設定ファイルの値がありません: {location} ({key})")
            }
            ConfigErrorKind::UnknownKey { key } => {
                format!("設定ファイルの不明なキーです: {location} ({key})")
            }
            ConfigErrorKind::UnsupportedSafetyKey { key } => {
                format!("安全系オプションは設定ファイルで指定できません: {location} ({key})")
            }
            ConfigErrorKind::DuplicateKey { key } => {
                format!("設定ファイルのキーが重複しています: {location} ({key})")
            }
            ConfigErrorKind::InvalidValue { key, value } => {
                format!("設定ファイルの値が不正です: {location} ({key} = {value})")
            }
        }
    }

    fn location(&self) -> String {
        match self.line {
            Some(line) => format!("{}:{}", self.path.display(), line),
            None => self.path.display().to_string(),
        }
    }
}

fn error(path: &Path, line: usize, kind: ConfigErrorKind) -> ConfigError {
    ConfigError {
        path: path.to_path_buf(),
        line: Some(line),
        kind,
    }
}

fn parse_enum<T: ValueEnum>(
    path: &Path,
    line: usize,
    key: &str,
    value: &str,
) -> Result<T, ConfigError> {
    T::from_str(value, true).map_err(|_| {
        error(
            path,
            line,
            ConfigErrorKind::InvalidValue {
                key: key.to_owned(),
                value: value.to_owned(),
            },
        )
    })
}

fn set_once<T>(
    slot: &mut Option<T>,
    value: T,
    path: &Path,
    line: usize,
    key: &str,
) -> Result<(), ConfigError> {
    if slot.is_some() {
        return Err(error(
            path,
            line,
            ConfigErrorKind::DuplicateKey {
                key: key.to_owned(),
            },
        ));
    }
    *slot = Some(value);
    Ok(())
}

/// 設定ファイルの本文を解析する。
pub fn parse_config(path: &Path, text: &str) -> Result<Config, ConfigError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut config = Config::default();

    for (index, raw_line) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let Some((raw_key, raw_value)) = line.split_once('=') else {
            return Err(error(path, line_no, ConfigErrorKind::InvalidLine));
        };
        let raw_key = raw_key.trim();
        if raw_key.is_empty() {
            return Err(error(path, line_no, ConfigErrorKind::InvalidLine));
        }
        let key = raw_key.to_ascii_lowercase().replace('_', "-");
        if matches!(
            key.as_str(),
            "allow-delete" | "allow-network-delete" | "allow-recursive-delete"
        ) {
            return Err(error(
                path,
                line_no,
                ConfigErrorKind::UnsupportedSafetyKey { key },
            ));
        }
        let value = raw_value.trim();
        if value.is_empty() {
            return Err(error(path, line_no, ConfigErrorKind::MissingValue { key }));
        }
        match key.as_str() {
            "load" => {
                let parsed: LoadPreset = parse_enum(path, line_no, &key, value)?;
                set_once(&mut config.load, parsed, path, line_no, &key)?;
            }
            "profile" => {
                let parsed: ProfileOpt = parse_enum(path, line_no, &key, value)?;
                set_once(&mut config.profile, parsed, path, line_no, &key)?;
            }
            "metric" => {
                let parsed: MetricOpt = parse_enum(path, line_no, &key, value)?;
                if parsed == MetricOpt::SharedOnce {
                    return Err(error(
                        path,
                        line_no,
                        ConfigErrorKind::InvalidValue {
                            key,
                            value: value.to_owned(),
                        },
                    ));
                }
                set_once(&mut config.metric, parsed, path, line_no, &key)?;
            }
            "lang" => {
                let parsed: LangArg = parse_enum(path, line_no, &key, value)?;
                set_once(&mut config.lang, parsed, path, line_no, &key)?;
            }
            "units" => {
                let parsed: UnitSystemArg = parse_enum(path, line_no, &key, value)?;
                set_once(&mut config.units, parsed, path, line_no, &key)?;
            }
            "unit" => {
                let parsed: UnitArg = parse_enum(path, line_no, &key, value)?;
                set_once(&mut config.unit, parsed, path, line_no, &key)?;
            }
            "color" => {
                let parsed: ColorArg = parse_enum(path, line_no, &key, value)?;
                set_once(&mut config.color, parsed, path, line_no, &key)?;
            }
            "sort" => {
                let sort_value = value.to_ascii_lowercase();
                sort_value.parse::<crate::sort::SortSpec>().map_err(|_| {
                    error(
                        path,
                        line_no,
                        ConfigErrorKind::InvalidValue {
                            key: key.clone(),
                            value: value.to_owned(),
                        },
                    )
                })?;
                set_once(&mut config.sort, sort_value, path, line_no, &key)?;
            }
            _ => {
                return Err(error(path, line_no, ConfigErrorKind::UnknownKey { key }));
            }
        }
    }
    Ok(config)
}

/// OS のユーザー設定ディレクトリにある既定の設定ファイルパス。
///
/// - Windows: `%APPDATA%\dskr\config`
/// - macOS: `$HOME/Library/Application Support/dskr/config`
/// - その他 Unix: `$XDG_CONFIG_HOME/dskr/config`、なければ
///   `$HOME/.config/dskr/config`
pub fn default_config_path() -> Option<PathBuf> {
    default_config_path_with(
        |key| std::env::var_os(key),
        cfg!(windows),
        cfg!(target_os = "macos"),
    )
}

fn default_config_path_with(
    get: impl Fn(&str) -> Option<OsString>,
    windows: bool,
    macos: bool,
) -> Option<PathBuf> {
    let non_empty = |key: &str| get(key).filter(|value| !value.is_empty());
    if windows {
        non_empty("APPDATA").map(|value| PathBuf::from(value).join("dskr").join("config"))
    } else if macos {
        non_empty("HOME").map(|value| {
            PathBuf::from(value)
                .join("Library")
                .join("Application Support")
                .join("dskr")
                .join("config")
        })
    } else {
        non_empty("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| non_empty("HOME").map(|value| PathBuf::from(value).join(".config")))
            .map(|base| base.join("dskr").join("config"))
    }
}

fn read_error(path: &Path, source: std::io::Error) -> ConfigError {
    ConfigError {
        path: path.to_path_buf(),
        line: None,
        kind: ConfigErrorKind::ReadFailed(OsError::from_io(&source)),
    }
}

/// `Cli` の `--config` / `--no-config` に従って設定を読み込む。
///
/// 既定パスのファイルが存在しない場合は空の設定を返す。明示指定した
/// ファイルが読めない場合や、既定パスのファイルが壊れている場合はエラー。
pub fn load_for_cli(cli: &Cli) -> Result<Config, ConfigError> {
    if cli.no_config {
        return Ok(Config::default());
    }
    if let Some(path) = &cli.config {
        let text = std::fs::read_to_string(path).map_err(|e| read_error(path, e))?;
        return parse_config(path, &text);
    }
    let Some(path) = default_config_path() else {
        return Ok(Config::default());
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => parse_config(&path, &text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(read_error(&path, e)),
    }
}

fn provided_on_cli(matches: &ArgMatches, id: &str) -> bool {
    matches.value_source(id) == Some(ValueSource::CommandLine)
}

/// CLI で明示されていない項目に設定ファイルの既定値を適用する。
///
/// 優先順位は CLI > 設定ファイル > clap の組み込み既定値。
pub fn apply_to_cli(cli: &mut Cli, matches: &ArgMatches, config: &Config) {
    if !provided_on_cli(matches, "load") {
        if let Some(value) = config.load {
            cli.load = value;
        }
    }
    if !provided_on_cli(matches, "profile") {
        if let Some(value) = config.profile {
            cli.profile = value;
        }
    }
    if !provided_on_cli(matches, "metric") {
        if let Some(value) = config.metric {
            cli.metric = value;
        }
    }
    if !provided_on_cli(matches, "lang") {
        if let Some(value) = config.lang {
            cli.lang = Some(value);
        }
    }
    if !provided_on_cli(matches, "units") {
        if let Some(value) = config.units {
            cli.units = value;
        }
    }
    if !provided_on_cli(matches, "unit") {
        if let Some(value) = config.unit {
            cli.unit = value;
        }
    }
    if !provided_on_cli(matches, "color") {
        if let Some(value) = config.color {
            cli.color = value;
        }
    }
    if !provided_on_cli(matches, "sort") {
        if let Some(value) = &config.sort {
            cli.sort = Some(value.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::{CommandFactory, FromArgMatches};

    fn parse(text: &str) -> Result<Config, ConfigError> {
        parse_config(Path::new("config"), text)
    }

    fn parse_err(text: &str) -> ConfigError {
        parse(text).expect_err("invalid config must be rejected")
    }

    #[test]
    fn parses_all_supported_keys_with_comments_and_crlf() {
        let config = parse(
            "\u{feff}# comment\r\n\
             ; another comment\r\n\
             \r\n\
             load = low\r\n\
             profile = network\r\n\
             metric = logical\r\n\
             lang = ja\r\n\
             units = si\r\n\
             unit = mib\r\n\
             color = never\r\n\
             sort = name:asc\r\n",
        )
        .unwrap();
        assert_eq!(
            config,
            Config {
                load: Some(LoadPreset::Low),
                profile: Some(ProfileOpt::Network),
                metric: Some(MetricOpt::Logical),
                lang: Some(LangArg::Ja),
                units: Some(UnitSystemArg::Si),
                unit: Some(UnitArg::Mib),
                color: Some(ColorArg::Never),
                sort: Some("name:asc".to_string()),
            }
        );
    }

    #[test]
    fn accepts_case_insensitive_keys_and_values() {
        let config = parse("LOAD = LOW\nLang = EN\nUNITS = SI\nSort = MTIME:DESC\n").unwrap();
        assert_eq!(config.load, Some(LoadPreset::Low));
        assert_eq!(config.lang, Some(LangArg::En));
        assert_eq!(config.units, Some(UnitSystemArg::Si));
        assert_eq!(config.sort.as_deref(), Some("mtime:desc"));
    }

    #[test]
    fn rejects_safety_options() {
        for key in [
            "allow-delete",
            "allow_delete",
            "ALLOW-NETWORK-DELETE",
            "allow_recursive_delete",
        ] {
            let err = parse_err(&format!("{key} = true\n"));
            assert!(
                matches!(err.kind, ConfigErrorKind::UnsupportedSafetyKey { .. }),
                "{key}: {err:?}"
            );
            assert_eq!(err.code(), "config_unsupported_safety_key");
            assert_eq!(err.line, Some(1));
        }
    }

    #[test]
    fn rejects_unknown_duplicate_malformed_and_invalid_entries() {
        let err = parse_err("unknown = 1\n");
        assert_eq!(err.code(), "config_unknown_key");
        assert_eq!(err.line, Some(1));

        let err = parse_err("load = low\nload = max\n");
        assert_eq!(err.code(), "config_duplicate_key");
        assert_eq!(err.line, Some(2));

        let err = parse_err("load without equals\n");
        assert_eq!(err.code(), "config_invalid_line");

        let err = parse_err("load =\n");
        assert_eq!(err.code(), "config_missing_value");

        let err = parse_err("load = turbo\n");
        assert_eq!(err.code(), "config_invalid_value");

        // shared-once は --shared-blocks の CLI 指定が必要なため設定では拒否。
        let err = parse_err("metric = shared-once\n");
        assert_eq!(err.code(), "config_invalid_value");

        let err = parse_err("sort = unknown:sideways\n");
        assert_eq!(err.code(), "config_invalid_value");
    }

    #[test]
    fn cli_values_override_config_and_missing_cli_uses_config() {
        let matches = Cli::command()
            .try_get_matches_from([
                "dskr",
                ".",
                "--load",
                "max",
                "--lang",
                "en",
                "--sort",
                "count:asc",
            ])
            .unwrap();
        let mut cli = Cli::from_arg_matches(&matches).unwrap();
        let config = Config {
            load: Some(LoadPreset::Low),
            profile: Some(ProfileOpt::Network),
            metric: Some(MetricOpt::Logical),
            lang: Some(LangArg::Ja),
            units: Some(UnitSystemArg::Si),
            unit: Some(UnitArg::Mib),
            color: Some(ColorArg::Never),
            sort: Some("name:desc".to_string()),
        };
        apply_to_cli(&mut cli, &matches, &config);

        // CLI 明示が優先。
        assert_eq!(cli.load, LoadPreset::Max);
        assert_eq!(cli.lang, Some(LangArg::En));
        assert_eq!(cli.sort.as_deref(), Some("count:asc"));
        // CLI にない項目は設定ファイルから。
        assert_eq!(cli.profile, ProfileOpt::Network);
        assert_eq!(cli.metric, MetricOpt::Logical);
        assert_eq!(cli.units, UnitSystemArg::Si);
        assert_eq!(cli.unit, UnitArg::Mib);
        assert_eq!(cli.color, ColorArg::Never);
        // 安全系オプションは設定で変わらない。
        assert!(!cli.allow_delete);
        assert!(!cli.allow_network_delete);
        assert!(!cli.allow_recursive_delete);
    }

    #[test]
    fn default_config_path_follows_os_conventions() {
        let env = |key: &str| match key {
            "APPDATA" => Some(OsString::from(r"C:\Users\<user>\AppData\Roaming")),
            "HOME" => Some(OsString::from("/home/user")),
            "XDG_CONFIG_HOME" => Some(OsString::from("/home/user/.xdg")),
            _ => None,
        };
        assert_eq!(
            default_config_path_with(env, true, false),
            Some(
                PathBuf::from(r"C:\Users\<user>\AppData\Roaming")
                    .join("dskr")
                    .join("config")
            )
        );
        assert_eq!(
            default_config_path_with(env, false, true),
            Some(
                PathBuf::from("/home/user")
                    .join("Library")
                    .join("Application Support")
                    .join("dskr")
                    .join("config")
            )
        );
        assert_eq!(
            default_config_path_with(env, false, false),
            Some(PathBuf::from("/home/user/.xdg").join("dskr").join("config"))
        );
        let no_xdg = |key: &str| (key == "HOME").then(|| OsString::from("/home/user"));
        assert_eq!(
            default_config_path_with(no_xdg, false, false),
            Some(
                PathBuf::from("/home/user")
                    .join(".config")
                    .join("dskr")
                    .join("config")
            )
        );
        assert_eq!(default_config_path_with(|_| None, true, false), None);
    }
}
