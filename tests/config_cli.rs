//! 設定ファイル (`--config` / 既定パス / `--no-config`) の CLI 統合テスト。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::tempdir;

fn dskr() -> &'static str {
    env!("CARGO_BIN_EXE_dskr")
}

fn dump(out: &Output) -> String {
    format!(
        "exit: {:?}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// 親プロセスの環境や既定設定ファイルに依存させずに実行する。
fn run_raw(env: &[(&str, &str)], args: &[&str]) -> Output {
    let mut command = Command::new(dskr());
    command.args(args).env_clear();
    if cfg!(windows) {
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

fn write_config(dir: &Path, text: &str) -> PathBuf {
    let path = dir.join("dskr-config");
    fs::write(&path, text).unwrap();
    path
}

#[test]
fn config_lang_overrides_env_and_cli_overrides_config() {
    let dir = tempdir().unwrap();
    let config = write_config(dir.path(), "lang = ja\n");
    let missing = dir.path().join("missing");
    let config_arg = config.to_string_lossy().into_owned();
    let missing_arg = missing.to_string_lossy().into_owned();

    // 設定ファイルの lang が DSKR_LANG より優先される。
    let out = run_raw(
        &[("DSKR_LANG", "en")],
        &["--config", &config_arg, "--no-tui", &missing_arg],
    );
    assert_eq!(out.status.code(), Some(1), "{}", dump(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("パスを参照できません"), "{stderr}");

    // CLI の --lang が設定ファイルより優先される。
    let out = run_raw(
        &[("DSKR_LANG", "ja")],
        &[
            "--config",
            &config_arg,
            "--lang",
            "en",
            "--no-tui",
            &missing_arg,
        ],
    );
    assert_eq!(out.status.code(), Some(1), "{}", dump(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Cannot inspect the path"), "{stderr}");
}

#[test]
fn invalid_config_is_a_startup_error_with_line_number() {
    let dir = tempdir().unwrap();
    let config = write_config(dir.path(), "load = turbo\n");
    let config_arg = config.to_string_lossy().into_owned();
    let root_arg = dir.path().to_string_lossy().into_owned();

    let out = run_raw(
        &[("DSKR_LANG", "en")],
        &["--config", &config_arg, "--no-tui", &root_arg],
    );
    assert_eq!(out.status.code(), Some(1), "{}", dump(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Invalid config value"), "{stderr}");
    assert!(stderr.contains(":1"), "{stderr}");
}

#[test]
fn safety_options_are_rejected_in_config() {
    let dir = tempdir().unwrap();
    let config = write_config(dir.path(), "allow-network-delete = true\n");
    let config_arg = config.to_string_lossy().into_owned();
    let root_arg = dir.path().to_string_lossy().into_owned();

    let out = run_raw(
        &[("DSKR_LANG", "ja")],
        &["--config", &config_arg, "--no-tui", &root_arg],
    );
    assert_eq!(out.status.code(), Some(1), "{}", dump(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("安全系オプションは設定ファイルで指定できません"),
        "{stderr}"
    );
}

#[test]
fn explicit_missing_config_file_is_an_error() {
    let dir = tempdir().unwrap();
    let missing = dir.path().join("no-such-config");
    let missing_arg = missing.to_string_lossy().into_owned();
    let root_arg = dir.path().to_string_lossy().into_owned();

    let out = run_raw(
        &[("DSKR_LANG", "en")],
        &["--config", &missing_arg, "--no-tui", &root_arg],
    );
    assert_eq!(out.status.code(), Some(1), "{}", dump(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Cannot read config file"), "{stderr}");
}

#[test]
fn path_section_applies_to_scan_root_and_cli_overrides() {
    let dir = tempdir().unwrap();
    let missing = dir.path().join("missing");
    let config = write_config(
        dir.path(),
        &format!("lang = en\n[path {}]\nlang = ja\n", dir.path().display()),
    );
    let config_arg = config.to_string_lossy().into_owned();
    let missing_arg = missing.to_string_lossy().into_owned();

    let out = run_raw(
        &[("DSKR_LANG", "en")],
        &["--config", &config_arg, "--no-tui", &missing_arg],
    );
    assert_eq!(out.status.code(), Some(1), "{}", dump(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("パスを参照できません"), "{stderr}");

    let out = run_raw(
        &[("DSKR_LANG", "ja")],
        &[
            "--config",
            &config_arg,
            "--lang",
            "en",
            "--no-tui",
            &missing_arg,
        ],
    );
    assert_eq!(out.status.code(), Some(1), "{}", dump(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Cannot inspect the path"), "{stderr}");
}

#[test]
fn config_and_no_config_conflict() {
    let dir = tempdir().unwrap();
    let root_arg = dir.path().to_string_lossy().into_owned();
    let out = run_raw(&[], &["--config", "x", "--no-config", &root_arg]);
    assert_eq!(out.status.code(), Some(2), "{}", dump(&out));
}

#[test]
fn default_config_path_is_loaded_and_no_config_disables_it() {
    let home = tempdir().unwrap();
    let root = tempdir().unwrap();
    let (env_key, config_dir) = if cfg!(windows) {
        ("APPDATA", home.path().join("dskr"))
    } else if cfg!(target_os = "macos") {
        (
            "HOME",
            home.path()
                .join("Library")
                .join("Application Support")
                .join("dskr"),
        )
    } else {
        ("HOME", home.path().join(".config").join("dskr"))
    };
    fs::create_dir_all(&config_dir).unwrap();
    fs::write(config_dir.join("config"), "load = turbo\n").unwrap();
    let home_value = home.path().to_string_lossy().into_owned();
    let root_arg = root.path().to_string_lossy().into_owned();

    // 既定パスの壊れた設定は起動エラーになる。
    let out = run_raw(
        &[("DSKR_LANG", "en"), (env_key, &home_value)],
        &["--no-tui", "--color", "never", &root_arg],
    );
    assert_eq!(out.status.code(), Some(1), "{}", dump(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Invalid config value"), "{stderr}");

    // --no-config なら既定パスを読まずに実行できる。
    let out = run_raw(
        &[("DSKR_LANG", "en"), (env_key, &home_value)],
        &["--no-config", "--no-tui", "--color", "never", &root_arg],
    );
    assert!(out.status.success(), "{}", dump(&out));
}
