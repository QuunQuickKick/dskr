//! ユーザー既定値の設定ファイル。
//!
//! `--config` で指定したファイル、または OS のユーザー設定パスにあるファイルを
//! 読み込む。CLI で明示した値が常に優先し、設定ファイルは組み込み既定値より
//! 優先する。削除の許可など安全系オプションは設定ファイルで指定できない。
//! 表示・性能・出力の既定値だけでなく、走査条件 (除外 / 最小サイズ / 深さ / ノード数 /
//! リンクたどり / ファイルシステム境界) も設定できる。
//!
//! 書式は 1 行 1 項目の `key = value`。`#` / `;` で始まる行はコメント、
//! 空行は無視する。値はクォートせず、CLI と同じ表記を使う。`[path <絶対パス>]`
//! のセクションで、そのパス配下を走査するときだけ有効な値を指定できる。
//! 表示・性能の既定値に加え、除外 / サイズ / 深さ / リンクたどりなどの走査条件も
//! 指定できる。`exclude` のみ同一スコープ内で複数行を書け、より具体的なスコープ
//! または CLI の `--exclude` がリスト全体を置き換える。

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use clap::parser::ValueSource;
use clap::{ArgMatches, ValueEnum};

use crate::cli::{
    Cli, ColorArg, IoPriority, LangArg, LoadPreset, MetricOpt, ProfileOpt, UnitArg, UnitSystemArg,
};
use crate::oserror::OsError;

/// 設定ファイルから読み込んだ既定値。`None` の項目は組み込み既定値を使う。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfigValues {
    pub load: Option<LoadPreset>,
    pub profile: Option<ProfileOpt>,
    pub metric: Option<MetricOpt>,
    pub lang: Option<LangArg>,
    pub units: Option<UnitSystemArg>,
    pub unit: Option<UnitArg>,
    pub color: Option<ColorArg>,
    pub sort: Option<String>,
    pub exclude: Option<Vec<String>>,
    pub exclude_hidden: Option<bool>,
    pub min_size: Option<String>,
    pub max_depth: Option<u16>,
    pub max_nodes: Option<u64>,
    pub follow_links: Option<bool>,
    pub one_file_system: Option<bool>,
    pub local_only: Option<bool>,
    pub depth: Option<usize>,
    pub ascii: Option<bool>,
    pub skip_cloud_placeholders: Option<bool>,
    pub threads: Option<usize>,
    pub nice: Option<i32>,
    pub io_priority: Option<IoPriority>,
    pub max_entries_per_sec: Option<u64>,
    pub pause_on_start: Option<bool>,
}

/// パス配下専用の設定。パスは字句的に正規化済みの絶対パス。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathRule {
    pub path: PathBuf,
    pub values: ConfigValues,
}

/// 設定ファイル全体。グローバル既定値とパス別ルールを持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub defaults: ConfigValues,
    pub paths: Vec<PathRule>,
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
    InvalidSection { value: String },
    InvalidPath { value: String },
    DuplicateSection { path: String },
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
            ConfigErrorKind::InvalidSection { .. } => "config_invalid_section",
            ConfigErrorKind::InvalidPath { .. } => "config_invalid_path",
            ConfigErrorKind::DuplicateSection { .. } => "config_duplicate_section",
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
            ConfigErrorKind::InvalidSection { value } => {
                format!("設定ファイルのセクションが不正です: {location} ({value})")
            }
            ConfigErrorKind::InvalidPath { value } => {
                format!("設定ファイルのパスが絶対パスではありません: {location} ({value})")
            }
            ConfigErrorKind::DuplicateSection { path } => {
                format!("設定ファイルのパスセクションが重複しています: {location} ({path})")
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

fn parse_bool(path: &Path, line: usize, key: &str, value: &str) -> Result<bool, ConfigError> {
    match value.to_ascii_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(error(
            path,
            line,
            ConfigErrorKind::InvalidValue {
                key: key.to_owned(),
                value: value.to_owned(),
            },
        )),
    }
}

fn parse_number<T: std::str::FromStr>(
    path: &Path,
    line: usize,
    key: &str,
    value: &str,
) -> Result<T, ConfigError> {
    value.parse::<T>().map_err(|_| {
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

fn parse_values(
    path: &Path,
    line_no: usize,
    raw_key: &str,
    raw_value: &str,
    values: &mut ConfigValues,
) -> Result<(), ConfigError> {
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
            set_once(&mut values.load, parsed, path, line_no, &key)?;
        }
        "profile" => {
            let parsed: ProfileOpt = parse_enum(path, line_no, &key, value)?;
            set_once(&mut values.profile, parsed, path, line_no, &key)?;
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
            set_once(&mut values.metric, parsed, path, line_no, &key)?;
        }
        "lang" => {
            let parsed: LangArg = parse_enum(path, line_no, &key, value)?;
            set_once(&mut values.lang, parsed, path, line_no, &key)?;
        }
        "units" => {
            let parsed: UnitSystemArg = parse_enum(path, line_no, &key, value)?;
            set_once(&mut values.units, parsed, path, line_no, &key)?;
        }
        "unit" => {
            let parsed: UnitArg = parse_enum(path, line_no, &key, value)?;
            set_once(&mut values.unit, parsed, path, line_no, &key)?;
        }
        "color" => {
            let parsed: ColorArg = parse_enum(path, line_no, &key, value)?;
            set_once(&mut values.color, parsed, path, line_no, &key)?;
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
            set_once(&mut values.sort, sort_value, path, line_no, &key)?;
        }
        "exclude" => {
            // exclude は同一スコープ内で複数回指定できる。値のパターンは
            // 大文字小文字を保持する (Windows の一致規則は glob_match 側)。
            values
                .exclude
                .get_or_insert_with(Vec::new)
                .push(value.to_owned());
        }
        "exclude-hidden" => {
            let parsed = parse_bool(path, line_no, &key, value)?;
            set_once(&mut values.exclude_hidden, parsed, path, line_no, &key)?;
        }
        "min-size" => {
            if crate::format::parse_size(value).is_none() {
                return Err(error(
                    path,
                    line_no,
                    ConfigErrorKind::InvalidValue {
                        key,
                        value: value.to_owned(),
                    },
                ));
            }
            set_once(
                &mut values.min_size,
                value.to_ascii_lowercase(),
                path,
                line_no,
                &key,
            )?;
        }
        "max-depth" => {
            let parsed: u16 = parse_number(path, line_no, &key, value)?;
            set_once(&mut values.max_depth, parsed, path, line_no, &key)?;
        }
        "max-nodes" => {
            let parsed: u64 = parse_number(path, line_no, &key, value)?;
            set_once(&mut values.max_nodes, parsed, path, line_no, &key)?;
        }
        "follow-links" => {
            let parsed = parse_bool(path, line_no, &key, value)?;
            set_once(&mut values.follow_links, parsed, path, line_no, &key)?;
        }
        "one-file-system" => {
            let parsed = parse_bool(path, line_no, &key, value)?;
            set_once(&mut values.one_file_system, parsed, path, line_no, &key)?;
        }
        "local-only" => {
            let parsed = parse_bool(path, line_no, &key, value)?;
            set_once(&mut values.local_only, parsed, path, line_no, &key)?;
        }
        "depth" => {
            let parsed: usize = parse_number(path, line_no, &key, value)?;
            set_once(&mut values.depth, parsed, path, line_no, &key)?;
        }
        "ascii" => {
            let parsed = parse_bool(path, line_no, &key, value)?;
            set_once(&mut values.ascii, parsed, path, line_no, &key)?;
        }
        "skip-cloud-placeholders" => {
            let parsed = parse_bool(path, line_no, &key, value)?;
            set_once(
                &mut values.skip_cloud_placeholders,
                parsed,
                path,
                line_no,
                &key,
            )?;
        }
        "threads" => {
            let parsed: usize = parse_number(path, line_no, &key, value)?;
            set_once(&mut values.threads, parsed, path, line_no, &key)?;
        }
        "nice" => {
            let parsed: i32 = parse_number(path, line_no, &key, value)?;
            set_once(&mut values.nice, parsed, path, line_no, &key)?;
        }
        "io-priority" => {
            let parsed: IoPriority = parse_enum(path, line_no, &key, value)?;
            set_once(&mut values.io_priority, parsed, path, line_no, &key)?;
        }
        "max-entries-per-sec" => {
            let parsed: u64 = parse_number(path, line_no, &key, value)?;
            set_once(&mut values.max_entries_per_sec, parsed, path, line_no, &key)?;
        }
        "pause-on-start" => {
            let parsed = parse_bool(path, line_no, &key, value)?;
            set_once(&mut values.pause_on_start, parsed, path, line_no, &key)?;
        }
        _ => {
            return Err(error(path, line_no, ConfigErrorKind::UnknownKey { key }));
        }
    }
    Ok(())
}

/// 設定ファイルの本文を解析する。
pub fn parse_config(path: &Path, text: &str) -> Result<Config, ConfigError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut config = Config::default();
    let mut current_rule: Option<usize> = None;

    for (index, raw_line) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') {
            let Some(inner) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
                return Err(error(
                    path,
                    line_no,
                    ConfigErrorKind::InvalidSection {
                        value: line.to_owned(),
                    },
                ));
            };
            let inner = inner.trim();
            let mut parts = inner.splitn(2, char::is_whitespace);
            let name = parts.next().unwrap_or("");
            let path_text = parts.next().unwrap_or("").trim();
            if !name.eq_ignore_ascii_case("path") || path_text.is_empty() {
                return Err(error(
                    path,
                    line_no,
                    ConfigErrorKind::InvalidSection {
                        value: line.to_owned(),
                    },
                ));
            }
            let raw_path = Path::new(path_text);
            if !raw_path.is_absolute() {
                return Err(error(
                    path,
                    line_no,
                    ConfigErrorKind::InvalidPath {
                        value: path_text.to_owned(),
                    },
                ));
            }
            let normalized = normalize_lexical(raw_path);
            if normalized.as_os_str().is_empty() {
                return Err(error(
                    path,
                    line_no,
                    ConfigErrorKind::InvalidPath {
                        value: path_text.to_owned(),
                    },
                ));
            }
            let keys = component_keys(&normalized);
            if config
                .paths
                .iter()
                .any(|rule| component_keys(&rule.path) == keys)
            {
                return Err(error(
                    path,
                    line_no,
                    ConfigErrorKind::DuplicateSection {
                        path: path_text.to_owned(),
                    },
                ));
            }
            config.paths.push(PathRule {
                path: normalized,
                values: ConfigValues::default(),
            });
            current_rule = Some(config.paths.len() - 1);
            continue;
        }
        let Some((raw_key, raw_value)) = line.split_once('=') else {
            return Err(error(path, line_no, ConfigErrorKind::InvalidLine));
        };
        let values = match current_rule {
            Some(index) => &mut config.paths[index].values,
            None => &mut config.defaults,
        };
        parse_values(path, line_no, raw_key, raw_value, values)?;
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
/// 優先順位は CLI > 一致したパスセクション (より具体的なパスが優先) >
/// グローバル既定値 > clap の組み込み既定値。パス一致は字句的に正規化した
/// 絶対パスのコンポーネント比較で行い、シンボリックリンクは解決しない。
pub fn apply_to_cli(cli: &mut Cli, matches: &ArgMatches, config: &Config) {
    let mut values = config.defaults.clone();
    if let Some(root_keys) = current_root_keys(cli.path.as_deref()) {
        let mut matching: Vec<(&PathRule, Vec<OsString>)> = config
            .paths
            .iter()
            .filter_map(|rule| {
                let keys = component_keys(&rule.path);
                rule_matches(&root_keys, &keys).then_some((rule, keys))
            })
            .collect();
        // 浅いパスから順に適用し、より具体的なセクションのキーで上書きする。
        matching.sort_by_key(|(_, keys)| keys.len());
        for (rule, _) in matching {
            merge_values(&mut values, &rule.values);
        }
    }
    apply_values(cli, matches, &values);
}

fn apply_values(cli: &mut Cli, matches: &ArgMatches, values: &ConfigValues) {
    if !provided_on_cli(matches, "load") {
        if let Some(value) = values.load {
            cli.load = value;
        }
    }
    if !provided_on_cli(matches, "profile") {
        if let Some(value) = values.profile {
            cli.profile = value;
        }
    }
    if !provided_on_cli(matches, "metric") {
        if let Some(value) = values.metric {
            cli.metric = value;
        }
    }
    if !provided_on_cli(matches, "lang") {
        if let Some(value) = values.lang {
            cli.lang = Some(value);
        }
    }
    if !provided_on_cli(matches, "units") {
        if let Some(value) = values.units {
            cli.units = value;
        }
    }
    if !provided_on_cli(matches, "unit") {
        if let Some(value) = values.unit {
            cli.unit = value;
        }
    }
    if !provided_on_cli(matches, "color") {
        if let Some(value) = values.color {
            cli.color = value;
        }
    }
    if !provided_on_cli(matches, "sort") {
        if let Some(value) = &values.sort {
            cli.sort = Some(value.clone());
        }
    }
    if !provided_on_cli(matches, "exclude") {
        if let Some(value) = &values.exclude {
            cli.exclude = value.clone();
        }
    }
    if !provided_on_cli(matches, "exclude_hidden") {
        if let Some(value) = values.exclude_hidden {
            cli.exclude_hidden = value;
        }
    }
    if !provided_on_cli(matches, "min_size") {
        if let Some(value) = &values.min_size {
            cli.min_size = Some(value.clone());
        }
    }
    if !provided_on_cli(matches, "max_depth") {
        if let Some(value) = values.max_depth {
            cli.max_depth = Some(value);
        }
    }
    if !provided_on_cli(matches, "max_nodes") {
        if let Some(value) = values.max_nodes {
            cli.max_nodes = value;
        }
    }
    if !provided_on_cli(matches, "follow_links") {
        if let Some(value) = values.follow_links {
            cli.follow_links = value;
        }
    }
    if !provided_on_cli(matches, "one_file_system") {
        if let Some(value) = values.one_file_system {
            cli.one_file_system = value;
        }
    }
    if !provided_on_cli(matches, "local_only") {
        if let Some(value) = values.local_only {
            cli.local_only = value;
        }
    }
    if !provided_on_cli(matches, "depth") {
        if let Some(value) = values.depth {
            cli.depth = Some(value);
        }
    }
    if !provided_on_cli(matches, "ascii") {
        if let Some(value) = values.ascii {
            cli.ascii = value;
        }
    }
    if !provided_on_cli(matches, "skip_cloud_placeholders") {
        if let Some(value) = values.skip_cloud_placeholders {
            cli.skip_cloud_placeholders = value;
        }
    }
    if !provided_on_cli(matches, "threads") {
        if let Some(value) = values.threads {
            cli.threads = Some(value);
        }
    }
    if !provided_on_cli(matches, "nice") {
        if let Some(value) = values.nice {
            cli.nice = Some(value);
        }
    }
    if !provided_on_cli(matches, "io_priority") {
        if let Some(value) = values.io_priority {
            cli.io_priority = Some(value);
        }
    }
    if !provided_on_cli(matches, "max_entries_per_sec") {
        if let Some(value) = values.max_entries_per_sec {
            cli.max_entries_per_sec = Some(value);
        }
    }
    if !provided_on_cli(matches, "pause_on_start") {
        if let Some(value) = values.pause_on_start {
            cli.pause_on_start = value;
        }
    }
}

fn merge_values(dst: &mut ConfigValues, src: &ConfigValues) {
    if src.load.is_some() {
        dst.load = src.load;
    }
    if src.profile.is_some() {
        dst.profile = src.profile;
    }
    if src.metric.is_some() {
        dst.metric = src.metric;
    }
    if src.lang.is_some() {
        dst.lang = src.lang;
    }
    if src.units.is_some() {
        dst.units = src.units;
    }
    if src.unit.is_some() {
        dst.unit = src.unit;
    }
    if src.color.is_some() {
        dst.color = src.color;
    }
    if src.sort.is_some() {
        dst.sort = src.sort.clone();
    }
    if src.exclude.is_some() {
        dst.exclude = src.exclude.clone();
    }
    if src.exclude_hidden.is_some() {
        dst.exclude_hidden = src.exclude_hidden;
    }
    if src.min_size.is_some() {
        dst.min_size = src.min_size.clone();
    }
    if src.max_depth.is_some() {
        dst.max_depth = src.max_depth;
    }
    if src.max_nodes.is_some() {
        dst.max_nodes = src.max_nodes;
    }
    if src.follow_links.is_some() {
        dst.follow_links = src.follow_links;
    }
    if src.one_file_system.is_some() {
        dst.one_file_system = src.one_file_system;
    }
    if src.local_only.is_some() {
        dst.local_only = src.local_only;
    }
    if src.depth.is_some() {
        dst.depth = src.depth;
    }
    if src.ascii.is_some() {
        dst.ascii = src.ascii;
    }
    if src.skip_cloud_placeholders.is_some() {
        dst.skip_cloud_placeholders = src.skip_cloud_placeholders;
    }
    if src.threads.is_some() {
        dst.threads = src.threads;
    }
    if src.nice.is_some() {
        dst.nice = src.nice;
    }
    if src.io_priority.is_some() {
        dst.io_priority = src.io_priority;
    }
    if src.max_entries_per_sec.is_some() {
        dst.max_entries_per_sec = src.max_entries_per_sec;
    }
    if src.pause_on_start.is_some() {
        dst.pause_on_start = src.pause_on_start;
    }
}

fn current_root_keys(path: Option<&Path>) -> Option<Vec<OsString>> {
    let raw = path.unwrap_or_else(|| Path::new("."));
    let absolute = std::path::absolute(raw).ok()?;
    let normalized = normalize_lexical(&absolute);
    if normalized.as_os_str().is_empty() {
        return None;
    }
    Some(component_keys(&normalized))
}

fn rule_matches(root_keys: &[OsString], rule_keys: &[OsString]) -> bool {
    !rule_keys.is_empty()
        && root_keys.len() >= rule_keys.len()
        && root_keys[..rule_keys.len()] == rule_keys[..]
}

/// 字句的に `.` / `..` を除去し、Windows の拡張長プレフィックスを外す。
fn normalize_lexical(path: &Path) -> PathBuf {
    let stripped = strip_verbatim(path);
    let mut out = PathBuf::new();
    for component in stripped.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            _ => out.push(component.as_os_str()),
        }
    }
    out
}

fn component_keys(path: &Path) -> Vec<OsString> {
    path.components().map(component_key).collect()
}

fn component_key(component: Component<'_>) -> OsString {
    let value = component.as_os_str();
    #[cfg(windows)]
    {
        // プレフィックスは入力の区切り文字 (\\ と //) を保持するため統一する。
        let key = value.to_string_lossy().to_lowercase().replace('/', "\\");
        OsString::from(key)
    }
    #[cfg(not(windows))]
    {
        value.to_os_string()
    }
}

#[cfg(windows)]
fn strip_verbatim(path: &Path) -> PathBuf {
    let text = path.as_os_str().to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        if let Some(unc) = rest.strip_prefix("UNC\\") {
            return PathBuf::from(format!(r"\\{unc}"));
        }
        return PathBuf::from(rest);
    }
    path.to_path_buf()
}

#[cfg(not(windows))]
fn strip_verbatim(path: &Path) -> PathBuf {
    path.to_path_buf()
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

    fn abs_path(segments: &[&str]) -> PathBuf {
        let mut path = if cfg!(windows) {
            PathBuf::from(r"C:\")
        } else {
            PathBuf::from("/")
        };
        for segment in segments {
            path.push(segment);
        }
        path
    }

    fn cli_for(root: &Path, extra: &[&str]) -> (Cli, ArgMatches) {
        let root = root.to_string_lossy().into_owned();
        let mut args = vec!["dskr", root.as_str()];
        args.extend_from_slice(extra);
        let matches = Cli::command().try_get_matches_from(args).unwrap();
        let cli = Cli::from_arg_matches(&matches).unwrap();
        (cli, matches)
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
             sort = name:asc\r\n\
             exclude = *.tmp\r\n\
             exclude = node_modules\r\n\
             exclude-hidden = true\r\n\
             min-size = 10M\r\n\
             max-depth = 4\r\n\
             max-nodes = 1000000\r\n\
             follow-links = true\r\n\
             one-file-system = true\r\n\
             local-only = true\r\n\
             depth = 2\r\n\
             ascii = true\r\n\
             skip-cloud-placeholders = true\r\n\
             threads = 8\r\n\
             nice = 5\r\n\
             io-priority = low\r\n\
             max-entries-per-sec = 500\r\n\
             pause-on-start = true\r\n",
        )
        .unwrap();
        assert_eq!(
            config.defaults,
            ConfigValues {
                load: Some(LoadPreset::Low),
                profile: Some(ProfileOpt::Network),
                metric: Some(MetricOpt::Logical),
                lang: Some(LangArg::Ja),
                units: Some(UnitSystemArg::Si),
                unit: Some(UnitArg::Mib),
                color: Some(ColorArg::Never),
                sort: Some("name:asc".to_string()),
                exclude: Some(vec!["*.tmp".to_string(), "node_modules".to_string()]),
                exclude_hidden: Some(true),
                min_size: Some("10m".to_string()),
                max_depth: Some(4),
                max_nodes: Some(1_000_000),
                follow_links: Some(true),
                one_file_system: Some(true),
                local_only: Some(true),
                depth: Some(2),
                ascii: Some(true),
                skip_cloud_placeholders: Some(true),
                threads: Some(8),
                nice: Some(5),
                io_priority: Some(IoPriority::Low),
                max_entries_per_sec: Some(500),
                pause_on_start: Some(true),
            }
        );
        assert!(config.paths.is_empty());
    }

    #[test]
    fn accepts_case_insensitive_keys_and_values() {
        let config = parse(
            "LOAD = LOW\n\
             Lang = EN\n\
             UNITS = SI\n\
             Sort = MTIME:DESC\n\
             EXCLUDE_HIDDEN = TRUE\n\
             MIN_SIZE = 2M\n\
             FOLLOW_LINKS = TRUE\n\
             ONE_FILE_SYSTEM = TRUE\n\
             LOCAL_ONLY = TRUE\n\
             DEPTH = 3\n\
             ASCII = TRUE\n\
             SKIP_CLOUD_PLACEHOLDERS = TRUE\n\
             THREADS = 4\n\
             NICE = 0\n\
             IO_PRIORITY = NORMAL\n\
             MAX_ENTRIES_PER_SEC = 50\n\
             PAUSE_ON_START = TRUE\n",
        )
        .unwrap();
        assert_eq!(config.defaults.load, Some(LoadPreset::Low));
        assert_eq!(config.defaults.lang, Some(LangArg::En));
        assert_eq!(config.defaults.units, Some(UnitSystemArg::Si));
        assert_eq!(config.defaults.sort.as_deref(), Some("mtime:desc"));
        assert_eq!(config.defaults.exclude_hidden, Some(true));
        assert_eq!(config.defaults.min_size.as_deref(), Some("2m"));
        assert_eq!(config.defaults.follow_links, Some(true));
        assert_eq!(config.defaults.one_file_system, Some(true));
        assert_eq!(config.defaults.local_only, Some(true));
        assert_eq!(config.defaults.depth, Some(3));
        assert_eq!(config.defaults.ascii, Some(true));
        assert_eq!(config.defaults.skip_cloud_placeholders, Some(true));
        assert_eq!(config.defaults.threads, Some(4));
        assert_eq!(config.defaults.nice, Some(0));
        assert_eq!(config.defaults.io_priority, Some(IoPriority::Normal));
        assert_eq!(config.defaults.max_entries_per_sec, Some(50));
        assert_eq!(config.defaults.pause_on_start, Some(true));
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

        let safe_root = abs_path(&["safe"]);
        let err = parse_err(&format!(
            "[path {}]\nallow-delete = true\n",
            safe_root.display()
        ));
        assert_eq!(err.code(), "config_unsupported_safety_key");
        assert_eq!(err.line, Some(2));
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
    fn scan_condition_values_are_validated() {
        for text in [
            "exclude-hidden = yes\n",
            "min-size = 12XB\n",
            "max-depth = -1\n",
            "max-depth = 70000\n",
            "max-nodes = -1\n",
            "follow-links = 1\n",
            "one-file-system = maybe\n",
            "local-only = on\n",
        ] {
            let err = parse_err(text);
            assert_eq!(err.code(), "config_invalid_value", "{text}: {err:?}");
            assert_eq!(err.line, Some(1), "{text}");
        }

        let err = parse_err("max-depth = 1\nmax-depth = 2\n");
        assert_eq!(err.code(), "config_duplicate_key");
        assert_eq!(err.line, Some(2));

        // exclude だけは同一スコープ内で繰り返してリストを増やせる。
        let config = parse("exclude = *.tmp\nexclude = node_modules\n").unwrap();
        assert_eq!(
            config.defaults.exclude,
            Some(vec!["*.tmp".to_string(), "node_modules".to_string()])
        );
    }

    #[test]
    fn additional_default_values_are_validated() {
        for text in [
            "depth = -1\n",
            "depth = abc\n",
            "ascii = yes\n",
            "skip-cloud-placeholders = 1\n",
            "threads = -1\n",
            "threads = 1.5\n",
            "nice = high\n",
            "io-priority = turbo\n",
            "max-entries-per-sec = -5\n",
            "pause-on-start = maybe\n",
        ] {
            let err = parse_err(text);
            assert_eq!(err.code(), "config_invalid_value", "{text}: {err:?}");
            assert_eq!(err.line, Some(1), "{text}");
        }

        let err = parse_err("depth = 1\ndepth = 2\n");
        assert_eq!(err.code(), "config_duplicate_key");
        assert_eq!(err.line, Some(2));
    }

    #[test]
    fn parses_and_normalizes_path_sections() {
        let base = abs_path(&["base"]);
        let rule_path = base.join("sub").join("..").join("target");
        let config = parse(&format!(
            "load = low\n[path {}]\nprofile = network\nmetric = logical\n",
            rule_path.display()
        ))
        .unwrap();
        assert_eq!(config.defaults.load, Some(LoadPreset::Low));
        assert_eq!(config.defaults.profile, None);
        assert_eq!(config.paths.len(), 1);
        assert_eq!(
            config.paths[0].path,
            normalize_lexical(&base.join("target"))
        );
        assert_eq!(config.paths[0].values.profile, Some(ProfileOpt::Network));
        assert_eq!(config.paths[0].values.metric, Some(MetricOpt::Logical));
    }

    #[test]
    fn rejects_invalid_and_duplicate_path_sections() {
        let err = parse_err("[other /tmp]\n");
        assert_eq!(err.code(), "config_invalid_section");

        let err = parse_err("[path]\n");
        assert_eq!(err.code(), "config_invalid_section");

        let err = parse_err("[path relative/path]\n");
        assert_eq!(err.code(), "config_invalid_path");

        let base = abs_path(&["base"]);
        let duplicate = base.join("sub").join("..");
        let err = parse_err(&format!(
            "[path {}]\n[path {}]\n",
            base.display(),
            duplicate.display()
        ));
        assert_eq!(err.code(), "config_duplicate_section");
        assert_eq!(err.line, Some(2));
    }

    #[test]
    fn path_sections_merge_by_specificity_and_cli_still_wins() {
        let base = abs_path(&["base"]);
        let project = base.join("project");
        let sub = project.join("sub");
        let config = parse(&format!(
            "units = iec\n\
             [path {}]\n\
             profile = network\n\
             units = si\n\
             [path {}]\n\
             load = low\n\
             profile = local\n\
             color = never\n",
            base.display(),
            project.display()
        ))
        .unwrap();

        let (mut cli, matches) = cli_for(&sub, &["--load", "max"]);
        apply_to_cli(&mut cli, &matches, &config);
        assert_eq!(cli.load, LoadPreset::Max);
        assert_eq!(cli.profile, ProfileOpt::Local);
        assert_eq!(cli.units, UnitSystemArg::Si);
        assert_eq!(cli.color, ColorArg::Never);

        // プレフィックスの境界をまたぐ兄弟ディレクトリには一致しない。
        let sibling = base.join("project2");
        let (mut cli, matches) = cli_for(&sibling, &[]);
        apply_to_cli(&mut cli, &matches, &config);
        assert_eq!(cli.profile, ProfileOpt::Network);
        assert_eq!(cli.units, UnitSystemArg::Si);
        assert_eq!(cli.color, ColorArg::Auto);
        assert_eq!(cli.load, LoadPreset::Normal);
        assert!(!cli.allow_delete);
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths_match_case_insensitively_and_ignore_slashes_or_verbatim_prefix() {
        let config = parse("[path //SERVER/Share/Data]\nunits = si\n").unwrap();
        let root = Path::new(r"\\server\share\data\sub");
        let (mut cli, matches) = cli_for(root, &[]);
        apply_to_cli(&mut cli, &matches, &config);
        assert_eq!(cli.units, UnitSystemArg::Si);

        let verbatim_root = Path::new(r"\\?\UNC\SERVER\share\DATA\sub");
        let (mut cli, matches) = cli_for(verbatim_root, &[]);
        apply_to_cli(&mut cli, &matches, &config);
        assert_eq!(cli.units, UnitSystemArg::Si);
    }

    #[cfg(unix)]
    #[test]
    fn unix_paths_are_case_sensitive() {
        let config = parse("[path /base/project]\nunits = si\n").unwrap();
        let (mut cli, matches) = cli_for(Path::new("/Base/Project/sub"), &[]);
        apply_to_cli(&mut cli, &matches, &config);
        assert_eq!(cli.units, UnitSystemArg::Iec);

        let (mut cli, matches) = cli_for(Path::new("/base/project/sub"), &[]);
        apply_to_cli(&mut cli, &matches, &config);
        assert_eq!(cli.units, UnitSystemArg::Si);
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
            defaults: ConfigValues {
                load: Some(LoadPreset::Low),
                profile: Some(ProfileOpt::Network),
                metric: Some(MetricOpt::Logical),
                lang: Some(LangArg::Ja),
                units: Some(UnitSystemArg::Si),
                unit: Some(UnitArg::Mib),
                color: Some(ColorArg::Never),
                sort: Some("name:desc".to_string()),
                ..ConfigValues::default()
            },
            paths: Vec::new(),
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
    fn scan_conditions_merge_by_path_and_cli_wins() {
        let base = abs_path(&["base"]);
        let project = base.join("project");
        let sub = project.join("sub");
        let other = base.join("other");
        let elsewhere = abs_path(&["elsewhere"]);
        let config = parse(&format!(
            "exclude = *.tmp\n\
             exclude = cache\n\
             exclude-hidden = false\n\
             min-size = 1K\n\
             max-depth = 1\n\
             max-nodes = 100\n\
             follow-links = false\n\
             one-file-system = false\n\
             local-only = false\n\
             [path {}]\n\
             exclude = *.log\n\
             exclude = node_modules\n\
             exclude-hidden = true\n\
             min-size = 2M\n\
             max-depth = 2\n\
             max-nodes = 200\n\
             follow-links = true\n\
             one-file-system = true\n\
             local-only = true\n\
             [path {}]\n\
             exclude = *.bak\n\
             exclude-hidden = false\n\
             min-size = 3M\n\
             max-depth = 3\n\
             max-nodes = 300\n\
             follow-links = false\n\
             one-file-system = false\n\
             local-only = false\n",
            base.display(),
            project.display()
        ))
        .unwrap();

        // 最も具体的な project セクションが base セクションを上書きする。
        let (mut cli, matches) = cli_for(&sub, &[]);
        apply_to_cli(&mut cli, &matches, &config);
        assert_eq!(cli.exclude, vec!["*.bak".to_string()]);
        assert!(!cli.exclude_hidden);
        assert_eq!(cli.min_size.as_deref(), Some("3m"));
        assert_eq!(cli.max_depth, Some(3));
        assert_eq!(cli.max_nodes, 300);
        assert!(!cli.follow_links);
        assert!(!cli.one_file_system);
        assert!(!cli.local_only);

        // base 配下の別ディレクトリには base セクションだけが適用される。
        let (mut cli, matches) = cli_for(&other, &[]);
        apply_to_cli(&mut cli, &matches, &config);
        assert_eq!(
            cli.exclude,
            vec!["*.log".to_string(), "node_modules".to_string()]
        );
        assert!(cli.exclude_hidden);
        assert_eq!(cli.min_size.as_deref(), Some("2m"));
        assert_eq!(cli.max_depth, Some(2));
        assert_eq!(cli.max_nodes, 200);
        assert!(cli.follow_links);
        assert!(cli.one_file_system);
        assert!(cli.local_only);

        // どのパスセクションにも一致しなければグローバル既定値を使う。
        let (mut cli, matches) = cli_for(&elsewhere, &[]);
        apply_to_cli(&mut cli, &matches, &config);
        assert_eq!(cli.exclude, vec!["*.tmp".to_string(), "cache".to_string()]);
        assert!(!cli.exclude_hidden);
        assert_eq!(cli.min_size.as_deref(), Some("1k"));
        assert_eq!(cli.max_depth, Some(1));
        assert_eq!(cli.max_nodes, 100);
        assert!(!cli.follow_links);
        assert!(!cli.one_file_system);
        assert!(!cli.local_only);

        // CLI の明示値は一致したセクションより優先する。
        let (mut cli, matches) = cli_for(
            &sub,
            &[
                "--exclude",
                "*.cli",
                "--exclude",
                "cli-cache",
                "--exclude-hidden",
                "--min-size",
                "4M",
                "--max-depth",
                "5",
                "--max-nodes",
                "400",
                "--follow-links",
                "--one-file-system",
                "--local-only",
            ],
        );
        apply_to_cli(&mut cli, &matches, &config);
        assert_eq!(
            cli.exclude,
            vec!["*.cli".to_string(), "cli-cache".to_string()]
        );
        assert!(cli.exclude_hidden);
        assert_eq!(cli.min_size.as_deref(), Some("4M"));
        assert_eq!(cli.max_depth, Some(5));
        assert_eq!(cli.max_nodes, 400);
        assert!(cli.follow_links);
        assert!(cli.one_file_system);
        assert!(cli.local_only);
    }

    #[test]
    fn additional_defaults_merge_by_path_and_cli_wins() {
        let base = abs_path(&["base"]);
        let project = base.join("project");
        let sub = project.join("sub");
        let other = base.join("other");
        let elsewhere = abs_path(&["elsewhere"]);
        let config = parse(&format!(
            "depth = 1\n\
             ascii = false\n\
             skip-cloud-placeholders = false\n\
             threads = 2\n\
             nice = 1\n\
             io-priority = idle\n\
             max-entries-per-sec = 50\n\
             pause-on-start = false\n\
             [path {}]\n\
             depth = 2\n\
             ascii = true\n\
             skip-cloud-placeholders = true\n\
             threads = 3\n\
             nice = 5\n\
             io-priority = low\n\
             max-entries-per-sec = 100\n\
             pause-on-start = true\n\
             [path {}]\n\
             depth = 3\n\
             ascii = false\n\
             skip-cloud-placeholders = false\n\
             threads = 4\n\
             nice = 10\n\
             io-priority = normal\n\
             max-entries-per-sec = 200\n\
             pause-on-start = false\n",
            base.display(),
            project.display()
        ))
        .unwrap();

        let (mut cli, matches) = cli_for(&sub, &[]);
        apply_to_cli(&mut cli, &matches, &config);
        assert_eq!(cli.depth, Some(3));
        assert!(!cli.ascii);
        assert!(!cli.skip_cloud_placeholders);
        assert_eq!(cli.threads, Some(4));
        assert_eq!(cli.nice, Some(10));
        assert_eq!(cli.io_priority, Some(IoPriority::Normal));
        assert_eq!(cli.max_entries_per_sec, Some(200));
        assert!(!cli.pause_on_start);

        let (mut cli, matches) = cli_for(&other, &[]);
        apply_to_cli(&mut cli, &matches, &config);
        assert_eq!(cli.depth, Some(2));
        assert!(cli.ascii);
        assert!(cli.skip_cloud_placeholders);
        assert_eq!(cli.threads, Some(3));
        assert_eq!(cli.nice, Some(5));
        assert_eq!(cli.io_priority, Some(IoPriority::Low));
        assert_eq!(cli.max_entries_per_sec, Some(100));
        assert!(cli.pause_on_start);

        let (mut cli, matches) = cli_for(&elsewhere, &[]);
        apply_to_cli(&mut cli, &matches, &config);
        assert_eq!(cli.depth, Some(1));
        assert!(!cli.ascii);
        assert!(!cli.skip_cloud_placeholders);
        assert_eq!(cli.threads, Some(2));
        assert_eq!(cli.nice, Some(1));
        assert_eq!(cli.io_priority, Some(IoPriority::Idle));
        assert_eq!(cli.max_entries_per_sec, Some(50));
        assert!(!cli.pause_on_start);

        let (mut cli, matches) = cli_for(
            &sub,
            &[
                "--depth",
                "5",
                "--ascii",
                "--skip-cloud-placeholders",
                "--threads",
                "7",
                "--nice",
                "15",
                "--io-priority",
                "idle",
                "--max-entries-per-sec",
                "300",
                "--pause-on-start",
            ],
        );
        apply_to_cli(&mut cli, &matches, &config);
        assert_eq!(cli.depth, Some(5));
        assert!(cli.ascii);
        assert!(cli.skip_cloud_placeholders);
        assert_eq!(cli.threads, Some(7));
        assert_eq!(cli.nice, Some(15));
        assert_eq!(cli.io_priority, Some(IoPriority::Idle));
        assert_eq!(cli.max_entries_per_sec, Some(300));
        assert!(cli.pause_on_start);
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
