//! Locale (表示言語) の解決。
//!
//! - Locale は起動時に一度だけ決め、判定ロジック (走査・削除) には渡さない。
//! - 引数解釈の唯一の正は clap であり、pre-scan は help / version の表示言語を
//!   決める補助に限る。
//! - CLI / 環境変数 / OS 情報のいずれでも決まらない場合は、既定 Locale に
//!   フォールバックする。
//! - 機械処理用出力 (JSON / CSV) は Locale に依存しない。

use std::ffi::OsString;

/// dskr が対応する表示言語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locale {
    /// 日本語 (開発・仕様・文言の基準言語)。
    Ja,
    /// 英語。
    En,
}

/// Locale が決められない場合の既定値。
///
/// L5 の既定英語化で `En`。複数箇所に `Locale::Ja` / `Locale::En` を直書きせず、
/// この定数を使うこと。
pub const DEFAULT_LOCALE: Locale = Locale::En;

impl Locale {
    /// 言語コード (`en` / `ja`)。
    pub fn code(self) -> &'static str {
        match self {
            Locale::Ja => "ja",
            Locale::En => "en",
        }
    }

    /// `DSKR_LANG` の対応外・不正な値に対する警告文。
    ///
    /// 警告は解決後の Locale で表示し、stderr にのみ出す。stdout はレポート /
    /// JSON / CSV の出力専用であり、警告を混ぜない。
    pub fn invalid_dskr_lang_warning(self, value: &str) -> String {
        match self {
            Locale::Ja => format!(
                "dskr: 警告: DSKR_LANG の値を解釈できません ({value})。他の設定から表示言語を決めます"
            ),
            Locale::En => format!(
                "dskr: warning: cannot interpret DSKR_LANG value ({value}); the display language is resolved from other settings"
            ),
        }
    }
}

/// 言語タグを対応する Locale に正規化する。
///
/// - 前後の空白を除去する。
/// - `.` 以降 (エンコーディング) と `@` 以降 (修飾子) は比較に使わない。
/// - `_` を `-` に置換し、主言語サブタグを小文字化して比較する。
/// - `C` / `POSIX` / `C.UTF-8` は英語として扱う。
/// - 空文字、対応外の言語 (`fr` など)、言語タグとして解釈できない形式
///   (`ja JP`, `-`, `@` など) は `None` を返す。
/// - BCP 47 の完全な実装は行わない。
pub fn normalize_lang_tag(raw: &str) -> Option<Locale> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let base = trimmed.split(['.', '@']).next().unwrap_or(trimmed);
    let lowered = base.replace('_', "-").to_lowercase();
    let primary = lowered.split('-').next().unwrap_or("");
    match primary {
        "c" | "posix" => Some(Locale::En),
        "ja" => Some(Locale::Ja),
        "en" => Some(Locale::En),
        _ => None,
    }
}

/// Locale 解決の入力。
///
/// テストで親プロセスの環境変数に依存しないよう、環境変数は直接読まず
/// `&str` として渡す。
#[derive(Debug, Clone, Copy, Default)]
pub struct LocaleInputs<'a> {
    /// CLI `--lang`。指定時は下位候補 (環境変数 / OS 情報) を評価しない。
    pub cli: Option<Locale>,
    /// `DSKR_LANG`。
    pub dskr_lang: Option<&'a str>,
    /// `LC_ALL`。
    pub lc_all: Option<&'a str>,
    /// `LC_MESSAGES`。
    pub lc_messages: Option<&'a str>,
    /// `LANG`。
    pub lang: Option<&'a str>,
    /// OS 固有の Locale 取得結果。
    pub os: Option<Locale>,
}

/// Locale 解決の結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// 解決した Locale。
    pub locale: Locale,
    /// `DSKR_LANG` に対応外・不正な値が入っていた場合、その値。
    ///
    /// 空文字は未設定と同じ扱いのため記録しない。警告は解決後に 1 回だけ
    /// stderr へ出す。`LC_ALL` / `LC_MESSAGES` / `LANG` はシステム設定なので
    /// 警告しない。
    pub invalid_dskr_lang: Option<String>,
}

/// Locale を解決する。
///
/// - `cli` が指定されている場合は、下位候補を評価せずに採用する。下位候補の
///   対応外値に対する警告も出さない。
/// - `DSKR_LANG` は、対応外・不正な値のとき次の候補へ進み、解決後に 1 回警告する。
/// - `LC_ALL` / `LC_MESSAGES` / `LANG` は、対応外・不正な値のとき警告せず次へ進む。
/// - いずれの候補でも決まらない場合は、既定 Locale にフォールバックする。
pub fn resolve(inputs: LocaleInputs<'_>) -> Resolved {
    if let Some(locale) = inputs.cli {
        return Resolved {
            locale,
            invalid_dskr_lang: None,
        };
    }

    let mut invalid_dskr_lang = None;
    if let Some(value) = inputs.dskr_lang {
        match normalize_lang_tag(value) {
            Some(locale) => {
                return Resolved {
                    locale,
                    invalid_dskr_lang: None,
                };
            }
            None => {
                if !value.trim().is_empty() {
                    invalid_dskr_lang = Some(value.to_string());
                }
            }
        }
    }

    for value in [inputs.lc_all, inputs.lc_messages, inputs.lang] {
        if let Some(locale) = value.and_then(normalize_lang_tag) {
            return Resolved {
                locale,
                invalid_dskr_lang,
            };
        }
    }

    if let Some(locale) = inputs.os {
        return Resolved {
            locale,
            invalid_dskr_lang,
        };
    }

    Resolved {
        locale: DEFAULT_LOCALE,
        invalid_dskr_lang,
    }
}

fn env_var(key: &str) -> Option<String> {
    // 非 UTF-8 の値は未設定として扱う (解決や pre-scan で panic しないため)。
    std::env::var(key).ok()
}

/// 環境変数と OS 情報から Locale を解決する。
///
/// CLI `--lang` が指定されている場合は呼ばない (下位候補を評価しないため)。
pub fn resolve_from_env(os: Option<Locale>) -> Resolved {
    let dskr_lang = env_var("DSKR_LANG");
    let lc_all = env_var("LC_ALL");
    let lc_messages = env_var("LC_MESSAGES");
    let lang = env_var("LANG");
    resolve(LocaleInputs {
        cli: None,
        dskr_lang: dskr_lang.as_deref(),
        lc_all: lc_all.as_deref(),
        lc_messages: lc_messages.as_deref(),
        lang: lang.as_deref(),
        os,
    })
}

/// OS 固有の Locale 情報を取得する。
///
/// - macOS: `defaults read -g AppleLocale`（例: `ja_JP`）の主言語を使う。
/// - Windows: `GetUserDefaultLocaleName`（例: `ja-JP`）の主言語を使う。
/// - それ以外の OS: 取得しない。
///
/// env で決まらない場合だけ呼ぶ。取得に失敗しても panic せず `None` を返す。
pub fn os_locale() -> Option<Locale> {
    os_locale_name().as_deref().and_then(normalize_lang_tag)
}

/// OS が返す Locale 名 (正規化前) を取得する。
fn os_locale_name() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        // GUI 起動では LANG が設定されないことがあるため、AppleLocale を使う。
        let output = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleLocale"])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        String::from_utf8(output.stdout).ok()
    }
    #[cfg(windows)]
    {
        windows_locale_name()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        None
    }
}

/// Windows のユーザー既定ロケール名を取得する。
#[cfg(windows)]
fn windows_locale_name() -> Option<String> {
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;

    // LOCALE_NAME_MAX_LENGTH は 85 (84 文字 + 終端 NUL)。
    let mut buf = [0u16; 85];
    // SAFETY: `buf` is valid for `buf.len()` UTF-16 code units, and the API
    // writes at most `cchLocaleName` units including the terminating NUL.
    let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return None;
    }
    let end = (len as usize).saturating_sub(1).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}

/// `--lang` だけを走査し、Locale として利用できる検出値を返す。
///
/// - `--` の手前まで走査する。
/// - 最初の `--lang` / `--lang=...` だけを見る。重複の扱いは clap に任せる。
/// - 他のオプションの値境界は解析しない (best-effort)。`--exclude --lang ja`
///   のように clap が値欠落エラーにする入力でも `ja` を返し得るが、その場合は
///   help が表示されないため実害はない。
/// - 非 UTF-8 の値は解析せずスキップする (最終的な扱いは clap に任せる)。
/// - 検出値が対応外・不正・値欠落の場合は `None` を返し、呼び出し側が
///   env / OS / 既定 Locale を評価する。
pub fn pre_scan_cli_lang(args: &[OsString]) -> Option<Locale> {
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--" {
            break;
        }
        if let Some(text) = arg.to_str() {
            if text == "--lang" {
                match args.get(i + 1).and_then(|value| value.to_str()) {
                    // 次トークンが `-` で始まる場合は値欠落として扱う。
                    Some(next) if !next.starts_with('-') => return normalize_lang_tag(next),
                    _ => return None,
                }
            } else if let Some(value) = text.strip_prefix("--lang=") {
                return normalize_lang_tag(value);
            }
        }
        i += 1;
    }
    None
}

/// help / version の表示言語を決める (pre-scan)。
///
/// `--lang` の検出値が対応言語ならそれを採用し、下位候補を評価しない。
/// それ以外は env / OS / 既定 Locale にフォールバックする。
/// 戻り値の第 2 要素は、評価した `DSKR_LANG` に対応外・不正な値があった場合の
/// 警告対象の値。警告は stderr に出し、help / version は stdout に出る
/// (順序は保証しない)。
pub fn locale_for_help(args: &[OsString]) -> (Locale, Option<String>) {
    if let Some(locale) = pre_scan_cli_lang(args) {
        return (locale, None);
    }
    let resolved = resolve_from_env(os_locale());
    (resolved.locale, resolved.invalid_dskr_lang)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    fn os(s: &str) -> OsString {
        OsString::from(s)
    }

    #[test]
    fn normalize_accepts_supported_languages() {
        assert_eq!(normalize_lang_tag("ja"), Some(Locale::Ja));
        assert_eq!(normalize_lang_tag("ja-JP"), Some(Locale::Ja));
        assert_eq!(normalize_lang_tag("ja_JP.UTF-8"), Some(Locale::Ja));
        assert_eq!(normalize_lang_tag("JA"), Some(Locale::Ja));
        assert_eq!(normalize_lang_tag(" en_US.UTF-8 "), Some(Locale::En));
        assert_eq!(normalize_lang_tag("C"), Some(Locale::En));
        assert_eq!(normalize_lang_tag("POSIX"), Some(Locale::En));
        assert_eq!(normalize_lang_tag("C.UTF-8"), Some(Locale::En));
    }

    #[test]
    fn normalize_rejects_unsupported_and_invalid_values() {
        // 空文字は未設定と同じ扱い (次の候補へ進む)。
        assert_eq!(normalize_lang_tag(""), None);
        assert_eq!(normalize_lang_tag("   "), None);
        // 対応外の言語。
        assert_eq!(normalize_lang_tag("fr"), None);
        assert_eq!(normalize_lang_tag("fr_FR.UTF-8"), None);
        // 不正な形式。
        assert_eq!(normalize_lang_tag("ja JP"), None);
        assert_eq!(normalize_lang_tag("-"), None);
        assert_eq!(normalize_lang_tag("@"), None);
    }

    #[test]
    fn cli_takes_priority_and_skips_lower_candidates() {
        let inputs = LocaleInputs {
            cli: Some(Locale::Ja),
            dskr_lang: Some("fr"),
            lc_all: Some("C"),
            lang: Some("ja_JP.UTF-8"),
            os: Some(Locale::En),
            ..Default::default()
        };
        let resolved = resolve(inputs);
        assert_eq!(resolved.locale, Locale::Ja);
        // `--lang` 指定時は下位候補を評価しないため、警告も出さない。
        assert_eq!(resolved.invalid_dskr_lang, None);
    }

    #[test]
    fn dskr_lang_is_next_after_cli() {
        let inputs = LocaleInputs {
            dskr_lang: Some("ja_JP.UTF-8"),
            lang: Some("en_US.UTF-8"),
            ..Default::default()
        };
        assert_eq!(resolve(inputs).locale, Locale::Ja);
    }

    #[test]
    fn invalid_dskr_lang_falls_back_and_warns() {
        let inputs = LocaleInputs {
            dskr_lang: Some("fr"),
            lang: Some("ja_JP.UTF-8"),
            ..Default::default()
        };
        let resolved = resolve(inputs);
        assert_eq!(resolved.locale, Locale::Ja);
        assert_eq!(resolved.invalid_dskr_lang.as_deref(), Some("fr"));
    }

    #[test]
    fn empty_dskr_lang_is_not_a_warning() {
        let inputs = LocaleInputs {
            dskr_lang: Some(""),
            lang: Some("ja_JP.UTF-8"),
            ..Default::default()
        };
        let resolved = resolve(inputs);
        assert_eq!(resolved.locale, Locale::Ja);
        assert_eq!(resolved.invalid_dskr_lang, None);
    }

    #[test]
    fn c_locale_beats_lang() {
        let inputs = LocaleInputs {
            lc_all: Some("C"),
            lang: Some("ja_JP.UTF-8"),
            ..Default::default()
        };
        assert_eq!(resolve(inputs).locale, Locale::En);
    }

    #[test]
    fn lc_priority_order() {
        let inputs = LocaleInputs {
            lc_all: Some("ja_JP.UTF-8"),
            lc_messages: Some("en_US.UTF-8"),
            ..Default::default()
        };
        assert_eq!(resolve(inputs).locale, Locale::Ja);

        let inputs = LocaleInputs {
            lc_messages: Some("ja_JP.UTF-8"),
            lang: Some("en_US.UTF-8"),
            ..Default::default()
        };
        assert_eq!(resolve(inputs).locale, Locale::Ja);
    }

    #[test]
    fn invalid_lc_values_are_skipped_without_warning() {
        let inputs = LocaleInputs {
            lc_all: Some("fr_FR.UTF-8"),
            lang: Some("ja_JP.UTF-8"),
            ..Default::default()
        };
        let resolved = resolve(inputs);
        assert_eq!(resolved.locale, Locale::Ja);
        assert_eq!(resolved.invalid_dskr_lang, None);
    }

    #[test]
    fn os_provider_and_default_fallback() {
        let inputs = LocaleInputs {
            os: Some(Locale::Ja),
            ..Default::default()
        };
        assert_eq!(resolve(inputs).locale, Locale::Ja);

        // OS provider もない場合は既定 Locale (L5 以降は En)。
        let inputs = LocaleInputs::default();
        assert_eq!(resolve(inputs).locale, DEFAULT_LOCALE);
    }

    /// L5 の既定英語化。env も OS 情報もない場合は英語。
    #[test]
    fn default_locale_is_english_from_l5() {
        assert_eq!(DEFAULT_LOCALE, Locale::En);
        let resolved = resolve(LocaleInputs::default());
        assert_eq!(resolved.locale, Locale::En);
        assert_eq!(resolved.invalid_dskr_lang, None);
    }

    /// macOS の AppleLocale / Windows のロケール名として現れる形式を、
    /// プラットフォームに依存せず正規化できること。
    #[test]
    fn os_locale_texts_are_parsed_without_platform_dependency() {
        assert_eq!(normalize_lang_tag("ja_JP\n"), Some(Locale::Ja));
        assert_eq!(normalize_lang_tag("en-US"), Some(Locale::En));
        assert_eq!(
            normalize_lang_tag("ja-JP@calendar=gregorian"),
            Some(Locale::Ja)
        );
        assert_eq!(normalize_lang_tag("fr-FR"), None);
        assert_eq!(normalize_lang_tag(""), None);
    }

    #[cfg(windows)]
    #[test]
    fn windows_os_locale_name_is_available() {
        // CI / 通常の Windows ではユーザー既定ロケール名が取得できる。
        let name = windows_locale_name().expect("GetUserDefaultLocaleName failed");
        assert!(!name.is_empty());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_os_locale_name_does_not_panic() {
        // CLI 環境では AppleLocale が未設定の場合もあるため、
        // 取得できた場合だけ内容を確認する。
        if let Some(name) = os_locale_name() {
            assert!(!name.trim().is_empty());
        }
    }

    #[test]
    fn pre_scan_finds_first_lang() {
        assert_eq!(
            pre_scan_cli_lang(&[os("--lang"), os("ja")]),
            Some(Locale::Ja)
        );
        assert_eq!(
            pre_scan_cli_lang(&[os("--help"), os("--lang"), os("ja")]),
            Some(Locale::Ja)
        );
        assert_eq!(
            pre_scan_cli_lang(&[os("--lang=ja"), os("--help")]),
            Some(Locale::Ja)
        );
        // 最初の `--lang` を採用する。重複の扱いは clap に任せる。
        assert_eq!(
            pre_scan_cli_lang(&[os("--lang"), os("ja"), os("--lang"), os("en")]),
            Some(Locale::Ja)
        );
    }

    #[test]
    fn pre_scan_ignores_values_after_double_dash() {
        assert_eq!(
            pre_scan_cli_lang(&[os("--"), os("--lang"), os("ja"), os("--help")]),
            None
        );
    }

    #[test]
    fn pre_scan_rejects_unsupported_missing_and_invalid() {
        // 対応外。
        assert_eq!(
            pre_scan_cli_lang(&[os("--lang"), os("fr"), os("--help")]),
            None
        );
        // 値欠落 (次トークンが `-` で始まる)。
        assert_eq!(pre_scan_cli_lang(&[os("--lang"), os("--help")]), None);
        assert_eq!(pre_scan_cli_lang(&[os("--lang")]), None);
        // 空値。
        assert_eq!(pre_scan_cli_lang(&[os("--lang=")]), None);
    }

    #[test]
    fn pre_scan_does_not_parse_other_options_boundaries() {
        // `--exclude` に続く `--lang` / `--lang=ja` は、clap では値欠落エラーに
        // なるが、pre-scan はトークン単位で検出する (help は表示されないため実害なし)。
        assert_eq!(
            pre_scan_cli_lang(&[os("--exclude"), os("--lang"), os("ja"), os("--help")]),
            Some(Locale::Ja)
        );
        assert_eq!(
            pre_scan_cli_lang(&[os("--exclude"), os("--lang=ja"), os("--help")]),
            Some(Locale::Ja)
        );
    }

    #[test]
    fn warning_is_written_in_the_resolved_locale() {
        let ja = Locale::Ja.invalid_dskr_lang_warning("fr");
        assert!(ja.contains("DSKR_LANG"), "{ja}");
        assert!(ja.contains("fr"), "{ja}");
        let en = Locale::En.invalid_dskr_lang_warning("fr");
        assert!(en.contains("DSKR_LANG"), "{en}");
        assert!(en.contains("fr"), "{en}");
    }

    #[cfg(unix)]
    #[test]
    fn pre_scan_skips_non_utf8_values_without_panicking() {
        use std::os::unix::ffi::OsStringExt;

        let args = vec![os("--lang"), OsString::from_vec(vec![0xff]), os("--help")];
        assert_eq!(pre_scan_cli_lang(&args), None);
    }

    #[test]
    fn locale_code_is_language_tag() {
        assert_eq!(Locale::Ja.code(), "ja");
        assert_eq!(Locale::En.code(), "en");
    }
}
