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
fn config_scan_conditions_apply_from_path_sections_and_cli_overrides() {
    let work = tempdir().unwrap();
    let root_dir = work.path().join("root");
    fs::create_dir_all(&root_dir).unwrap();
    fs::write(root_dir.join("keep.bin"), vec![0u8; 4096]).unwrap();
    fs::write(root_dir.join("tiny.bin"), vec![0u8; 10]).unwrap();
    fs::write(root_dir.join("gone.tmp"), vec![0u8; 4096]).unwrap();
    let sub = root_dir.join("sub");
    let deeper = sub.join("deeper");
    fs::create_dir_all(&deeper).unwrap();
    fs::write(sub.join("nested.bin"), vec![0u8; 4096]).unwrap();
    fs::write(deeper.join("way.bin"), vec![0u8; 4096]).unwrap();

    let config = write_config(
        work.path(),
        &format!(
            "exclude = *.tmp\nmin-size = 1K\n\n[path {}]\nmax-depth = 1\n",
            root_dir.display()
        ),
    );
    let config_arg = config.to_string_lossy().into_owned();
    let root_arg = root_dir.to_string_lossy().into_owned();
    let json = work.path().join("out.json");
    let json_arg = json.to_string_lossy().into_owned();

    let out = run_raw(
        &[("DSKR_LANG", "en")],
        &["--config", &config_arg, "--json", &json_arg, &root_arg],
    );
    assert!(out.status.success(), "{}", dump(&out));
    let data = fs::read_to_string(&json).unwrap();
    assert!(data.contains("\"excludes\":[\"*.tmp\"]"), "{data}");
    assert!(data.contains("\"min_size\":1024"), "{data}");
    assert!(data.contains("\"max_depth\":1"), "{data}");
    assert!(data.contains("\"name\":\"keep.bin\""), "{data}");
    assert!(!data.contains("\"name\":\"tiny.bin\""), "{data}");
    assert!(!data.contains("\"name\":\"gone.tmp\""), "{data}");
    assert!(!data.contains("\"name\":\"nested.bin\""), "{data}");
    assert!(!data.contains("\"name\":\"way.bin\""), "{data}");

    // CLI の明示値はパスセクションとグローバル既定値の両方を上書きする。
    let json2 = work.path().join("out2.json");
    let json2_arg = json2.to_string_lossy().into_owned();
    let out = run_raw(
        &[("DSKR_LANG", "en")],
        &[
            "--config",
            &config_arg,
            "--json",
            &json2_arg,
            "--exclude",
            "keep.bin",
            "--min-size",
            "0",
            "--max-depth",
            "2",
            &root_arg,
        ],
    );
    assert!(out.status.success(), "{}", dump(&out));
    let data = fs::read_to_string(&json2).unwrap();
    assert!(data.contains("\"excludes\":[\"keep.bin\"]"), "{data}");
    assert!(data.contains("\"min_size\":0"), "{data}");
    assert!(data.contains("\"max_depth\":2"), "{data}");
    assert!(!data.contains("\"name\":\"keep.bin\""), "{data}");
    assert!(data.contains("\"name\":\"tiny.bin\""), "{data}");
    assert!(data.contains("\"name\":\"gone.tmp\""), "{data}");
    assert!(data.contains("\"name\":\"nested.bin\""), "{data}");
    assert!(!data.contains("\"name\":\"way.bin\""), "{data}");
}

#[test]
fn config_output_and_performance_defaults_apply() {
    let work = tempdir().unwrap();
    let root_dir = work.path().join("root");
    let sub = root_dir.join("sub");
    fs::create_dir_all(&sub).unwrap();
    fs::write(root_dir.join("top.txt"), b"top").unwrap();
    fs::write(sub.join("deep.txt"), b"deep").unwrap();

    let config = write_config(
        work.path(),
        "depth = 1\nascii = true\nthreads = 3\nmax-entries-per-sec = 50\n",
    );
    let config_arg = config.to_string_lossy().into_owned();
    let root_arg = root_dir.to_string_lossy().into_owned();

    let out = run_raw(
        &[("DSKR_LANG", "en")],
        &[
            "--config",
            &config_arg,
            "--format",
            "tree",
            "--color",
            "never",
            &root_arg,
        ],
    );
    assert!(out.status.success(), "{}", dump(&out));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("|--") || text.contains("`--"), "{text}");
    assert!(text.contains("top.txt"), "{text}");
    assert!(!text.contains("deep.txt"), "{text}");

    // CLI の明示値は設定ファイルの出力既定値より優先する。
    let out = run_raw(
        &[("DSKR_LANG", "en")],
        &[
            "--config",
            &config_arg,
            "--format",
            "tree",
            "--depth",
            "2",
            "--color",
            "never",
            &root_arg,
        ],
    );
    assert!(out.status.success(), "{}", dump(&out));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("deep.txt"), "{text}");

    let json = work.path().join("out.json");
    let json_arg = json.to_string_lossy().into_owned();
    let out = run_raw(
        &[("DSKR_LANG", "en")],
        &["--config", &config_arg, "--json", &json_arg, &root_arg],
    );
    assert!(out.status.success(), "{}", dump(&out));
    let data = fs::read_to_string(&json).unwrap();
    assert!(data.contains("\"threads\":3"), "{data}");
    assert!(data.contains("\"rate_limit\":50"), "{data}");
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
