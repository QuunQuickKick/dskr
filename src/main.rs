use std::ffi::OsString;
use std::fs;
use std::io::{stdout, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use crossterm::event::{self, Event, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use dskr::app::{App, RecursiveDeleteOutcome};
use dskr::cli;
use dskr::cli::{
    Cli, ColorArg, LoadPreset, LoadValues, MetricOpt, OutputFormatArg, ProfileOpt, UnitArg,
    UnitSystemArg,
};
use dskr::format::{parse_size, SizeFormat, UnitDisplay, UnitSystem};
use dskr::locale::{self, Locale};
use dskr::metric::Metric;
use dskr::output::{self, OutputFormat, OutputOptions};
use dskr::path::{classify_root, RootKind};
use dskr::recursive_delete::RecursiveDeleteOptions;
use dskr::report::{self, ReportMeta};
use dskr::scan::engine::{Control, ControlState, EngineConfig, Progress};
use dskr::scan::run;
use dskr::sort::{SortDir, SortField, SortSpec};
use dskr::startup::{RootError, StartupError, StartupWarning};
use dskr::ui;

enum WorkerMsg {
    ScanDone(Box<dskr::scan::ScanOutcome>),
    ScanFailed(String),
    DeleteDone(RecursiveDeleteOutcome),
}

fn spawn_scan(
    cfg: EngineConfig,
    progress: Arc<Progress>,
    control: Arc<Control>,
    tx: std::sync::mpsc::Sender<WorkerMsg>,
    locale: Locale,
) -> Result<(), String> {
    let panic_msg =
        dskr::l10n::app_message(locale, &dskr::l10n::AppMsg::ScanWorkerPanicked).to_string();
    std::thread::Builder::new()
        .name("dskr-scan".into())
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run(cfg, progress, control)
            }));
            let msg = match result {
                Ok(out) => WorkerMsg::ScanDone(Box::new(out)),
                Err(_) => WorkerMsg::ScanFailed(panic_msg),
            };
            let _ = tx.send(msg);
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// 再帰削除の OS エラーに、Windows のネットワーク共有での補足を付ける。
///
/// アクセス拒否 (PermissionDenied) かつネットワークパスの場合だけ、
/// 読み取り専用ファイルが原因で失敗し得ることを追記する。
fn recursive_delete_failure_detail(
    path: &std::path::Path,
    error: &std::io::Error,
    locale: Locale,
) -> String {
    let detail = error.to_string();
    #[cfg(windows)]
    {
        if error.kind() == std::io::ErrorKind::PermissionDenied
            && dskr::scan::platform::is_network_path(path)
        {
            return format!(
                "{detail}\n{}",
                dskr::l10n::recursive_delete_permission_hint(locale)
            );
        }
    }
    let _ = (path, locale);
    detail
}

fn spawn_recursive_delete(
    path: PathBuf,
    tx: std::sync::mpsc::Sender<WorkerMsg>,
    locale: Locale,
) -> Result<(), String> {
    let panic_msg =
        dskr::l10n::app_message(locale, &dskr::l10n::AppMsg::RecursiveDeleteWorkerPanicked)
            .to_string();
    std::thread::Builder::new()
        .name("dskr-delete".into())
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                match dskr::recursive_delete::remove_tree(&path) {
                    Ok(()) => RecursiveDeleteOutcome::Done,
                    Err(e) => {
                        let detail = recursive_delete_failure_detail(&path, &e, locale);
                        // 最終状態を確認できない場合だけ Unknown とする。
                        // TUI を止めないよう、この stat もワーカーで行う。
                        match std::fs::symlink_metadata(&path) {
                            Err(meta) if meta.kind() != std::io::ErrorKind::NotFound => {
                                RecursiveDeleteOutcome::Unknown(detail)
                            }
                            _ => RecursiveDeleteOutcome::Failed(detail),
                        }
                    }
                }
            }));
            let msg = match result {
                Ok(outcome) => WorkerMsg::DeleteDone(outcome),
                Err(_) => WorkerMsg::DeleteDone(RecursiveDeleteOutcome::Unknown(panic_msg)),
            };
            let _ = tx.send(msg);
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn begin_rescan(
    app: &mut App,
    cfg: EngineConfig,
    tx: std::sync::mpsc::Sender<WorkerMsg>,
    locale: Locale,
) -> Result<(), String> {
    let progress = Arc::new(Progress::new());
    let control = Arc::new(Control::new());
    app.begin_rescan(progress.clone(), control.clone());
    spawn_scan(cfg, progress, control, tx, locale)
}

/// 起動時の警告を Locale に応じて stderr に出す。
fn startup_warn(locale: Locale, warning: &StartupWarning) {
    eprintln!(
        "{}{}",
        dskr::l10n::warning_prefix(locale),
        dskr::l10n::startup_warning_message(locale, warning)
    );
}

/// 優先度適用の警告を Locale に応じて stderr に出す。
fn priority_warn(locale: Locale, warning: dskr::scan::platform::PriorityWarning) {
    eprintln!(
        "{}{}",
        dskr::l10n::warning_prefix(locale),
        dskr::l10n::priority_warning_message(locale, &warning)
    );
}

fn main() -> ExitCode {
    // help / version の表示言語だけを決める pre-scan。
    // 通常の引数解釈の唯一の正は clap であり、pre-scan はここでしか使わない。
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let (help_locale, pre_scan_invalid) = locale::locale_for_help(&args);
    let (mut cli, matches) = match cli::try_parse_with_matches(help_locale) {
        Ok(parsed) => parsed,
        Err(e) => {
            // help / version を表示する場合に限り、pre-scan の DSKR_LANG 警告を出す。
            // 警告は stderr、help / version は stdout。順序は保証しない。
            if !e.use_stderr() {
                if let Some(value) = &pre_scan_invalid {
                    eprintln!("{}", help_locale.invalid_dskr_lang_warning(value));
                }
            }
            e.exit()
        }
    };

    // 設定ファイルのエラー表示に使う Locale。設定の lang はまだ適用していない。
    let pre_config_locale = match cli.lang {
        Some(lang) => Locale::from(lang),
        None => locale::resolve_from_env(locale::os_locale()).locale,
    };
    let config = match dskr::config::load_for_cli(&cli) {
        Ok(config) => config,
        Err(error) => {
            eprintln!(
                "dskr: {}",
                dskr::l10n::config_error_message(pre_config_locale, &error)
            );
            return ExitCode::from(1);
        }
    };
    dskr::config::apply_to_cli(&mut cli, &matches, &config);

    // 通常実行の Locale。CLI > 設定ファイル > 環境 / OS。
    // `--lang` が指定されている場合は下位候補を評価しないため、
    // DSKR_LANG の警告も出さない。
    let (locale, invalid_dskr_lang) = match cli.lang {
        Some(lang) => (Locale::from(lang), None),
        None => {
            let resolved = locale::resolve_from_env(locale::os_locale());
            (resolved.locale, resolved.invalid_dskr_lang)
        }
    };
    if let Some(value) = &invalid_dskr_lang {
        // 警告は解決後の Locale で stderr に出す。stdout はレポート / JSON / CSV 専用。
        eprintln!("{}", locale.invalid_dskr_lang_warning(value));
    }

    match try_main(cli, locale) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(130) => {
            eprintln!("dskr: {}", dskr::l10n::aborted_message(locale));
            ExitCode::from(130)
        }
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("dskr: {}", dskr::l10n::startup_error_message(locale, &e));
            ExitCode::FAILURE
        }
    }
}

fn try_main(cli: Cli, locale: Locale) -> Result<u32, StartupError> {
    let root = cli.path.clone().unwrap_or_else(|| PathBuf::from("."));
    let kind = classify_root(&root)?;
    let md = fs::metadata(&root).map_err(|e| {
        StartupError::Path(dskr::path::PathError::StatFailed {
            path: root.display().to_string(),
            source: dskr::oserror::OsError::from_io(&e),
        })
    })?;
    if !md.is_dir() {
        return Err(StartupError::Path(dskr::path::PathError::NotADirectory {
            path: root.display().to_string(),
        }));
    }

    #[cfg(windows)]
    if cli.nice.is_some() {
        startup_warn(locale, &StartupWarning::NiceUnsupportedOnWindows);
    }
    #[cfg(not(windows))]
    if cli.skip_cloud_placeholders {
        startup_warn(locale, &StartupWarning::SkipCloudPlaceholdersUnsupported);
    }
    #[cfg(not(windows))]
    if cli.allow_network_delete {
        startup_warn(locale, &StartupWarning::NetworkDeleteUnsupported);
    }

    let network_profile = match cli.profile {
        ProfileOpt::Auto => kind.is_network(),
        ProfileOpt::Local => false,
        ProfileOpt::Network => true,
    };

    // --local-only: ネットワークFSへのアクセスを一切行わない
    if cli.local_only {
        if cli.follow_links {
            startup_warn(locale, &StartupWarning::FollowLinksDisabledByLocalOnly);
        }
        if kind.is_network() {
            return Err(StartupError::Root(RootError::LocalOnlyNetworkPath));
        }
        if dskr::scan::platform::is_network_fs(&root) {
            return Err(StartupError::Root(RootError::LocalOnlyNetworkFs));
        }
    }

    let cpus = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let preset = LoadValues::resolve(cli.load, network_profile, cpus);
    let (mut threads, mut nice, mut io, mut rate) =
        (preset.threads, preset.nice, preset.io, preset.rate);
    if cli.one_file_system && cli.follow_links {
        startup_warn(locale, &StartupWarning::FollowLinksDisabledByOneFileSystem);
    }
    if let Some(t) = cli.threads {
        // スレッド爆発によるリソース枯渇を防ぐ
        if t > 256 {
            startup_warn(locale, &StartupWarning::ThreadsClamped { max: 256 });
        }
        threads = t.clamp(1, 256);
    }
    if cli.nice.is_some() {
        nice = cli.nice;
    }
    if cli.io_priority.is_some() {
        io = cli.io_priority;
    }
    if let Some(r) = cli.max_entries_per_sec {
        rate = r.max(50);
    }

    for w in dskr::scan::platform::apply_priority(nice, io) {
        priority_warn(locale, w);
    }

    let want_allocated = match cli.metric {
        MetricOpt::Allocated | MetricOpt::SharedOnce => true,
        MetricOpt::Logical => false,
        MetricOpt::Auto => !network_profile,
    };
    let initial_metric = resolve_metric(cli.metric, want_allocated);
    let min_size = match &cli.min_size {
        Some(s) => {
            parse_size(s).ok_or_else(|| StartupError::MinSizeInvalid { input: s.clone() })?
        }
        None => 0,
    };
    // ノード番号は u32 のため、上限を u32::MAX にクランプする
    let max_nodes = if cli.max_nodes > u32::MAX as u64 {
        startup_warn(locale, &StartupWarning::MaxNodesClamped { max: u32::MAX });
        u32::MAX as u64
    } else {
        cli.max_nodes
    };
    let skip_pseudo = cfg!(target_os = "linux") && root.as_os_str() == std::ffi::OsStr::new("/");

    let cfg = EngineConfig {
        root: root.clone(),
        follow_links: cli.follow_links,
        one_file_system: cli.one_file_system,
        excludes: cli.exclude.clone(),
        skip_hidden: cli.exclude_hidden,
        min_size,
        max_depth: cli.max_depth,
        max_nodes,
        threads,
        rate_limit: rate,
        skip_cloud_placeholders: cli.skip_cloud_placeholders,
        want_allocated,
        shared_blocks: cli.shared_blocks,
        want_identity: cli.allow_delete,
        skip_pseudo,
        network: network_profile,
        root_is_network: kind.is_network(),
        allow_network_delete: cli.allow_network_delete,
        local_only: cli.local_only,
    };

    let progress = Arc::new(Progress::new());
    let control = Arc::new(Control::new());

    let profile_label = if network_profile { "network" } else { "local" }.to_string();
    let options_json = options_json(&cli, threads, rate, profile_label.as_str());
    let sort_spec: SortSpec = match &cli.sort {
        Some(s) => s.parse()?,
        None => SortSpec {
            field: SortField::Size,
            dir: SortDir::Desc,
        },
    };
    let size_format = to_size_format(cli.units, cli.unit);
    let headless_mode = headless_requested(&cli);

    if matches!(cli.format, Some(OutputFormatArg::Json)) && cli.json.is_some() {
        return Err(StartupError::FormatAliasConflict { alias: "json" });
    }
    if matches!(cli.format, Some(OutputFormatArg::Csv)) && cli.csv.is_some() {
        return Err(StartupError::FormatAliasConflict { alias: "csv" });
    }
    if cli.allow_delete && headless_mode {
        return Err(StartupError::AllowDeleteHeadless);
    }
    if cli.pause_on_start {
        if headless_mode {
            startup_warn(locale, &StartupWarning::PauseOnStartIgnored);
        } else {
            control.pause();
        }
    }

    let delete_blocked_reason = if cli.allow_delete {
        root_link_delete_reason(&root)
    } else {
        None
    };
    if let Some(reason) = &delete_blocked_reason {
        // 削除ブロック理由は安全性に関わる文言のため、Locale 別の表示は l10n 経由。
        // 内部では文境界に改行を含むため、stderr では1行へ戻す。
        let message = dskr::l10n::delete_block_reason_message(locale, reason).replace('\n', " ");
        eprintln!("{}{}", dskr::l10n::warning_prefix(locale), message);
    }
    // ネットワークルートはセッション全体ではなく対象単位で拒否する。
    // 起動時には警告だけ出し、削除確認ダイアログで理由を表示する。
    if cli.allow_delete {
        if cli.allow_network_delete && cfg.root_is_network {
            eprintln!(
                "{}{}",
                dskr::l10n::warning_prefix(locale),
                dskr::l10n::network_delete_enabled_message(locale)
            );
        }
        if let Some(reason) = cfg.identity_blocked_reason() {
            let message =
                dskr::l10n::delete_block_reason_message(locale, &reason).replace('\n', " ");
            eprintln!("{}{}", dskr::l10n::warning_prefix(locale), message);
        }
    }

    if headless_mode {
        headless(
            &cli,
            cfg,
            progress,
            control,
            kind,
            &profile_label,
            threads,
            &options_json,
            sort_spec,
            size_format,
            locale,
        )
    } else {
        let recursive_options = RecursiveDeleteOptions {
            filtered_scan: !cli.exclude.is_empty()
                || cli.exclude_hidden
                || cli.min_size.is_some()
                || cli.max_depth.is_some()
                || cli.follow_links
                || cli.one_file_system
                || cli.local_only
                || cli.max_nodes != dskr::scan::MAX_NODES_DEFAULT
                || cli.skip_cloud_placeholders,
            elevation: dskr::recursive_delete::elevation_status(),
        };
        tui(TuiParams {
            cfg,
            progress,
            control,
            root,
            kind,
            profile_label,
            threads,
            metric: initial_metric,
            allow_delete: cli.allow_delete,
            allow_network_delete: cli.allow_network_delete,
            allow_recursive_delete: cli.allow_recursive_delete,
            recursive_options,
            delete_blocked_reason,
            options_json,
            sort_spec,
            size_format,
            locale,
        })
        .map_err(|e| StartupError::Runtime { detail: e })
    }
}

fn headless_requested(cli: &Cli) -> bool {
    cli.no_tui
        || cli.top.is_some()
        || cli.format.is_some()
        || cli.output.is_some()
        || cli.json.is_some()
        || cli.csv.is_some()
}

/// 走査ルート自体がリンクの場合、リンク経由の削除を避けるため削除を拒否する。
fn root_link_delete_reason(root: &Path) -> Option<dskr::delete::DeleteBlockReason> {
    // `..` はリンクを辿った後に親へ移動するため、リンク判定を単純化できない。
    if root
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Some(dskr::delete::DeleteBlockReason::RootContainsParentDir);
    }
    // 末尾の区切りや `./` は symlink_metadata がリンクを辿る原因になるため、
    // 字句的に落としてから最終要素を判定する。
    let normalized: PathBuf = root
        .components()
        .filter(|c| !matches!(c, std::path::Component::CurDir))
        .collect();
    let md = fs::symlink_metadata(&normalized).ok()?;
    if md.file_type().is_symlink() || dskr::scan::platform::is_reparse_point(&md) {
        return Some(dskr::delete::DeleteBlockReason::RootIsLink);
    }
    None
}

fn to_output_format(arg: OutputFormatArg) -> OutputFormat {
    match arg {
        OutputFormatArg::Report => OutputFormat::Report,
        OutputFormatArg::Tree => OutputFormat::Tree,
        OutputFormatArg::Flat => OutputFormat::Flat,
        OutputFormatArg::Markdown => OutputFormat::Markdown,
        OutputFormatArg::Html => OutputFormat::Html,
        OutputFormatArg::Json => OutputFormat::Json,
        OutputFormatArg::Csv => OutputFormat::Csv,
    }
}

/// CLI の指定と実効 allocated 取得可否から初期指標を決める。
fn resolve_metric(opt: MetricOpt, want_allocated: bool) -> Metric {
    match opt {
        MetricOpt::SharedOnce => Metric::SharedOnce,
        MetricOpt::Allocated => Metric::Allocated,
        MetricOpt::Logical => Metric::Logical,
        MetricOpt::Auto => {
            if want_allocated {
                Metric::Allocated
            } else {
                Metric::Logical
            }
        }
    }
}

/// allocated (ディスク使用量) を実際に収集するか。
///
/// Windows のネットワークプロファイルでは、明示的に必要とされた場合を除いて
/// 取得しない (サーバへの余計な往復を避ける)。
fn disk_usage_collected(want_allocated: bool, network: bool) -> bool {
    !cfg!(windows) || want_allocated || !network
}

fn to_size_format(units: UnitSystemArg, unit: UnitArg) -> SizeFormat {
    let system = match units {
        UnitSystemArg::Iec => UnitSystem::Iec,
        UnitSystemArg::Si => UnitSystem::Si,
    };
    let display = match unit {
        UnitArg::Auto => UnitDisplay::Auto,
        UnitArg::B => UnitDisplay::Fixed(0),
        UnitArg::Kib => UnitDisplay::Fixed(1),
        UnitArg::Mib => UnitDisplay::Fixed(2),
        UnitArg::Gib => UnitDisplay::Fixed(3),
        UnitArg::Tib => UnitDisplay::Fixed(4),
        UnitArg::Pib => UnitDisplay::Fixed(5),
        UnitArg::Eib => UnitDisplay::Fixed(6),
    };
    SizeFormat { system, display }
}

fn color_enabled(choice: ColorArg, to_file: bool) -> bool {
    match choice {
        ColorArg::Always => true,
        ColorArg::Never => false,
        ColorArg::Auto => {
            !to_file
                && std::io::stdout().is_terminal()
                && (!cfg!(windows) || std::env::var_os("WT_SESSION").is_some())
        }
    }
}

fn options_json(cli: &Cli, threads: usize, rate: u64, profile: &str) -> String {
    let load = match cli.load {
        LoadPreset::Low => "low",
        LoadPreset::Normal => "normal",
        LoadPreset::Max => "max",
    };
    let excl = cli
        .exclude
        .iter()
        .map(|e| report::json_string(e))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"load\":\"{load}\",\"profile\":\"{profile}\",\"follow_links\":{},\"one_file_system\":{},\"excludes\":[{excl}],\"exclude_hidden\":{},\"min_size\":{},\"max_depth\":{},\"max_nodes\":{},\"rate_limit\":{},\"skip_cloud_placeholders\":{},\"shared_blocks\":{},\"threads\":{}}}",
        cli.follow_links,
        cli.one_file_system,
        cli.exclude_hidden,
        cli.min_size.as_deref().and_then(parse_size).unwrap_or(0),
        cli.max_depth.map(|d| d.to_string()).unwrap_or_else(|| "null".into()),
        cli.max_nodes,
        rate,
        cli.skip_cloud_placeholders,
        cli.shared_blocks,
        threads,
    )
}

#[allow(clippy::too_many_arguments)]
fn write_output_target(
    path: Option<&Path>,
    outcome: &dskr::scan::ScanOutcome,
    meta: &ReportMeta,
    opts: &OutputOptions,
) -> Result<(), StartupError> {
    if let Some(p) = path.filter(|p| *p != Path::new("-")) {
        let file = report::create_private(p, false).map_err(|e| {
            StartupError::Output(dskr::startup::OutputError::OpenFailed {
                path: p.display().to_string(),
                source: dskr::oserror::OsError::from_io(&e),
            })
        })?;
        let mut w = std::io::BufWriter::with_capacity(64 * 1024, file);
        output::write_output(&mut w, outcome, meta, opts).map_err(|e| {
            StartupError::Output(dskr::startup::OutputError::WriteFailed {
                path: p.display().to_string(),
                source: dskr::oserror::OsError::from_io(&e),
            })
        })?;
        use std::io::Write;
        w.flush().map_err(|e| {
            StartupError::Output(dskr::startup::OutputError::WriteFailed {
                path: p.display().to_string(),
                source: dskr::oserror::OsError::from_io(&e),
            })
        })?;
        eprintln!("{}", dskr::l10n::output_written(opts.locale, p));
        Ok(())
    } else {
        let stdout = std::io::stdout();
        let mut w = std::io::BufWriter::with_capacity(64 * 1024, stdout.lock());
        match output::write_output(&mut w, outcome, meta, opts) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => return Ok(()),
            Err(e) => {
                return Err(StartupError::Output(
                    dskr::startup::OutputError::StdoutFailed {
                        source: dskr::oserror::OsError::from_io(&e),
                    },
                ))
            }
        }
        use std::io::Write;
        match w.flush() {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
            Err(e) => Err(StartupError::Output(
                dskr::startup::OutputError::StdoutFailed {
                    source: dskr::oserror::OsError::from_io(&e),
                },
            )),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn headless(
    cli: &Cli,
    cfg: EngineConfig,
    progress: Arc<Progress>,
    control: Arc<Control>,
    kind: RootKind,
    profile_label: &str,
    threads: usize,
    options_json: &str,
    sort_spec: SortSpec,
    size_format: SizeFormat,
    locale: Locale,
) -> Result<u32, StartupError> {
    let cfg_root = cfg.root.clone();
    let want_allocated = cfg.want_allocated;
    let allocated_collected = disk_usage_collected(want_allocated, cfg.network);
    let outcome = run(cfg, progress, control);
    if cli.metric == MetricOpt::SharedOnce && !outcome.tree.shared_blocks.published {
        return Err(StartupError::SharedBlocksUnavailable);
    }
    let metric = resolve_metric(cli.metric, want_allocated);
    let meta = report::build_meta(
        &outcome,
        &cfg_root.to_string_lossy(),
        kind.label(),
        profile_label,
        threads,
        options_json,
        metric.code(),
        allocated_collected,
    );

    let explicit_format = cli.format.map(to_output_format);
    let primary = match explicit_format {
        Some(f) => Some(f),
        None => {
            if cli.no_tui || cli.top.is_some() || cli.output.is_some() {
                Some(OutputFormat::Report)
            } else {
                None
            }
        }
    };

    if let Some(format) = primary {
        let depth = cli.depth.unwrap_or_else(|| format.default_depth());
        let top = cli.top.unwrap_or_else(|| format.default_top());
        let path = cli.output.as_deref();
        let to_file = matches!(path, Some(p) if p != Path::new("-"));
        let opts = OutputOptions {
            format,
            depth,
            top,
            sort_field: sort_spec.field,
            sort_dir: sort_spec.dir,
            size: size_format,
            ascii: cli.ascii,
            color: color_enabled(cli.color, to_file),
            metric,
            locale,
        };
        write_output_target(path, &outcome, &meta, &opts)?;
    }

    // 既存の --json / --csv 指定は追加出力として維持する
    if let Some(j) = &cli.json {
        let opts = OutputOptions {
            format: OutputFormat::Json,
            depth: 0,
            top: 0,
            sort_field: sort_spec.field,
            sort_dir: sort_spec.dir,
            size: size_format,
            ascii: false,
            color: false,
            metric,
            locale,
        };
        write_output_target(Some(j), &outcome, &meta, &opts)?;
    }
    if let Some(c) = &cli.csv {
        let opts = OutputOptions {
            format: OutputFormat::Csv,
            depth: 0,
            top: 0,
            sort_field: sort_spec.field,
            sort_dir: sort_spec.dir,
            size: size_format,
            ascii: false,
            color: false,
            metric,
            locale,
        };
        write_output_target(Some(c), &outcome, &meta, &opts)?;
    }

    Ok(if outcome.cancelled { 130 } else { 0 })
}

/// TUI 起動に必要な一式。try_main で組み立てて tui() へ渡す。
struct TuiParams {
    cfg: EngineConfig,
    progress: Arc<Progress>,
    control: Arc<Control>,
    root: PathBuf,
    kind: RootKind,
    profile_label: String,
    threads: usize,
    metric: Metric,
    allow_delete: bool,
    allow_network_delete: bool,
    allow_recursive_delete: bool,
    recursive_options: RecursiveDeleteOptions,
    delete_blocked_reason: Option<dskr::delete::DeleteBlockReason>,
    options_json: String,
    sort_spec: SortSpec,
    size_format: SizeFormat,
    locale: Locale,
}

fn tui(p: TuiParams) -> Result<u32, String> {
    enable_raw_mode().map_err(|e| e.to_string())?;
    if let Err(e) = execute!(stdout(), EnterAlternateScreen) {
        let _ = disable_raw_mode();
        return Err(e.to_string());
    }

    // パニック時も端末を復元する
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(stdout(), LeaveAlternateScreen);
        default_hook(info);
    }));

    let res = run_tui(p);

    let _ = disable_raw_mode();
    let _ = execute!(stdout(), LeaveAlternateScreen);

    match res {
        Ok((code, force)) => {
            if force {
                // 応答しないネットワーク等で走査スレッドが残っていても即終了。
                // 端末は復元済み。
                std::process::exit(130);
            }
            Ok(code)
        }
        Err(e) => Err(e),
    }
}

fn run_tui(p: TuiParams) -> Result<(u32, bool), String> {
    let TuiParams {
        cfg,
        progress,
        control,
        root,
        kind,
        profile_label,
        threads,
        metric,
        allow_delete,
        allow_network_delete,
        allow_recursive_delete,
        recursive_options,
        delete_blocked_reason,
        options_json,
        sort_spec,
        size_format,
        locale,
    } = p;

    let mut terminal = Terminal::new(CrosstermBackend::new(stdout())).map_err(|e| e.to_string())?;
    let _ = terminal.clear();

    // 走査スレッド。再スキャンでも同じチャネルを使う。
    let (tx, rx) = std::sync::mpsc::channel();
    spawn_scan(
        cfg.clone(),
        progress.clone(),
        control.clone(),
        tx.clone(),
        locale,
    )?;

    // 収集済みかを engine 設定から一元的に決める (UI 側で再判定しない)。
    let alloc_collected = disk_usage_collected(cfg.want_allocated, cfg.network);
    let mut app = App::new(
        root,
        kind,
        profile_label,
        metric,
        alloc_collected,
        allow_delete,
        progress,
        control,
        threads,
        options_json,
        locale,
    );
    app.sort_field = sort_spec.field;
    app.sort_dir = sort_spec.dir;
    app.allow_network_delete = allow_network_delete;
    app.size_format = size_format;
    app.delete_blocked_reason = delete_blocked_reason;
    app.set_recursive_delete(allow_recursive_delete, recursive_options);

    loop {
        app.paused = app.control.state() == ControlState::Paused;
        terminal
            .draw(|f| ui::draw(f, &mut app))
            .map_err(|e| e.to_string())?;

        if event::poll(Duration::from_millis(100)).map_err(|e| e.to_string())? {
            if let Event::Key(k) = event::read().map_err(|e| e.to_string())? {
                if k.kind == KeyEventKind::Press {
                    app.on_key(k);
                }
            }
        }
        if let Some(path) = app.take_recursive_delete_request() {
            if let Err(e) = spawn_recursive_delete(path, tx.clone(), locale) {
                app.fail_recursive_delete_start(e);
            }
        }
        if app.take_rescan_request() {
            if let Err(e) = begin_rescan(&mut app, cfg.clone(), tx.clone(), locale) {
                app.fail(e);
            }
        }
        while let Ok(msg) = rx.try_recv() {
            match msg {
                WorkerMsg::ScanDone(out) => app.finish(*out),
                WorkerMsg::ScanFailed(m) => app.fail(m),
                WorkerMsg::DeleteDone(result) => {
                    app.finish_recursive_delete(result);
                    if let Err(e) = begin_rescan(&mut app, cfg.clone(), tx.clone(), locale) {
                        app.fail(e);
                    }
                }
            }
        }
        if app.force_quit {
            break;
        }
        if app.quit && !app.scanning {
            break;
        }
    }

    let _ = terminal.show_cursor();
    Ok((if app.cancel_requested { 130 } else { 0 }, app.force_quit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn recursive_delete_worker_removes_directory() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        fs::create_dir(&victim).unwrap();
        fs::write(victim.join("keep.txt"), b"x").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();

        spawn_recursive_delete(victim.clone(), tx, Locale::En).unwrap();

        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            WorkerMsg::DeleteDone(RecursiveDeleteOutcome::Done) => {}
            WorkerMsg::DeleteDone(other) => panic!("deletion failed: {other:?}"),
            WorkerMsg::ScanDone(_) | WorkerMsg::ScanFailed(_) => {
                panic!("unexpected worker message")
            }
        }
        assert!(!victim.exists());
    }

    #[test]
    fn recursive_delete_worker_reports_failure() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        let (tx, rx) = std::sync::mpsc::channel();

        spawn_recursive_delete(missing, tx, Locale::En).unwrap();

        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            WorkerMsg::DeleteDone(RecursiveDeleteOutcome::Failed(_)) => {}
            WorkerMsg::DeleteDone(other) => panic!("expected a deletion failure: {other:?}"),
            WorkerMsg::ScanDone(_) | WorkerMsg::ScanFailed(_) => {
                panic!("unexpected worker message")
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn recursive_delete_network_permission_failure_includes_hint() {
        let path = std::path::Path::new(r"\\server\share\dir");
        let error = std::io::Error::from_raw_os_error(5);
        let detail = recursive_delete_failure_detail(path, &error, Locale::En);
        assert!(detail.contains(&error.to_string()), "{detail}");
        assert!(detail.contains("read-only"), "{detail}");
        assert!(detail.contains("does not change attributes"), "{detail}");
    }

    #[cfg(windows)]
    #[test]
    fn recursive_delete_local_permission_failure_omits_network_hint() {
        let dir = tempfile::tempdir().unwrap();
        let error = std::io::Error::from_raw_os_error(5);
        let detail = recursive_delete_failure_detail(dir.path(), &error, Locale::En);
        assert_eq!(detail, error.to_string());
    }

    #[test]
    fn normal_root_does_not_block_delete() {
        let dir = tempfile::tempdir().unwrap();
        assert!(root_link_delete_reason(dir.path()).is_none());
    }

    #[test]
    fn headless_requested_includes_no_tui() {
        let cli =
            Cli::try_parse_from(["dskr", ".", "--no-tui", "--pause-on-start"]).expect("parse");
        assert!(headless_requested(&cli));
    }

    #[cfg(unix)]
    #[test]
    fn symlink_root_blocks_delete() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        fs::create_dir(&target).unwrap();
        let link = dir.path().join("link");
        symlink(&target, &link).unwrap();

        assert!(root_link_delete_reason(&link).is_some());
        let with_slash = PathBuf::from(format!("{}/", link.display()));
        assert!(root_link_delete_reason(&with_slash).is_some());
        assert!(root_link_delete_reason(&target).is_none());
        assert!(root_link_delete_reason(&target.join("..")).is_some());
    }
}
