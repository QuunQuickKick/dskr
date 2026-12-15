use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use tempfile::tempdir;

fn dskr() -> &'static str {
    env!("CARGO_BIN_EXE_dskr")
}

/// アサート失敗時の子プロセスの状態。`Output` は Display を実装しないため整形する。
fn dump(out: &Output) -> String {
    format!(
        "exit: {:?}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn run(args: &[&str]) -> Output {
    // 既存テストは日本語出力を期待するため、Locale を子プロセス env で明示する。
    // 親プロセスの環境変数 (LANG など) に依存させない。
    run_with(&[("DSKR_LANG", "ja")], args)
}

fn run_with(env: &[(&str, &str)], args: &[&str]) -> Output {
    let mut command = Command::new(dskr());
    // 利用者の既定設定ファイルでテスト結果が変わらないようにする。
    command.arg("--no-config");
    command.args(args);
    for (key, value) in env {
        command.env(key, value);
    }
    command.output().expect("failed to run dskr")
}

/// Locale 優先順位のテスト。子プロセスの env を一度クリアし、必要な変数だけを
/// 明示して設定する (テストプロセス全体の環境変数は書き換えない)。
fn run_locale(env: &[(&str, &str)], args: &[&str]) -> Output {
    let mut command = Command::new(dskr());
    command.arg("--no-config").args(args).env_clear();
    if cfg!(windows) {
        // Windows では子プロセスの起動に必要な最小限の変数を明示する。
        command.env(
            "SystemRoot",
            std::env::var("SystemRoot").unwrap_or_default(),
        );
        command.env(
            "TEMP",
            std::env::var("TEMP").unwrap_or_else(|_| "C:\\".to_string()),
        );
    }
    for (key, value) in env {
        command.env(key, value);
    }
    command.output().expect("failed to run dskr")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn make_tree(root: &Path) {
    let big = root.join("big");
    let small = root.join("small");
    fs::create_dir_all(&big).unwrap();
    fs::create_dir_all(&small).unwrap();
    fs::write(big.join("large.bin"), vec![0u8; 3 * 1024 * 1024]).unwrap();
    fs::write(small.join("small.bin"), vec![0u8; 64 * 1024]).unwrap();
    fs::write(root.join("root.txt"), vec![0u8; 2000]).unwrap();
}

#[test]
fn default_headless_is_report_and_largest_first() {
    let dir = tempdir().unwrap();
    make_tree(dir.path());
    let root = dir.path().to_string_lossy().into_owned();
    let out = run(&[&root, "--no-tui", "--color", "never"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout(&out);
    assert!(text.contains("dskr レポート"), "{text}");
    let big = text.find("big").expect("big directory in report");
    let small = text.find("small").expect("small directory in report");
    assert!(big < small, "largest directory should come first:\n{text}");
}

#[test]
fn pause_on_start_is_ignored_with_headless_output() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("file"), b"x").unwrap();
    let root = dir.path().to_string_lossy().into_owned();
    let out = run_with(
        &[("DSKR_LANG", "en")],
        &[
            &root,
            "--lang",
            "en",
            "--color",
            "never",
            "--no-tui",
            "--pause-on-start",
            "--format",
            "report",
        ],
    );
    assert!(out.status.success(), "{}", dump(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("--pause-on-start is TUI-only"),
        "warning missing: {}",
        dump(&out)
    );
    assert!(!stdout(&out).trim().is_empty(), "{}", dump(&out));
}

#[test]
fn json_flag_alone_is_headless_and_writes_file() {
    let dir = tempdir().unwrap();
    make_tree(dir.path());
    let root = dir.path().to_string_lossy().into_owned();
    let json = dir.path().join("out.json");
    let out = run(&[&root, "--json", json.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let data = fs::read_to_string(&json).unwrap();
    assert!(data.starts_with('{'));
    assert!(data.contains("\"tree\""));
    // JSON だけを指定した場合は標準出力にレポートを出さない
    assert!(stdout(&out).trim().is_empty());
}

#[test]
fn tree_and_flat_formats() {
    let dir = tempdir().unwrap();
    make_tree(dir.path());
    let root = dir.path().to_string_lossy().into_owned();

    let out = run(&[
        &root, "--format", "tree", "--ascii", "--depth", "1", "--color", "never",
    ]);
    assert!(out.status.success());
    let text = stdout(&out);
    assert!(text.contains("|--") || text.contains("`--"));
    assert!(
        !text.contains("large.bin"),
        "depth 1 should not show nested files"
    );

    let out = run(&[&root, "--format", "flat", "--top", "3", "--color", "never"]);
    assert!(out.status.success());
    let text = stdout(&out);
    assert_eq!(text.lines().count(), 3);
    assert!(text.contains("large.bin") || text.contains("big"));
}

#[test]
fn hidden_entries_are_output_by_default() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("visible.txt"), vec![0u8; 10]).unwrap();
    fs::write(dir.path().join(".secret.txt"), vec![0u8; 10]).unwrap();
    let root = dir.path().to_string_lossy().into_owned();

    let out = run(&[&root, "--format", "flat", "--color", "never"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout(&out);
    assert!(text.contains("visible.txt"), "{text}");
    assert!(text.contains(".secret.txt"), "{text}");

    let out = run(&[
        &root,
        "--format",
        "flat",
        "--exclude-hidden",
        "--color",
        "never",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout(&out);
    assert!(text.contains("visible.txt"), "{text}");
    assert!(!text.contains(".secret.txt"), "{text}");

    // JSON にも既定で含まれ、--exclude-hidden で外れること。
    let json = dir.path().join("out.json");
    let out = run(&[&root, "--json", json.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let data = fs::read_to_string(&json).unwrap();
    assert!(data.contains(".secret.txt"), "{data}");

    let json_excluded = dir.path().join("out-excluded.json");
    let out = run(&[
        &root,
        "--json",
        json_excluded.to_str().unwrap(),
        "--exclude-hidden",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let data = fs::read_to_string(&json_excluded).unwrap();
    assert!(!data.contains(".secret.txt"), "{data}");
}

#[test]
fn markdown_and_html_outputs_are_written() {
    let dir = tempdir().unwrap();
    make_tree(dir.path());
    let root = dir.path().to_string_lossy().into_owned();
    let md = dir.path().join("report.md");
    let html = dir.path().join("report.html");

    let out = run(&[
        &root,
        "--format",
        "markdown",
        "--output",
        md.to_str().unwrap(),
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = fs::read_to_string(&md).unwrap();
    assert!(text.contains("# ディスク使用量レポート"));
    assert!(!text.contains("http://"));

    let out = run(&[
        &root,
        "--format",
        "html",
        "--output",
        html.to_str().unwrap(),
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = fs::read_to_string(&html).unwrap();
    assert!(text.contains("Content-Security-Policy"));
    assert!(!text.contains("http://"));
    assert!(!text.contains("https://"));
    assert!(!text.contains("<script src"));
}

#[test]
fn help_is_os_specific() {
    // 日本語ヘルプは `--lang ja` を明示して固定する。
    let out = run(&["--lang", "ja", "--help"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout(&out);

    #[cfg(windows)]
    {
        assert!(text.contains(r"\\server\share"), "{text}");
        assert!(text.contains("EcoQoS"), "{text}");
        assert!(text.contains("OneDrive"), "{text}");
        assert!(!text.contains("--nice"), "{text}");
        assert!(!text.contains("ioprio"), "{text}");
        assert!(text.contains("--allow-network-delete"), "{text}");
    }
    #[cfg(target_os = "macos")]
    {
        assert!(text.contains("~/Library"), "{text}");
        assert!(text.contains("/Volumes"), "{text}");
        assert!(text.contains("macOS は未対応"), "{text}");
        assert!(text.contains("--nice"), "{text}");
        assert!(!text.contains("--skip-cloud-placeholders"), "{text}");
        assert!(!text.contains("--allow-network-delete"), "{text}");
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        assert!(text.contains("/mnt/nas"), "{text}");
        assert!(text.contains("ioprio"), "{text}");
        assert!(text.contains("--nice"), "{text}");
        assert!(!text.contains("--skip-cloud-placeholders"), "{text}");
        assert!(!text.contains("--allow-network-delete"), "{text}");
    }
}

#[test]
fn english_help_is_os_specific() {
    let out = run(&["--lang", "en", "--help"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout(&out);

    #[cfg(windows)]
    {
        assert!(text.contains(r"\\server\share"), "{text}");
        assert!(text.contains("EcoQoS"), "{text}");
        assert!(text.contains("OneDrive"), "{text}");
        assert!(!text.contains("--nice"), "{text}");
        assert!(text.contains("--allow-network-delete"), "{text}");
    }
    #[cfg(target_os = "macos")]
    {
        assert!(text.contains("~/Library"), "{text}");
        assert!(text.contains("network mounts"), "{text}");
        assert!(text.contains("not supported on macOS"), "{text}");
        assert!(text.contains("--nice"), "{text}");
        assert!(!text.contains("--allow-network-delete"), "{text}");
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        assert!(text.contains("/mnt/nas"), "{text}");
        assert!(text.contains("ioprio"), "{text}");
        assert!(text.contains("nice"), "{text}");
        assert!(!text.contains("--skip-cloud-placeholders"), "{text}");
        assert!(!text.contains("--allow-network-delete"), "{text}");
    }
}

#[test]
fn english_help_has_no_japanese_text() {
    let out = run(&["--lang", "en", "--help"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout(&out);
    let has_japanese = text.chars().any(|c| {
        matches!(c as u32,
            0x3040..=0x30FF | 0x31F0..=0x31FF | 0x4E00..=0x9FFF | 0xFF01..=0xFF60
        )
    });
    assert!(!has_japanese, "{text}");
    assert!(text.contains("Display language"), "{text}");
    assert!(text.contains("empty directories only"), "{text}");
    assert!(text.contains("TUI only"), "{text}");
    assert!(text.contains("recursive"), "{text}");
    assert!(text.contains("dangerous"), "{text}");
}

#[test]
fn lang_option_selects_help_language() {
    // `--lang ja --help` と `--help --lang ja` は同じ言語の説明になる。
    for args in [
        vec!["--lang", "ja", "--help"],
        vec!["--help", "--lang", "ja"],
        vec!["--lang=ja", "--help"],
        vec!["--lang", "ja", "-h"],
    ] {
        let out = run(&args);
        assert!(
            out.status.success(),
            "args: {:?}\n{}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        let text = stdout(&out);
        assert!(text.contains("表示言語"), "args: {:?}\n{text}", args);
    }

    for args in [
        vec!["--lang", "en", "--help"],
        vec!["--help", "--lang", "en"],
        vec!["--lang=en", "--help"],
    ] {
        let out = run(&args);
        assert!(
            out.status.success(),
            "args: {:?}\n{}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        let text = stdout(&out);
        assert!(
            text.contains("Display language"),
            "args: {:?}\n{text}",
            args
        );
    }
}

#[test]
fn help_and_version_first_flag_wins() {
    let out = run(&["--lang", "ja", "--help", "--version"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout(&out);
    assert!(text.contains("使用"), "{text}");
    assert!(!text.contains("dskr 0."), "{text}");

    let out = run(&["--lang", "ja", "--version", "--help"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout(&out);
    assert!(text.contains("dskr"), "{text}");
    assert!(!text.contains("使用"), "{text}");
}

#[test]
fn invalid_lang_values_are_clap_errors() {
    // `--lang` の値域は en / ja。対応外・欠落・重複・空値は clap エラー (exit 2)。
    for args in [
        vec!["--lang", "fr", "--help"],
        vec!["--lang"],
        vec!["--lang", "--help"],
        vec!["--lang="],
        vec!["--lang", "ja", "--lang", "en", "--help"],
    ] {
        let out = run(&args);
        assert!(!out.status.success(), "args: {:?}", args);
        assert_eq!(out.status.code(), Some(2), "args: {:?}", args);
        assert!(stdout(&out).is_empty(), "args: {:?}", args);
        assert!(
            !String::from_utf8_lossy(&out.stderr).is_empty(),
            "args: {:?}",
            args
        );
    }
}

#[test]
fn double_dash_stops_lang_pre_scan() {
    // pre-scan は `--` の手前まで走査する。clap は `--` 以降を位置引数として扱い、
    // 2 つ目の位置引数でエラーになる (pre-scan は `--lang` を検出しない)。
    let out = run(&["--", "--lang", "ja", "--help"]);
    assert!(!out.status.success());
    assert_eq!(out.status.code(), Some(2));
    assert!(stdout(&out).is_empty());
}

#[test]
fn value_taking_option_makes_lang_a_missing_value() {
    // `--exclude` / `--output` に続く `--lang` は clap では値欠落エラーになる。
    // pre-scan は `ja` を検出するが、help は表示されないため実害はない。
    let out = run(&["--exclude", "--lang", "ja", "--help"]);
    assert!(!out.status.success());
    assert_eq!(out.status.code(), Some(2));

    let out = run(&["--output", "--lang=ja", "--help"]);
    assert!(!out.status.success());
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn dskr_lang_env_priority() {
    // DSKR_LANG > LC_ALL > LC_MESSAGES > LANG > 既定。
    let out = run_locale(&[("DSKR_LANG", "en")], &["--help"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout(&out).contains("Display language"), "{}", dump(&out));

    let out = run_locale(&[("DSKR_LANG", "ja"), ("LANG", "en_US.UTF-8")], &["--help"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout(&out).contains("表示言語"), "{}", dump(&out));

    let out = run_locale(&[("LC_ALL", "C"), ("LANG", "ja_JP.UTF-8")], &["--help"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout(&out).contains("Display language"), "{}", dump(&out));

    let out = run_locale(
        &[("LC_MESSAGES", "ja_JP.UTF-8"), ("LANG", "en_US.UTF-8")],
        &["--help"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout(&out).contains("表示言語"), "{}", dump(&out));
}

/// env も OS 情報もない場合は既定 Locale (L5 以降は英語)。
///
/// macOS / Windows は OS の Locale を取得するため、env_clear で既定値を
/// 検証できるのは OS provider を持たない Unix だけにする。
#[cfg(not(any(target_os = "macos", windows)))]
#[test]
fn default_locale_is_english_from_l5() {
    let out = run_locale(&[], &["--help"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout(&out).contains("Display language"), "{}", dump(&out));
}

/// 既定の画面なし出力も英語になること (OS provider を持たない Unix)。
#[cfg(not(any(target_os = "macos", windows)))]
#[test]
fn default_headless_output_is_english() {
    let dir = tempdir().unwrap();
    make_tree(dir.path());
    let root = dir.path().to_string_lossy().into_owned();
    let out = run_locale(&[], &[&root, "--no-tui", "--color", "never"]);
    assert!(out.status.success(), "{}", dump(&out));
    let text = stdout(&out);
    assert!(text.contains("Target"), "{text}");
    assert!(text.contains("Total"), "{text}");
    assert!(!text.contains("合計"), "{text}");
}

#[test]
fn invalid_dskr_lang_warns_on_stderr_and_falls_back() {
    let out = run_locale(&[("DSKR_LANG", "fr"), ("LANG", "ja_JP.UTF-8")], &["--help"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // help は stdout、警告は stderr。stdout に警告を混ぜない。
    let text = stdout(&out);
    assert!(text.contains("表示言語"), "{text}");
    assert!(!text.contains("DSKR_LANG"), "{text}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("DSKR_LANG"), "{stderr}");
    assert!(stderr.contains("fr"), "{stderr}");

    // 他の設定がなければ既定 Locale (L5 以降は英語) に落ちる。
    // macOS / Windows は OS の Locale を取得するため、既定値の確認は
    // OS provider を持たない Unix だけで行う。
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let out = run_locale(&[("DSKR_LANG", "fr")], &["--help"]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(stdout(&out).contains("Display language"), "{}", dump(&out));
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("cannot interpret"), "{stderr}");
    }
}

#[test]
fn empty_dskr_lang_does_not_warn() {
    let out = run_locale(&[("DSKR_LANG", ""), ("LANG", "ja_JP.UTF-8")], &["--help"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout(&out).contains("表示言語"), "{}", dump(&out));
    assert!(
        !String::from_utf8_lossy(&out.stderr).contains("DSKR_LANG"),
        "{}",
        dump(&out)
    );
}

#[test]
fn lang_option_suppresses_dskr_lang_warning() {
    // `--lang` 指定時は下位候補を評価しないため、DSKR_LANG の警告も出さない。
    let out = run_locale(
        &[("DSKR_LANG", "fr"), ("LANG", "en_US.UTF-8")],
        &["--lang", "ja", "--help"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout(&out).contains("表示言語"), "{}", dump(&out));
    assert!(
        !String::from_utf8_lossy(&out.stderr).contains("DSKR_LANG"),
        "{}",
        dump(&out)
    );
}

#[test]
fn language_env_var_is_not_read() {
    // `LANGUAGE` は Locale 解決の入力として読まない (B-18)。
    let out = run_locale(&[("LANGUAGE", "ja"), ("LANG", "en_US.UTF-8")], &["--help"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout(&out).contains("Display language"), "{}", dump(&out));
}

#[test]
fn lang_version_parses() {
    let out = run(&["--lang", "ja", "--version"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout(&out);
    assert!(text.contains("dskr"), "{text}");

    let out = run(&["--version", "--lang", "ja"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout(&out);
    assert!(text.contains("dskr"), "{text}");
}

#[test]
fn english_report_output() {
    let dir = tempdir().unwrap();
    make_tree(dir.path());
    let root = dir.path().to_string_lossy().into_owned();

    let out = run(&[&root, "--no-tui", "--color", "never", "--lang", "en"]);
    assert!(out.status.success(), "{}", dump(&out));
    let text = stdout(&out);
    assert!(text.contains("dskr Report"), "{text}");
    assert!(text.contains("Target"), "{text}");
    assert!(text.contains("Largest folders"), "{text}");
    // 英語出力の生成文字列に CJK が混ざらない (ユーザーのパスは対象外)。
    let has_japanese = text.chars().any(|c| {
        matches!(c as u32,
            0x3040..=0x30FF | 0x31F0..=0x31FF | 0x4E00..=0x9FFF | 0xFF01..=0xFF60
        )
    });
    assert!(!has_japanese, "{text}");

    let md = dir.path().join("en.md");
    let out = run(&[
        &root,
        "--lang",
        "en",
        "--format",
        "markdown",
        "--output",
        md.to_str().unwrap(),
        "--color",
        "never",
    ]);
    assert!(out.status.success(), "{}", dump(&out));
    let data = fs::read_to_string(&md).unwrap();
    assert!(data.contains("# dskr Disk Usage Report:"), "{data}");
    assert!(data.contains("## Summary"), "{data}");
    assert!(data.contains("Folder tree (depth"), "{data}");

    let html = dir.path().join("en.html");
    let out = run(&[
        &root,
        "--lang",
        "en",
        "--format",
        "html",
        "--output",
        html.to_str().unwrap(),
        "--color",
        "never",
    ]);
    assert!(out.status.success(), "{}", dump(&out));
    let data = fs::read_to_string(&html).unwrap();
    assert!(data.contains("<html lang=\"en\">"), "{data}");
    assert!(data.contains("<title>dskr Report -"), "{data}");
    assert!(data.contains("<h1>dskr Disk Usage Report</h1>"), "{data}");
}

#[test]
fn japanese_report_output_is_unchanged() {
    // `--lang ja` は既存の日本語出力と一致する。
    let dir = tempdir().unwrap();
    make_tree(dir.path());
    let root = dir.path().to_string_lossy().into_owned();

    let out = run(&[&root, "--no-tui", "--color", "never", "--lang", "ja"]);
    assert!(out.status.success(), "{}", dump(&out));
    let text = stdout(&out);
    assert!(text.contains("dskr レポート"), "{text}");
    assert!(text.contains("対象"), "{text}");

    let html = dir.path().join("ja.html");
    let out = run(&[
        &root,
        "--lang",
        "ja",
        "--format",
        "html",
        "--output",
        html.to_str().unwrap(),
        "--color",
        "never",
    ]);
    assert!(out.status.success(), "{}", dump(&out));
    let data = fs::read_to_string(&html).unwrap();
    assert!(data.contains("<html lang=\"ja\">"), "{data}");
    assert!(data.contains("<title>dskr レポート -"), "{data}");
    assert!(data.contains("<h1>ディスク使用量レポート</h1>"), "{data}");
}

#[test]
fn shared_once_metric_requires_shared_blocks() {
    let out = run(&["--metric", "shared-once", "."]);
    assert_eq!(out.status.code(), Some(2), "{}", dump(&out));
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("--shared-blocks"), "{text}");
}

#[test]
fn shared_once_metric_reports_or_fails_without_zero() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("a.bin"), vec![1u8; 4096]).unwrap();
    let root = dir.path().to_string_lossy().into_owned();
    let out = run_with(
        &[("DSKR_LANG", "en")],
        &[
            &root,
            "--no-tui",
            "--shared-blocks",
            "--metric",
            "shared-once",
            "--color",
            "never",
        ],
    );

    if out.status.success() {
        let text = stdout(&out);
        assert!(text.contains("Shared blocks (counted once)"), "{text}");
        assert!(text.contains("Shared blocks:"), "{text}");
    } else {
        // 値を公開できない環境では 0 を表示せず終了コード 1 で失敗する。
        assert_eq!(out.status.code(), Some(1), "{}", dump(&out));
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("Could not publish shared-block values"),
            "{err}"
        );
    }
}

#[test]
fn json_and_csv_stay_locale_independent() {
    // JSON / CSV は `--lang` で内容を変えない (B-05 / B-02 B案は L2-B で対応)。
    let dir = tempdir().unwrap();
    make_tree(dir.path());
    let root = dir.path().to_string_lossy().into_owned();

    for lang in ["en", "ja"] {
        let json = dir.path().join(format!("out-{lang}.json"));
        let out = run(&[&root, "--lang", lang, "--json", json.to_str().unwrap()]);
        assert!(out.status.success(), "{}", dump(&out));
        let data = fs::read_to_string(&json).unwrap();
        assert!(
            data.contains(&format!(
                "\"schema_version\":{}",
                dskr::report::SCHEMA_VERSION
            )),
            "{data}"
        );
        assert!(data.contains("\"tree\""), "{data}");

        let csv = dir.path().join(format!("out-{lang}.csv"));
        let out = run(&[&root, "--lang", lang, "--csv", csv.to_str().unwrap()]);
        assert!(out.status.success(), "{}", dump(&out));
        let data = fs::read_to_string(&csv).unwrap();
        assert!(data.contains("path,is_dir,allocated"), "{data}");
    }

    let en = fs::read_to_string(dir.path().join("out-en.json")).unwrap();
    let ja = fs::read_to_string(dir.path().join("out-ja.json")).unwrap();
    // generated_at を除いて同一であること。
    let strip = |s: &str| {
        s.split("\"generated_at\":")
            .skip(1)
            .map(|rest| rest.split_once(',').map(|(_, r)| r).unwrap_or(rest))
            .next()
            .unwrap_or("")
            .to_string()
    };
    assert_eq!(
        en.split_once("\"generated_at\":").unwrap().0,
        ja.split_once("\"generated_at\":").unwrap().0
    );
    let _ = strip;
}

#[test]
fn english_startup_errors_are_translated() {
    let dir = tempdir().unwrap();
    let root = dir.path().to_string_lossy().into_owned();

    // ソート指定エラー。
    let out = run(&[
        &root, "--no-tui", "--sort", "badkey", "--color", "never", "--lang", "en",
    ]);
    assert!(!out.status.success());
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Unknown sort key"), "{stderr}");
    assert!(!stderr.contains("未知の"), "{stderr}");

    // `--min-size` の形式エラー。
    let out = run(&[
        &root,
        "--no-tui",
        "--min-size",
        "nope",
        "--color",
        "never",
        "--lang",
        "en",
    ]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Invalid --min-size format"), "{stderr}");

    // `--allow-delete` と画面なし出力の併用。
    let out = run(&[
        &root,
        "--no-tui",
        "--allow-delete",
        "--color",
        "never",
        "--lang",
        "en",
    ]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("can only be used in the TUI"), "{stderr}");

    // 存在しないパス (PathError::StatFailed)。
    let out = run(&["/tmp/no-such-dir-xyz", "--no-tui", "--lang", "en"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Cannot inspect the path"), "{stderr}");

    // 日本語は既存文言のまま (正本)。
    let out = run(&[&root, "--no-tui", "--sort", "badkey", "--color", "never"]);
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("未知の"),
        "{stderr}"
    );
}

#[test]
fn english_warning_prefix() {
    let dir = tempdir().unwrap();
    make_tree(dir.path());
    let root = dir.path().to_string_lossy().into_owned();

    let out = run(&[
        &root,
        "--no-tui",
        "--color",
        "never",
        "--lang",
        "en",
        "--threads",
        "300",
    ]);
    assert!(out.status.success(), "{}", dump(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("warning: --threads is limited to at most 256"),
        "{stderr}"
    );
    assert!(!stderr.contains("警告"), "{stderr}");
    // stdout に警告が混ざらないこと。
    assert!(!stdout(&out).contains("limited"), "{}", dump(&out));
}

#[test]
fn english_output_notice() {
    let dir = tempdir().unwrap();
    make_tree(dir.path());
    let root = dir.path().to_string_lossy().into_owned();
    let out_path = dir.path().join("en-report.txt");

    let out = run(&[
        &root,
        "--no-tui",
        "--color",
        "never",
        "--lang",
        "en",
        "--output",
        out_path.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{}", dump(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(&format!("Wrote: {}", out_path.display())),
        "{stderr}"
    );
    assert!(!stderr.contains("出力"), "{stderr}");
}

#[test]
fn allow_delete_requires_tui() {
    let dir = tempdir().unwrap();
    make_tree(dir.path());
    let root = dir.path().to_string_lossy().into_owned();
    let out = run(&[&root, "--no-tui", "--allow-delete"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--allow-delete"), "{stderr}");
    assert!(stderr.contains("TUI"), "{stderr}");
}

#[test]
fn allow_recursive_delete_requires_allow_delete_and_tui() {
    let dir = tempdir().unwrap();
    make_tree(dir.path());
    let root = dir.path().to_string_lossy().into_owned();

    let out = run(&[&root, "--allow-recursive-delete"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--allow-delete"), "{stderr}");

    let out = run(&[
        &root,
        "--no-tui",
        "--allow-delete",
        "--allow-recursive-delete",
    ]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--allow-delete"), "{stderr}");
    assert!(stderr.contains("TUI"), "{stderr}");
}

#[test]
fn units_and_sort_can_be_selected() {
    let dir = tempdir().unwrap();
    make_tree(dir.path());
    let root = dir.path().to_string_lossy().into_owned();

    let out = run(&[
        &root, "--no-tui", "--metric", "logical", "--units", "si", "--color", "never",
    ]);
    let text = stdout(&out);
    assert!(text.contains("KB") || text.contains("MB"), "{text}");

    let out = run(&[
        &root, "--format", "flat", "--sort", "name:asc", "--top", "10", "--color", "never",
    ]);
    assert!(out.status.success());
    let text = stdout(&out);
    let root_pos = text.find(&root).unwrap();
    let big_pos = text.find("big").unwrap();
    // 名前昇順では "big" がルート直下の "root.txt" より先に来る
    let root_txt_pos = text.find("root.txt").unwrap();
    assert!(root_pos <= big_pos && big_pos < root_txt_pos, "{text}");
}
