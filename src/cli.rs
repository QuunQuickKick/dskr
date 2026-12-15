use std::path::PathBuf;

use clap::builder::{EnumValueParser, PossibleValue, TypedValueParser};
use clap::{Arg, Command, CommandFactory, FromArgMatches, Parser, ValueEnum};

use crate::locale::Locale;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum LoadPreset {
    /// 裏で回しても負荷を抑える (スレッドを CPU/4・最大8、優先度を下げ、ネットワークのみレート制限)
    Low,
    /// 通常 (ローカルは論理CPU数、ネットワークは8〜32スレッド)
    Normal,
    /// 最大 (スレッドを通常の2倍。SSD/NVMe・ネットワーク向け)
    Max,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ProfileOpt {
    /// 自動判定 (Windows: UNC/ネットワークドライブ。Unix: 通常ローカル)
    Auto,
    /// ローカルとして扱う
    Local,
    /// ネットワーク向け設定を強制 (Unix の NFS/SMB など)
    Network,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum IoPriority {
    /// 最も低い I/O 優先度
    Idle,
    /// 低い I/O 優先度
    Low,
    /// 通常 (OS の既定)
    Normal,
}

/// `--load` と環境 (ローカル/ネットワーク、論理CPU数) から解決した実効値。
/// 個別オプション (`--threads` など) による上書きは呼び出し側で行う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadValues {
    pub threads: usize,
    pub nice: Option<i32>,
    pub io: Option<IoPriority>,
    /// 1秒あたりの項目数上限 (全ワーカー合計)。0 は無制限。
    pub rate: u64,
}

impl LoadValues {
    /// `cpus` は論理 CPU 数、`network` はネットワークプロファイルかどうか。
    pub fn resolve(load: LoadPreset, network: bool, cpus: usize) -> Self {
        let cpus = cpus.max(1);
        // ネットワークはレイテンシ隠蔽のためスレッドを多めにする。
        // low / max はこの基準を分割・倍加する。
        let base = if network {
            cpus.saturating_mul(4).clamp(8, 32)
        } else {
            cpus
        };
        match load {
            LoadPreset::Low => LoadValues {
                threads: base.div_ceil(4).clamp(1, 8),
                nice: Some(10),
                io: Some(IoPriority::Idle),
                // ローカルはスレッド数と優先度に任せ、ネットワークのみレートを制限する
                rate: if network { 2_000 } else { 0 },
            },
            LoadPreset::Normal => LoadValues {
                threads: base,
                nice: None,
                io: None,
                rate: 0,
            },
            LoadPreset::Max => LoadValues {
                threads: base.saturating_mul(2).clamp(2, 64),
                nice: None,
                io: None,
                rate: 0,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum MetricOpt {
    /// 自動: ローカルはディスク上の使用量、ネットワークは見かけのサイズ
    Auto,
    /// ディスク上の使用量
    Allocated,
    /// 見かけのサイズ
    Logical,
    /// 共有ブロックを1回だけ計上したサイズ
    SharedOnce,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum OutputFormatArg {
    /// 概要レポート (画面を使わないときの既定)
    Report,
    /// フォルダ構成
    Tree,
    /// du 風のフラット一覧
    Flat,
    /// Markdown レポート
    Markdown,
    /// 単一 HTML レポート
    Html,
    Json,
    Csv,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum UnitSystemArg {
    /// 1024 基準 (KiB/MiB/GiB)
    Iec,
    /// 1000 基準 (KB/MB/GB)
    Si,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum UnitArg {
    Auto,
    B,
    Kib,
    Mib,
    Gib,
    Tib,
    Pib,
    Eib,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ColorArg {
    Auto,
    Always,
    Never,
}

/// 表示言語。
///
/// 選択肢に doc comment を付けない。derive の doc comment は `PossibleValue` の
/// 説明として英語ヘルプにも表示されるため、日本語の混在を避けるために
/// `en` / `ja` のみを値として見せる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum LangArg {
    En,
    Ja,
}

impl From<LangArg> for Locale {
    fn from(lang: LangArg) -> Self {
        match lang {
            LangArg::En => Locale::En,
            LangArg::Ja => Locale::Ja,
        }
    }
}

#[derive(Parser, Debug)]
#[cfg_attr(
    windows,
    command(after_help = r#"例:
  dskr C:\Users                              # TUI で探索
  dskr \\server\share --profile network      # UNC パス
  dskr \\?\UNC\server\share\data             # 拡張長パス
  dskr C:\Users --allow-delete               # TUI で削除も可能にする
  dskr C:\Users --no-tui                     # サマリーレポート
  dskr C:\Users --format html --output report.html
"#)
)]
#[cfg_attr(
    target_os = "macos",
    command(after_help = r#"例:
  dskr ~/Library                             # TUI で探索
  dskr /Volumes/nas --profile network --load low
  dskr ~/Library --format tree --depth 2
  dskr ~/Library --format html --output report.html
  dskr /var --no-tui --json out.json --csv out.csv
  dskr ~/Library --allow-delete
"#)
)]
#[cfg_attr(
    all(unix, not(target_os = "macos")),
    command(after_help = r#"例:
  dskr /var                                  # TUI で探索
  dskr /mnt/nas --profile network --load low
  dskr /var --format tree --depth 2
  dskr /var --format html --output report.html
  dskr /var --no-tui --json out.json --csv out.csv
  dskr /var --allow-delete
"#)
)]
#[command(
    name = "dskr",
    version,
    about = "指定ディレクトリ配下のディスク使用量を高速に調べ、表示するツール"
)]
pub struct Cli {
    /// 走査対象ディレクトリ (省略時はカレント)
    pub path: Option<PathBuf>,

    /// 負荷プリセット
    #[arg(short = 'l', long, value_enum, default_value_t = LoadPreset::Normal)]
    pub load: LoadPreset,

    #[arg(short = 'p', long, value_enum, default_value_t = ProfileOpt::Auto)]
    #[cfg_attr(
        windows,
        arg(help = "プロファイル (auto は UNC / ネットワークドライブを自動判定)")
    )]
    #[cfg_attr(
        target_os = "macos",
        arg(help = "プロファイル (auto は通常ローカル。ネットワークは network を指定)")
    )]
    #[cfg_attr(
        all(unix, not(target_os = "macos")),
        arg(help = "プロファイル (auto は通常ローカル。NFS/SMB などは network を指定)")
    )]
    pub profile: ProfileOpt,

    /// 走査ワーカースレッド数 (既定: プリセットに従う)
    #[arg(short = 'j', long)]
    pub threads: Option<usize>,

    #[arg(long)]
    #[cfg_attr(windows, arg(hide = true))]
    #[cfg_attr(unix, arg(help = "nice 値を適用 (0-19)"))]
    pub nice: Option<i32>,

    #[arg(long, value_enum)]
    #[cfg_attr(
        windows,
        arg(help = "I/O 優先度 (プロセス優先度を下げ、EcoQoS を有効化)")
    )]
    #[cfg_attr(
        target_os = "macos",
        arg(help = "I/O 優先度 (macOS は未対応。nice のみ適用)")
    )]
    #[cfg_attr(
        target_os = "linux",
        arg(help = "I/O 優先度 (Linux: ioprio。未対応アーキテクチャでは警告)")
    )]
    #[cfg_attr(
        all(unix, not(any(target_os = "linux", target_os = "macos"))),
        arg(help = "I/O 優先度 (このプラットフォームでは未対応)")
    )]
    pub io_priority: Option<IoPriority>,

    /// 1秒あたりに調べる項目数の上限 (全ワーカー合計、最小50)
    #[arg(long)]
    pub max_entries_per_sec: Option<u64>,

    /// 保持ノード数の上限 (超過分は省略され truncated 表示)
    #[arg(long, default_value_t = crate::scan::MAX_NODES_DEFAULT)]
    pub max_nodes: u64,

    /// このサイズ未満のファイルを集計しない (例: 10M)
    #[arg(short = 'm', long)]
    pub min_size: Option<String>,

    /// この深さより深い階層を作らない (ルート = 0)
    #[arg(short = 'D', long)]
    pub max_depth: Option<u16>,

    #[arg(short = 'L', long)]
    #[cfg_attr(
        windows,
        arg(
            help = "シンボリックリンク / ジャンクションを辿る (ループ検出あり。同一ボリューム内のみ。-x / local-only では辿らない)"
        )
    )]
    #[cfg_attr(
        target_os = "macos",
        arg(help = "シンボリックリンクを辿る (ループ検出あり。-x / local-only では辿らない)")
    )]
    #[cfg_attr(
        all(unix, not(target_os = "macos")),
        arg(
            help = "シンボリックリンクを辿る (ループ検出あり。別FSへは -x / local-only 指定時に辿らない)"
        )
    )]
    pub follow_links: bool,

    #[arg(long)]
    #[cfg_attr(
        windows,
        arg(help = "UNC / ネットワークドライブ / 別ボリュームを走査せず、リンクも辿らない")
    )]
    #[cfg_attr(
        target_os = "macos",
        arg(help = "ネットワークマウント (NFS/SMB/WebDAV など) を走査せず、リンクも辿らない")
    )]
    #[cfg_attr(
        target_os = "linux",
        arg(help = "ネットワークFS (NFS/SMB/FUSE/9p など) を走査せず、リンクも辿らない")
    )]
    #[cfg_attr(
        all(unix, not(any(target_os = "linux", target_os = "macos"))),
        arg(help = "ネットワークFSの自動判定には未対応 (リンクは辿らない)")
    )]
    pub local_only: bool,

    /// ファイルシステム境界を越えない (-x)
    #[arg(short = 'x', long)]
    pub one_file_system: bool,

    /// 除外パターン (ファイル名に対する glob, * と ? のみ)
    #[arg(short = 'e', long)]
    pub exclude: Vec<String>,

    /// 隠しファイル・システムファイルを走査・集計から除外する (既定: 含める)
    #[arg(long)]
    pub exclude_hidden: bool,

    #[arg(long)]
    #[cfg_attr(
        windows,
        arg(help = "クラウド プレースホルダ (OneDrive 等) を集計対象から除外")
    )]
    #[cfg_attr(not(windows), arg(hide = true))]
    pub skip_cloud_placeholders: bool,

    /// 合計に使うサイズの種類 (auto は自動)
    #[arg(
        long,
        value_enum,
        default_value_t = MetricOpt::Auto,
        requires_if("shared-once", "shared_blocks")
    )]
    pub metric: MetricOpt,

    /// クローン / reflink の共有ブロックを1回だけ計上する (実験的)
    #[arg(long)]
    pub shared_blocks: bool,

    /// 出力形式 (指定時はヘッドレス)
    #[arg(short = 'f', long, value_enum)]
    pub format: Option<OutputFormatArg>,

    /// 出力先 (省略時は標準出力。`-` も標準出力)
    #[arg(short = 'o', long)]
    pub output: Option<PathBuf>,

    /// ツリー/Markdown/HTML の深さ (ルート = 0)
    #[arg(short = 'd', long)]
    pub depth: Option<usize>,

    /// ソート指定 (size|name|count|mtime[:asc|desc])
    #[arg(short = 's', long)]
    pub sort: Option<String>,

    /// 単位の基準 (iec: 1024基準 / si: 1000基準)
    #[arg(short = 'u', long, value_enum, default_value_t = UnitSystemArg::Iec)]
    pub units: UnitSystemArg,

    /// 表示単位 (auto は自動)
    #[arg(short = 'U', long, value_enum, default_value_t = UnitArg::Auto)]
    pub unit: UnitArg,

    /// ツリーの罫線を ASCII にする
    #[arg(short = 'a', long)]
    pub ascii: bool,

    #[arg(short = 'C', long, value_enum, default_value_t = ColorArg::Auto)]
    #[cfg_attr(
        windows,
        arg(help = "色付け (auto は Windows Terminal など色対応端末のときのみ)")
    )]
    #[cfg_attr(not(windows), arg(help = "色付け (auto は端末出力時のみ)"))]
    pub color: ColorArg,

    /// JSON レポートの出力先 (--format json の別名)
    #[arg(short = 'J', long)]
    pub json: Option<PathBuf>,

    /// CSV レポートの出力先 (--format csv の別名)
    #[arg(short = 'c', long)]
    pub csv: Option<PathBuf>,

    /// 上位 N 件 (0 で無制限)。report/tree/flat の件数に使用
    #[arg(short = 't', long)]
    pub top: Option<usize>,

    /// TUI を使わず結果を標準出力する (既定: report)
    #[arg(short = 'n', long)]
    pub no_tui: bool,

    /// 走査を一時停止状態で開始 (TUI 専用。画面なし出力では警告付きで無視)
    #[arg(long)]
    pub pause_on_start: bool,

    /// 表示言語 (既定: 環境変数と OS 情報から決定し、決まらない場合は英語)
    #[arg(long, value_enum)]
    pub lang: Option<LangArg>,

    /// 設定ファイルから既定値を読み込む (省略時は OS のユーザー設定パス)
    #[arg(long, value_name = "FILE", conflicts_with = "no_config")]
    pub config: Option<PathBuf>,

    /// 設定ファイルを読み込まない
    #[arg(long)]
    pub no_config: bool,

    /// TUI で選択項目の削除を許可する (確認付きの完全削除。既定は無効)
    #[arg(long)]
    pub allow_delete: bool,

    /// TUI でネットワーク上の通常ファイル / 空フォルダ削除を許可する
    /// (--allow-delete が必要。読み取り専用属性が観測できない場合は
    /// サーバーの権限に従う)
    #[arg(long, requires = "allow_delete")]
    #[cfg_attr(not(windows), arg(hide = true))]
    pub allow_network_delete: bool,

    /// TUI で非空フォルダの再帰削除を許可する (--allow-delete が必要)
    ///
    /// OS 標準の再帰削除を使う。Unix ではマウント先の内容も削除され得る。
    /// 確認画面で危険性を表示する。既定は無効。
    #[arg(long, requires = "allow_delete")]
    pub allow_recursive_delete: bool,
}

/// Locale に応じたヘルプを持つ `Command` を構築する (A-07 A案 / A-07a)。
///
/// - 日本語は derive の doc comment が正本のため、`Locale::Ja` は `Cli::command()`
///   をそのまま使う (既存のヘルプを変更しない)。
/// - 英語は clap の標準整形 (見出し `Usage:` / `Options:` などは英語のまま) を維持し、
///   `about` / `after_help` / 各 arg の help / ValueEnum の選択肢説明だけを差し替える。
/// - `help` / `version` 自体の説明は clap 既定の英語なので差し替えない。
pub fn command_for(locale: Locale) -> Command {
    match locale {
        Locale::Ja => Cli::command(),
        Locale::En => english_command(),
    }
}

fn english_command() -> Command {
    let mut cmd = Cli::command()
        .about(env!("CARGO_PKG_DESCRIPTION"))
        .after_help(en_after_help());

    let ids: Vec<String> = cmd
        .get_arguments()
        .map(|arg| arg.get_id().as_str().to_owned())
        .collect();
    for id in ids {
        if let Some(help) = en_arg_help(&id) {
            cmd = cmd.mut_arg(&id, |arg| arg.help(help).long_help(help));
        }
    }

    cmd = cmd
        .mut_arg("load", localized_enum::<LoadPreset>(en_load_value))
        .mut_arg("profile", localized_enum::<ProfileOpt>(en_profile_value))
        .mut_arg(
            "io_priority",
            localized_enum::<IoPriority>(en_io_priority_value),
        )
        .mut_arg("metric", localized_enum::<MetricOpt>(en_metric_value))
        .mut_arg("format", localized_enum::<OutputFormatArg>(en_format_value))
        .mut_arg("units", localized_enum::<UnitSystemArg>(en_units_value));
    cmd
}

/// ValueEnum の選択肢説明を差し替えるための value parser ラッパ。
///
/// 選択肢の値と解析結果は変わらず、`--help` に表示する説明だけを差し替える。
/// derive は `EnumValueParser` を生成するため、同じ型の parser で包む。
#[derive(Clone)]
struct LocalizedValues<P: TypedValueParser> {
    inner: P,
    table: fn(&str) -> Option<&'static str>,
}

impl<P: TypedValueParser> TypedValueParser for LocalizedValues<P> {
    type Value = P::Value;

    fn parse_ref(
        &self,
        cmd: &Command,
        arg: Option<&Arg>,
        value: &std::ffi::OsStr,
    ) -> Result<Self::Value, clap::Error> {
        self.inner.parse_ref(cmd, arg, value)
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        self.inner.possible_values().map(|values| {
            Box::new(values.map(move |value| {
                let name = value.get_name().to_owned();
                match (self.table)(&name) {
                    Some(help) => value.help(help),
                    None => value,
                }
            })) as Box<dyn Iterator<Item = PossibleValue>>
        })
    }
}

/// `ValueEnum` の選択肢説明を差し替える arg への変換。
fn localized_enum<T: ValueEnum + Send + Sync + 'static>(
    table: fn(&str) -> Option<&'static str>,
) -> impl FnOnce(Arg) -> Arg {
    move |arg: Arg| {
        arg.value_parser(LocalizedValues {
            inner: EnumValueParser::<T>::new(),
            table,
        })
    }
}

/// 英語ヘルプの引数説明。arg id をキーにする。
///
/// OS 固有の説明は `cfg!` で選択する (全プラットフォームでコンパイルされるが、
/// 文字列定数のみ)。日本語 (derive の doc comment) は変更しない。
fn en_arg_help(id: &str) -> Option<&'static str> {
    match id {
        "path" => Some("Target directory (defaults to the current directory)"),
        "load" => Some("Load preset"),
        "profile" => Some(en_profile_help()),
        "threads" => Some("Number of scan worker threads (default: follows the preset)"),
        "nice" => Some("Apply a nice value (0-19)"),
        "io_priority" => Some(en_io_priority_help()),
        "max_entries_per_sec" => Some(
            "Maximum number of entries examined per second (total of all workers, minimum 50)",
        ),
        "max_nodes" => Some("Maximum number of nodes kept (excess entries are truncated)"),
        "min_size" => Some("Do not count files smaller than this (e.g. 10M)"),
        "max_depth" => Some("Do not descend deeper than this level (root = 0)"),
        "follow_links" => Some(en_follow_links_help()),
        "local_only" => Some(en_local_only_help()),
        "one_file_system" => Some("Do not cross filesystem boundaries (-x)"),
        "exclude" => Some("Exclude patterns (globs against file names, only * and ?)"),
        "exclude_hidden" => {
            Some("Exclude hidden and system files from the scan (default: included)")
        }
        "skip_cloud_placeholders" => {
            Some("Exclude cloud placeholders (OneDrive etc.) from aggregation")
        }
        "metric" => Some("Which size type to total (auto = automatic)"),
        "shared_blocks" => Some(
            "Count clone/reflink shared blocks once (experimental; Linux Btrfs single-device only for now)",
        ),
        "format" => Some("Output format (headless when specified)"),
        "output" => Some("Output destination (defaults to stdout; `-` is also stdout)"),
        "depth" => Some("Depth for tree/Markdown/HTML (root = 0)"),
        "sort" => Some("Sort spec (size|name|count|mtime[:asc|desc])"),
        "units" => Some("Unit base (iec: 1024 / si: 1000)"),
        "unit" => Some("Display unit (auto = automatic)"),
        "ascii" => Some("Use ASCII characters for tree borders"),
        "color" => Some(en_color_help()),
        "json" => Some("Output destination for the JSON report (alias for --format json)"),
        "csv" => Some("Output destination for the CSV report (alias for --format csv)"),
        "top" => Some("Top N entries (0 = unlimited). Used by the entry counts of report/tree/flat"),
        "no_tui" => Some("Print results to stdout without the TUI (default: report)"),
        "pause_on_start" => Some("Start the scan paused (TUI only; ignored with a warning in headless output)"),
        // 安全情報は翻訳で弱めない。「TUI 専用」「空ディレクトリのみ」を必ず含める。
        "allow_delete" => Some(
            "Allow deleting selected items in the TUI only (confirmed, permanent deletion; empty directories only; disabled by default)",
        ),
        "allow_network_delete" => Some(
            "Allow normal-file / empty-directory deletion on network shares in the TUI only (requires --allow-delete; if read-only attributes are not observable, server permissions apply)",
        ),
        "allow_recursive_delete" => Some(
            "Allow recursive deletion of non-empty folders in the TUI only (requires --allow-delete; OS-standard recursive delete; dangerous)",
        ),
        "lang" => Some("Display language"),
        "config" => Some(
            "Load defaults from a configuration file (default: the OS user config path)",
        ),
        "no_config" => Some("Do not load any configuration file"),
        // `help` / `version` は clap 既定の英語なので差し替えない。
        _ => None,
    }
}

fn en_profile_help() -> &'static str {
    if cfg!(windows) {
        "Profile (auto detects UNC / network drives)"
    } else if cfg!(target_os = "macos") {
        "Profile (auto is a normal local disk; use network for network drives)"
    } else {
        "Profile (auto is a normal local disk; use network for NFS/SMB etc.)"
    }
}

fn en_io_priority_help() -> &'static str {
    if cfg!(windows) {
        "I/O priority (lowers process priority and enables EcoQoS)"
    } else if cfg!(target_os = "macos") {
        "I/O priority (not supported on macOS; only nice is applied)"
    } else if cfg!(target_os = "linux") {
        "I/O priority (Linux: ioprio; a warning is shown on unsupported architectures)"
    } else {
        "I/O priority (not supported on this platform)"
    }
}

fn en_follow_links_help() -> &'static str {
    if cfg!(windows) {
        "Follow symbolic links / junctions (with loop detection; same volume only; not followed with -x / local-only)"
    } else if cfg!(target_os = "macos") {
        "Follow symbolic links (with loop detection; not followed with -x / local-only)"
    } else {
        "Follow symbolic links (with loop detection; another filesystem is crossed only with -x / local-only)"
    }
}

fn en_local_only_help() -> &'static str {
    if cfg!(windows) {
        "Do not scan UNC / network drives / other volumes, and do not follow links"
    } else if cfg!(target_os = "macos") {
        "Do not scan network mounts (NFS/SMB/WebDAV etc.), and do not follow links"
    } else {
        "Do not scan network filesystems (NFS/SMB/FUSE/9p etc.), and do not follow links"
    }
}

fn en_color_help() -> &'static str {
    if cfg!(windows) {
        "Coloring (auto only when the terminal supports color, such as Windows Terminal)"
    } else {
        "Coloring (auto only when writing to a terminal)"
    }
}

fn en_after_help() -> &'static str {
    if cfg!(windows) {
        r#"Examples:
  dskr C:\Users                              # Explore with the TUI
  dskr \\server\share --profile network      # UNC path
  dskr \\?\UNC\server\share\data             # Extended-length path
  dskr C:\Users --allow-delete               # Also enable deletion in the TUI
  dskr C:\Users --no-tui                     # Summary report
  dskr C:\Users --format html --output report.html
"#
    } else if cfg!(target_os = "macos") {
        r#"Examples:
  dskr ~/Library                             # Explore with the TUI
  dskr /Volumes/nas --profile network --load low
  dskr ~/Library --format tree --depth 2
  dskr ~/Library --format html --output report.html
  dskr /var --no-tui --json out.json --csv out.csv
  dskr ~/Library --allow-delete
"#
    } else {
        r#"Examples:
  dskr /var                                  # Explore with the TUI
  dskr /mnt/nas --profile network --load low
  dskr /var --format tree --depth 2
  dskr /var --format html --output report.html
  dskr /var --no-tui --json out.json --csv out.csv
  dskr /var --allow-delete
"#
    }
}

fn en_load_value(name: &str) -> Option<&'static str> {
    match name {
        "low" => Some(
            "Low load even when running in the background (threads = CPU/4, max 8; lower priority; rate limit for network only)",
        ),
        "normal" => Some("Normal (local: logical CPUs, network: 8-32 threads)"),
        "max" => Some("Maximum (twice the normal threads; for SSD/NVMe and network)"),
        _ => None,
    }
}

fn en_profile_value(name: &str) -> Option<&'static str> {
    match name {
        "auto" => Some("Automatic (Windows: UNC / network drives. Unix: normal local)"),
        "local" => Some("Treat as local"),
        "network" => Some("Force settings for network (Unix NFS/SMB etc.)"),
        _ => None,
    }
}

fn en_io_priority_value(name: &str) -> Option<&'static str> {
    match name {
        "idle" => Some("Lowest I/O priority"),
        "low" => Some("Low I/O priority"),
        "normal" => Some("Default (OS default)"),
        _ => None,
    }
}

fn en_metric_value(name: &str) -> Option<&'static str> {
    match name {
        "auto" => Some("Automatic: allocated on disk for local, apparent size for network"),
        "allocated" => Some("Disk usage"),
        "logical" => Some("Apparent size"),
        "shared-once" => Some("Shared blocks counted once (requires --shared-blocks)"),
        _ => None,
    }
}

fn en_format_value(name: &str) -> Option<&'static str> {
    match name {
        "report" => Some("Summary report (default when not using the screen)"),
        "tree" => Some("Folder structure"),
        "flat" => Some("du-style flat list"),
        "markdown" => Some("Markdown report"),
        "html" => Some("Single-file HTML report"),
        _ => None,
    }
}

fn en_units_value(name: &str) -> Option<&'static str> {
    match name {
        "iec" => Some("1024 base (KiB/MiB/GiB)"),
        "si" => Some("1000 base (KB/MB/GB)"),
        _ => None,
    }
}

/// `locale` に応じたヘルプでプロセス引数を解析する。
///
/// - `--help` / `--version` は `DisplayHelp` / `DisplayVersion` の `Error` として返る。
///   呼び出し側は必要な処理 (pre-scan の警告出力など) を行ってから `Error::exit()` する。
/// - parse error も `Error` として返る。`Error::exit()` が stdout / stderr と
///   終了コード (0 / 2) を処理する。
/// - 通常の引数解釈の唯一の正は clap であり、pre-scan は表示言語を決めるだけである。
pub fn try_parse_with(locale: Locale) -> Result<Cli, clap::Error> {
    let (cli, _matches) = try_parse_with_matches(locale)?;
    Ok(cli)
}

/// 設定ファイル適用で CLI 明示の有無を判定するため `ArgMatches` も返す。
pub fn try_parse_with_matches(locale: Locale) -> Result<(Cli, clap::ArgMatches), clap::Error> {
    let mut cmd = command_for(locale);
    let matches = cmd.try_get_matches_from_mut(std::env::args_os())?;
    let cli = Cli::from_arg_matches(&matches)?;
    Ok((cli, matches))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locale::{self, Locale};
    use clap::CommandFactory;

    fn help() -> String {
        Cli::command().render_long_help().to_string()
    }

    fn help_for(locale: Locale) -> String {
        command_for(locale).render_long_help().to_string()
    }

    /// 日本語 (ひらがな / カタカナ / CJK 漢字 / 全角記号・英数字) が含まれるか。
    fn has_japanese(text: &str) -> bool {
        text.chars().any(|c| {
            matches!(c as u32,
                0x3040..=0x30FF | 0x31F0..=0x31FF | 0x4E00..=0x9FFF | 0xFF01..=0xFF60
            )
        })
    }

    #[test]
    fn english_help_has_no_japanese_text() {
        let help = help_for(Locale::En);
        assert!(!has_japanese(&help), "{help}");
        assert!(help.contains("Usage:"), "{help}");
        assert!(help.contains("Display language"), "{help}");
        assert!(help.contains("Load preset"), "{help}");
    }

    #[test]
    fn english_help_documents_delete_safety() {
        let help = help_for(Locale::En);
        assert!(help.contains("empty directories only"), "{help}");
        assert!(help.contains("TUI only"), "{help}");
        assert!(help.contains("recursive"), "{help}");
        assert!(help.contains("dangerous"), "{help}");
        #[cfg(windows)]
        {
            assert!(help.contains("--allow-network-delete"), "{help}");
            assert!(help.contains("observable"), "{help}");
        }
    }

    #[test]
    fn english_help_translates_possible_values() {
        let help = help_for(Locale::En);
        assert!(
            help.contains("Low load even when running in the background"),
            "{help}"
        );
        assert!(help.contains("Disk usage"), "{help}");
        assert!(help.contains("Single-file HTML report"), "{help}");
        assert!(!has_japanese(&help), "{help}");
    }

    #[test]
    fn english_help_matches_platform() {
        let help = help_for(Locale::En);
        #[cfg(windows)]
        {
            assert!(help.contains(r"\\server\share"), "{help}");
            assert!(help.contains("EcoQoS"), "{help}");
            assert!(help.contains("OneDrive"), "{help}");
            assert!(!help.contains("--nice"), "{help}");
        }
        #[cfg(target_os = "macos")]
        {
            assert!(help.contains("~/Library"), "{help}");
            assert!(help.contains("network mounts"), "{help}");
            assert!(help.contains("not supported on macOS"), "{help}");
            assert!(help.contains("--nice"), "{help}");
            assert!(!help.contains("OneDrive"), "{help}");
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            assert!(help.contains("/mnt/nas"), "{help}");
            assert!(help.contains("ioprio"), "{help}");
            assert!(help.contains("nice"), "{help}");
            assert!(!help.contains("OneDrive"), "{help}");
        }
    }

    #[test]
    fn japanese_help_stays_as_derived_help() {
        // 日本語は derive の doc comment が正本。差し替えないことを固定する。
        let ja = help_for(Locale::Ja);
        assert_eq!(ja, help());
        assert!(ja.contains("表示言語"), "{ja}");
        assert!(has_japanese(&ja));
    }

    #[test]
    fn lang_values_are_en_and_ja() {
        let mut cmd = command_for(Locale::Ja);
        cmd.build();
        let lang = cmd
            .get_arguments()
            .find(|arg| arg.get_id() == "lang")
            .expect("--lang を定義している");
        let values: Vec<String> = lang
            .get_value_parser()
            .possible_values()
            .expect("ValueEnum の選択肢を持つ")
            .map(|value| value.get_name().to_owned())
            .collect();
        assert_eq!(values, vec!["en", "ja"]);
    }

    #[test]
    fn lang_arg_converts_to_locale() {
        assert_eq!(Locale::from(LangArg::Ja), Locale::Ja);
        assert_eq!(Locale::from(LangArg::En), Locale::En);
        assert_eq!(locale::DEFAULT_LOCALE, Locale::En);
    }

    #[test]
    fn help_matches_platform() {
        let help = help();
        #[cfg(windows)]
        {
            assert!(help.contains(r"\\server\share"), "{help}");
            assert!(help.contains("EcoQoS"), "{help}");
            assert!(help.contains("OneDrive"), "{help}");
            assert!(!help.contains("--nice"), "{help}");
            assert!(!help.contains("ioprio"), "{help}");
            assert!(!help.contains("macOS は未対応"), "{help}");
        }
        #[cfg(target_os = "macos")]
        {
            assert!(help.contains("~/Library"), "{help}");
            assert!(help.contains("/Volumes"), "{help}");
            assert!(help.contains("macOS は未対応"), "{help}");
            assert!(help.contains("--nice"), "{help}");
            assert!(!help.contains("--skip-cloud-placeholders"), "{help}");
            assert!(!help.contains("OneDrive"), "{help}");
            assert!(!help.contains("EcoQoS"), "{help}");
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            assert!(help.contains("/mnt/nas"), "{help}");
            assert!(help.contains("ioprio"), "{help}");
            assert!(help.contains("--nice"), "{help}");
            assert!(!help.contains("--skip-cloud-placeholders"), "{help}");
            assert!(!help.contains("OneDrive"), "{help}");
            assert!(!help.contains("EcoQoS"), "{help}");
        }
    }

    #[test]
    fn load_preset_threads() {
        // (cpus, network, preset) -> threads
        let cases = [
            (2, false, LoadPreset::Low, 1),
            (2, false, LoadPreset::Normal, 2),
            (2, false, LoadPreset::Max, 4),
            (4, false, LoadPreset::Low, 1),
            (4, false, LoadPreset::Normal, 4),
            (4, false, LoadPreset::Max, 8),
            (8, false, LoadPreset::Low, 2),
            (8, false, LoadPreset::Normal, 8),
            (8, false, LoadPreset::Max, 16),
            (16, false, LoadPreset::Low, 4),
            (16, false, LoadPreset::Normal, 16),
            (16, false, LoadPreset::Max, 32),
            (64, false, LoadPreset::Low, 8),
            (64, false, LoadPreset::Normal, 64),
            (64, false, LoadPreset::Max, 64),
            (2, true, LoadPreset::Low, 2),
            (2, true, LoadPreset::Normal, 8),
            (2, true, LoadPreset::Max, 16),
            (4, true, LoadPreset::Low, 4),
            (4, true, LoadPreset::Normal, 16),
            (4, true, LoadPreset::Max, 32),
            (8, true, LoadPreset::Low, 8),
            (8, true, LoadPreset::Normal, 32),
            (8, true, LoadPreset::Max, 64),
            (16, true, LoadPreset::Low, 8),
            (16, true, LoadPreset::Normal, 32),
            (16, true, LoadPreset::Max, 64),
            (64, true, LoadPreset::Low, 8),
            (64, true, LoadPreset::Normal, 32),
            (64, true, LoadPreset::Max, 64),
        ];
        for (cpus, network, load, threads) in cases {
            let got = LoadValues::resolve(load, network, cpus).threads;
            assert_eq!(
                got, threads,
                "cpus={cpus}, network={network}, load={load:?}"
            );
        }
    }

    #[test]
    fn load_preset_rate_and_priority() {
        let local_low = LoadValues::resolve(LoadPreset::Low, false, 8);
        assert_eq!(local_low.rate, 0);
        assert_eq!(local_low.nice, Some(10));
        assert_eq!(local_low.io, Some(IoPriority::Idle));

        let net_low = LoadValues::resolve(LoadPreset::Low, true, 8);
        assert_eq!(net_low.rate, 2_000);

        for load in [LoadPreset::Normal, LoadPreset::Max] {
            let v = LoadValues::resolve(load, false, 8);
            assert_eq!(v.rate, 0);
            assert_eq!(v.nice, None);
            assert_eq!(v.io, None);
        }
    }

    #[test]
    fn short_flags_parse() {
        let cli = Cli::try_parse_from([
            "dskr",
            ".",
            "-l",
            "low",
            "-p",
            "network",
            "-j",
            "4",
            "-m",
            "10M",
            "-D",
            "3",
            "-L",
            "-x",
            "-e",
            "*.tmp",
            "--exclude-hidden",
            "-f",
            "tree",
            "-o",
            "out.txt",
            "-d",
            "2",
            "-s",
            "name:asc",
            "-u",
            "si",
            "-U",
            "mib",
            "-a",
            "-C",
            "never",
            "-J",
            "out.json",
            "-c",
            "out.csv",
            "-t",
            "50",
            "-n",
        ])
        .unwrap();

        assert_eq!(cli.load, LoadPreset::Low);
        assert_eq!(cli.profile, ProfileOpt::Network);
        assert_eq!(cli.threads, Some(4));
        assert_eq!(cli.min_size.as_deref(), Some("10M"));
        assert_eq!(cli.max_depth, Some(3));
        assert!(cli.follow_links);
        assert!(cli.one_file_system);
        assert_eq!(cli.exclude, vec!["*.tmp"]);
        assert!(cli.exclude_hidden);
        assert_eq!(cli.format, Some(OutputFormatArg::Tree));
        assert_eq!(cli.output.as_deref(), Some(std::path::Path::new("out.txt")));
        assert_eq!(cli.depth, Some(2));
        assert_eq!(cli.sort.as_deref(), Some("name:asc"));
        assert_eq!(cli.units, UnitSystemArg::Si);
        assert_eq!(cli.unit, UnitArg::Mib);
        assert!(cli.ascii);
        assert_eq!(cli.color, ColorArg::Never);
        assert_eq!(cli.json.as_deref(), Some(std::path::Path::new("out.json")));
        assert_eq!(cli.csv.as_deref(), Some(std::path::Path::new("out.csv")));
        assert_eq!(cli.top, Some(50));
        assert!(cli.no_tui);
    }

    #[test]
    fn removed_hidden_flag_is_rejected() {
        // 隠しファイルは既定で含めるため、旧オプションは受け付けない。
        assert!(Cli::try_parse_from(["dskr", ".", "--hidden"]).is_err());
        assert!(Cli::try_parse_from(["dskr", ".", "-H"]).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn hidden_nice_still_parses() {
        let cli = Cli::try_parse_from(["dskr", ".", "--nice", "5"]).unwrap();
        assert_eq!(cli.nice, Some(5));
    }

    #[cfg(not(windows))]
    #[test]
    fn hidden_cloud_placeholder_still_parses() {
        let cli = Cli::try_parse_from(["dskr", ".", "--skip-cloud-placeholders"]).unwrap();
        assert!(cli.skip_cloud_placeholders);
    }

    #[test]
    fn recursive_delete_requires_allow_delete() {
        assert!(Cli::try_parse_from(["dskr", ".", "--allow-recursive-delete"]).is_err());
        let cli = Cli::try_parse_from(["dskr", ".", "--allow-delete", "--allow-recursive-delete"])
            .unwrap();
        assert!(cli.allow_delete);
        assert!(cli.allow_recursive_delete);
    }

    #[test]
    fn network_delete_requires_allow_delete() {
        assert!(Cli::try_parse_from(["dskr", ".", "--allow-network-delete"]).is_err());
        let cli =
            Cli::try_parse_from(["dskr", ".", "--allow-delete", "--allow-network-delete"]).unwrap();
        assert!(cli.allow_delete);
        assert!(cli.allow_network_delete);
    }
}
