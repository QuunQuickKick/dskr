//! 並列スキャンエンジン。カスタムワーカープールにより、一時停止・キャンセル、
//! レート制限 (エントリ/stat 処理数ベース) を確実に制御する。

#[cfg(unix)]
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "linux", windows))]
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crossbeam_channel::{unbounded, Sender};

#[cfg(windows)]
use super::dir_reader::NativeEntry;
use super::dir_reader::{DirReader, EntryKind};
use super::meta::EntryMetadata;
#[cfg(unix)]
use super::meta::UnixMeta;
use super::node::{FileId, Node, Tree};
use super::platform;
#[cfg(target_os = "linux")]
use super::shared::linux;
#[cfg(windows)]
use super::shared::windows;
#[cfg(target_os = "linux")]
use super::shared::AddressSpaceComparability;
use super::shared::{
    build_owner_key, compute_namespace, PhysicalNamespace, SharedBlockLimits, SharedBlockStatus,
    SharedBlockSummary, SharedCapability, SharedFileInput, SharedRange,
};
use crate::oserror::OsError;
use crate::path;

pub const MAX_RECORDED_ERRORS: usize = 1000;
/// ディレクトリタスクキューは無限だが、キューに溜まるのはディレクトリのみ
/// (ファイルはバッチで直接ツリーへ追加する)。メモリ上限の目安は max_nodes。
pub const MAX_NODES_DEFAULT: u64 = 5_000_000;

/// 1 ディレクトリ分のバッチをツリーへ登録する上限。
///
/// 上限未満のディレクトリは従来どおり 1 回だけ登録される (順序も不変)。
/// 上限を超える巨大ディレクトリだけが走査の途中で flush されるため、
/// ピーク RSS と Tree Mutex の保持時間が有界になる。
#[cfg(not(test))]
const BATCH_FLUSH_LIMIT: usize = 4096;
/// 単体テストでは小さい値で途中 flush を再現する。
#[cfg(test)]
const BATCH_FLUSH_LIMIT: usize = 64;

/// TUI 用の「現在のディレクトリ」表示を更新する間隔 (ディレクトリ数)。
const CURRENT_DIR_UPDATE_INTERVAL: u64 = 64;

/// ワーカー局所の進捗を共有カウンタへ反映するエントリ数。
/// 進捗表示の遅延を抑えつつ、全ワーカーが同じキャッシュラインを更新する
/// 頻度を抑える。
const PROGRESS_FLUSH_ENTRIES: u64 = 16;

/// 計測用のカウンタ (`feature = "probe"` のときだけ有効)。
///
/// `DSKR_PROBE=1` と `--features probe` を併用したときだけ、走査の最後に
/// 1 行のサマリを stderr へ出します。通常ビルドには含まれません。
#[cfg(feature = "probe")]
mod probe {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    const MAX_WORKERS: usize = 64;

    static ENABLED: OnceLock<bool> = OnceLock::new();

    static TREE_LOCK_NS: AtomicU64 = AtomicU64::new(0);
    static TREE_LOCK_MAX_NS: AtomicU64 = AtomicU64::new(0);
    static TREE_LOCK_COUNT: AtomicU64 = AtomicU64::new(0);
    static BATCH_MAX: AtomicU64 = AtomicU64::new(0);
    static PENDING_MAX: AtomicU64 = AtomicU64::new(0);
    static META_COUNT: AtomicU64 = AtomicU64::new(0);
    static META_NS: AtomicU64 = AtomicU64::new(0);
    static DIR_OPEN_COUNT: AtomicU64 = AtomicU64::new(0);
    static DIR_OPEN_NS: AtomicU64 = AtomicU64::new(0);
    static DIR_OPEN_MAX_NS: AtomicU64 = AtomicU64::new(0);
    static READDIR_CALLS: AtomicU64 = AtomicU64::new(0);
    static READDIR_NS: AtomicU64 = AtomicU64::new(0);
    static FINALIZE_NS: AtomicU64 = AtomicU64::new(0);
    static AGGREGATE_NS: AtomicU64 = AtomicU64::new(0);
    static WORKER_ENTRIES: [AtomicU64; MAX_WORKERS] = [const { AtomicU64::new(0) }; MAX_WORKERS];

    thread_local! {
        static LOCAL_OPEN_COUNT: Cell<u64> = const { Cell::new(0) };
        static LOCAL_OPEN_NS: Cell<u64> = const { Cell::new(0) };
        static LOCAL_OPEN_MAX_NS: Cell<u64> = const { Cell::new(0) };
        static LOCAL_READDIR_CALLS: Cell<u64> = const { Cell::new(0) };
        static LOCAL_READDIR_NS: Cell<u64> = const { Cell::new(0) };
        static LOCAL_META_NS: Cell<u64> = const { Cell::new(0) };
    }

    pub fn enabled() -> bool {
        *ENABLED.get_or_init(|| std::env::var_os("DSKR_PROBE").is_some())
    }

    /// 計測が有効なときだけ開始時刻を返す。
    pub fn start() -> Option<Instant> {
        enabled().then(Instant::now)
    }

    fn add(counter: &AtomicU64, value: u64) {
        counter.fetch_add(value, Ordering::Relaxed);
    }

    fn max(counter: &AtomicU64, value: u64) {
        let mut current = counter.load(Ordering::Relaxed);
        while value > current {
            match counter.compare_exchange_weak(
                current,
                value,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual,
            }
        }
    }

    pub fn reset() {
        for counter in [
            &TREE_LOCK_NS,
            &TREE_LOCK_MAX_NS,
            &TREE_LOCK_COUNT,
            &BATCH_MAX,
            &PENDING_MAX,
            &META_COUNT,
            &META_NS,
            &DIR_OPEN_COUNT,
            &DIR_OPEN_NS,
            &DIR_OPEN_MAX_NS,
            &READDIR_CALLS,
            &READDIR_NS,
            &FINALIZE_NS,
            &AGGREGATE_NS,
        ] {
            counter.store(0, Ordering::Relaxed);
        }
        for counter in &WORKER_ENTRIES {
            counter.store(0, Ordering::Relaxed);
        }
    }

    pub fn tree_lock(elapsed: Duration) {
        if !enabled() {
            return;
        }
        let ns = elapsed.as_nanos() as u64;
        add(&TREE_LOCK_COUNT, 1);
        add(&TREE_LOCK_NS, ns);
        max(&TREE_LOCK_MAX_NS, ns);
    }

    pub fn batch(len: usize) {
        if enabled() {
            max(&BATCH_MAX, len as u64);
        }
    }

    pub fn pending(value: u64) {
        if enabled() {
            max(&PENDING_MAX, value);
        }
    }

    pub fn meta_call() {
        if enabled() {
            add(&META_COUNT, 1);
        }
    }

    /// ディレクトリ reader の open 時間を記録する。
    pub fn dir_open(start: Option<Instant>) {
        let Some(start) = start else {
            return;
        };
        let ns = start.elapsed().as_nanos() as u64;
        LOCAL_OPEN_COUNT.with(|c| c.set(c.get() + 1));
        LOCAL_OPEN_NS.with(|c| c.set(c.get() + ns));
        LOCAL_OPEN_MAX_NS.with(|c| c.set(c.get().max(ns)));
    }

    /// 1 回の `readdir` 呼び出し (エントリ取得または終端) を記録する。
    pub fn readdir(start: Option<Instant>) {
        let Some(start) = start else {
            return;
        };
        let ns = start.elapsed().as_nanos() as u64;
        LOCAL_READDIR_CALLS.with(|c| c.set(c.get() + 1));
        LOCAL_READDIR_NS.with(|c| c.set(c.get() + ns));
    }

    /// エントリのメタデータ取得 / ファイルサイズ情報取得の時間を記録する。
    pub fn meta(start: Option<Instant>) {
        let Some(start) = start else {
            return;
        };
        let ns = start.elapsed().as_nanos() as u64;
        LOCAL_META_NS.with(|c| c.set(c.get() + ns));
    }

    /// ワーカーのスレッドローカル集計を走査終了時にまとめる。
    pub fn flush_worker() {
        if !enabled() {
            return;
        }
        let open_count = LOCAL_OPEN_COUNT.with(|c| c.replace(0));
        let open_ns = LOCAL_OPEN_NS.with(|c| c.replace(0));
        let open_max_ns = LOCAL_OPEN_MAX_NS.with(|c| c.replace(0));
        let readdir_calls = LOCAL_READDIR_CALLS.with(|c| c.replace(0));
        let readdir_ns = LOCAL_READDIR_NS.with(|c| c.replace(0));
        let meta_ns = LOCAL_META_NS.with(|c| c.replace(0));
        add(&DIR_OPEN_COUNT, open_count);
        add(&DIR_OPEN_NS, open_ns);
        max(&DIR_OPEN_MAX_NS, open_max_ns);
        add(&READDIR_CALLS, readdir_calls);
        add(&READDIR_NS, readdir_ns);
        add(&META_NS, meta_ns);
    }

    pub fn finalize(elapsed: Duration) {
        if enabled() {
            add(&FINALIZE_NS, elapsed.as_nanos() as u64);
        }
    }

    pub fn aggregate(elapsed: Duration) {
        if enabled() {
            add(&AGGREGATE_NS, elapsed.as_nanos() as u64);
        }
    }

    pub fn worker_entry(id: usize) {
        if enabled() {
            add(&WORKER_ENTRIES[id % MAX_WORKERS], 1);
        }
    }

    pub fn summary(nodes: usize, elapsed: Duration, threads: usize) {
        if !enabled() {
            return;
        }
        let count = TREE_LOCK_COUNT.load(Ordering::Relaxed);
        let total = TREE_LOCK_NS.load(Ordering::Relaxed);
        let avg_us = total.checked_div(count).unwrap_or(0) / 1_000;
        let max_us = TREE_LOCK_MAX_NS.load(Ordering::Relaxed) / 1_000;
        let workers: Vec<String> = (0..threads.min(MAX_WORKERS))
            .map(|i| WORKER_ENTRIES[i].load(Ordering::Relaxed).to_string())
            .collect();
        eprintln!(
            "probe: wall={}ms nodes={} tree_lock={{count={}, avg_us={}, max_us={}}} batch_max={} pending_max={} meta={} dir_open={{count={}, us={}, max_us={}}} readdir={{calls={}, us={}}} meta_us={} finalize_us={} aggregate_us={} workers=[{}]",
            elapsed.as_millis(),
            nodes,
            count,
            avg_us,
            max_us,
            BATCH_MAX.load(Ordering::Relaxed),
            PENDING_MAX.load(Ordering::Relaxed),
            META_COUNT.load(Ordering::Relaxed),
            DIR_OPEN_COUNT.load(Ordering::Relaxed),
            DIR_OPEN_NS.load(Ordering::Relaxed) / 1_000,
            DIR_OPEN_MAX_NS.load(Ordering::Relaxed) / 1_000,
            READDIR_CALLS.load(Ordering::Relaxed),
            READDIR_NS.load(Ordering::Relaxed) / 1_000,
            META_NS.load(Ordering::Relaxed) / 1_000,
            FINALIZE_NS.load(Ordering::Relaxed) / 1_000,
            AGGREGATE_NS.load(Ordering::Relaxed) / 1_000,
            workers.join(","),
        );
    }
}

/// ロック取得。poison されていても中身を取り出して継続する
/// (ワーカーのパニックで全体が連鎖停止しないように)。
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// ツリーのロックを取得する。`probe` 有効時だけ待ち時間を記録する。
fn lock_tree(sh: &Shared) -> MutexGuard<'_, Tree> {
    #[cfg(feature = "probe")]
    let start = Instant::now();
    let guard = lock(&sh.tree);
    #[cfg(feature = "probe")]
    probe::tree_lock(start.elapsed());
    guard
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlState {
    Running,
    Paused,
    Cancelling,
}

/// `ControlState` を `AtomicU8` に格納するための表現。
const RUNNING: u8 = 0;
const PAUSED: u8 = 1;
const CANCELLING: u8 = 2;

/// 一時停止していた時間の計測。`Control` の状態遷移と同じロックで更新する。
#[derive(Default)]
struct PauseClock {
    started: Option<Instant>,
    total: Duration,
}

impl PauseClock {
    fn start(&mut self) {
        if self.started.is_none() {
            self.started = Some(Instant::now());
        }
    }

    fn stop(&mut self) {
        if let Some(started) = self.started.take() {
            self.total += started.elapsed();
        }
    }

    fn duration_at(&self, now: Instant) -> Duration {
        self.total
            + self
                .started
                .map(|started| now.saturating_duration_since(started))
                .unwrap_or_default()
    }
}

/// 走査制御の状態。
///
/// 状態は `AtomicU8` だけが保持し、`Mutex<()>` は一時停止からの起床にだけ使う。
/// 状態を 2 箇所に持たないことで、二重管理による不整合を避ける。
///
/// # 同期の不変条件
///
/// 1. `PAUSED` からの遷移 (`resume` / `cancel`) は必ず `wait` を保持して行う。
/// 2. 待機側は `wait` を保持したまま状態を再確認してから `cv.wait` する。
///
/// この 2 つにより、状態確認と待機の間に `notify_all` が割り込んでも
/// 起床が失われない (Lost Wakeup が起きない)。
///
/// 一時停止時間の計測も `wait` を保持して状態遷移と一緒に更新する。
pub struct Control {
    state: AtomicU8,
    /// 待機専用。状態は持たない。
    wait: Mutex<()>,
    cv: Condvar,
    pause_clock: Mutex<PauseClock>,
}

impl Control {
    pub fn new() -> Self {
        Control {
            state: AtomicU8::new(RUNNING),
            wait: Mutex::new(()),
            cv: Condvar::new(),
            pause_clock: Mutex::new(PauseClock::default()),
        }
    }

    pub fn state(&self) -> ControlState {
        match self.state.load(Ordering::Acquire) {
            PAUSED => ControlState::Paused,
            CANCELLING => ControlState::Cancelling,
            _ => ControlState::Running,
        }
    }

    pub fn pause(&self) {
        // Running のときだけ Paused へ。paused を待つ側はいないため通知しない。
        let _g = lock(&self.wait);
        if self
            .state
            .compare_exchange(RUNNING, PAUSED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            lock(&self.pause_clock).start();
        }
    }

    pub fn resume(&self) {
        {
            let _g = lock(&self.wait);
            if self
                .state
                .compare_exchange(PAUSED, RUNNING, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                lock(&self.pause_clock).stop();
            }
        }
        self.cv.notify_all();
    }

    pub fn cancel(&self) {
        {
            let _g = lock(&self.wait);
            // 一時停止中でもキャンセルが勝つ。
            self.state.store(CANCELLING, Ordering::Release);
            lock(&self.pause_clock).stop();
        }
        self.cv.notify_all();
    }

    /// 一時停止していた合計時間。現在一時停止中ならその経過も含む。
    pub fn paused_duration(&self) -> Duration {
        self.paused_duration_at(Instant::now())
    }

    /// 指定時刻を基準にした一時停止時間。`active_elapsed_at` と組み合わせて
    /// 同一時刻で経過時間を計算するために使う。
    pub fn paused_duration_at(&self, now: Instant) -> Duration {
        lock(&self.pause_clock).duration_at(now)
    }

    /// 走査開始からの経過時間から一時停止時間を除いた時間。
    pub fn active_elapsed(&self, wall: Duration) -> Duration {
        self.active_elapsed_at(wall, Instant::now())
    }

    /// 指定時刻を基準に、一時停止時間を除いた経過時間を返す。
    pub fn active_elapsed_at(&self, wall: Duration, now: Instant) -> Duration {
        wall.saturating_sub(self.paused_duration_at(now))
    }

    /// 一時停止中なら再開またはキャンセルされるまでブロックする。
    fn wait_if_paused(&self) {
        if self.state.load(Ordering::Acquire) != PAUSED {
            return;
        }
        let mut g = lock(&self.wait);
        while self.state.load(Ordering::Acquire) == PAUSED {
            g = self.cv.wait(g).unwrap_or_else(|e| e.into_inner());
        }
    }
}

impl Default for Control {
    fn default() -> Self {
        Self::new()
    }
}

/// テスト専用: 指定ディレクトリの ReadDir を途中で失敗させる。
#[cfg(test)]
mod readdir_fault {
    use super::*;

    static FAULT: Mutex<Option<(PathBuf, usize)>> = Mutex::new(None);

    pub(super) fn arm(path: &Path, after: usize) {
        *lock(&FAULT) = Some((path.to_path_buf(), after));
    }

    pub(super) fn should_fail(path: &Path) -> bool {
        let mut guard = lock(&FAULT);
        let Some((target, remaining)) = guard.as_mut() else {
            return false;
        };
        if target != path {
            return false;
        }
        if *remaining == 0 {
            *guard = None;
            return true;
        }
        *remaining -= 1;
        false
    }
}

#[derive(Default)]
pub struct Progress {
    pub entries: AtomicU64,
    pub dirs: AtomicU64,
    pub errors: AtomicU64,
    pub bytes_alloc: AtomicU64,
    pub bytes_logical: AtomicU64,
    pub current: Mutex<String>,
    pub started: Mutex<Option<Instant>>,
}

impl Progress {
    pub fn new() -> Self {
        Progress {
            started: Mutex::new(Some(Instant::now())),
            ..Default::default()
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.elapsed_at(Instant::now())
    }

    /// 指定時刻を基準にした経過時間。`Control::active_elapsed_at` と同じ
    /// 時刻を使うことで、一時停止中も表示値が揺れないようにする。
    pub fn elapsed_at(&self, now: Instant) -> Duration {
        lock(&self.started)
            .map(|started| now.saturating_duration_since(started))
            .unwrap_or_default()
    }

    pub fn current_dir(&self) -> String {
        lock(&self.current).clone()
    }
}

/// ワーカー局所に溜めた進捗カウンタ。一定件数またはディレクトリ終了時に
/// 共有の `Progress` へまとめて加算する。
///
/// `entries` / `bytes_alloc` / `bytes_logical` は同じキャッシュライン上に
/// 並ぶため、通常ファイルが高速に処理される環境では 1 件ごとの
/// `fetch_add` がワーカー間の競合になる。件数とバイト数をローカルに加算し、
/// 共有カウンタへはまとめて反映する。`Drop` でも反映するため、途中の
/// `break` / `return` / パニックでも取りこぼさない。
struct PendingProgress<'a> {
    sh: &'a Shared,
    entries: u64,
    bytes_alloc: u64,
    bytes_logical: u64,
}

impl<'a> PendingProgress<'a> {
    fn new(sh: &'a Shared) -> Self {
        PendingProgress {
            sh,
            entries: 0,
            bytes_alloc: 0,
            bytes_logical: 0,
        }
    }

    fn record_entry(&mut self) {
        self.entries = self.entries.wrapping_add(1);
        if self.entries >= PROGRESS_FLUSH_ENTRIES {
            self.flush();
        }
    }

    fn record_file(&mut self, alloc: u64, logical: u64) {
        self.bytes_alloc = self.bytes_alloc.wrapping_add(alloc);
        self.bytes_logical = self.bytes_logical.wrapping_add(logical);
    }

    fn flush(&mut self) {
        if self.entries != 0 {
            self.sh
                .progress
                .entries
                .fetch_add(self.entries, Ordering::Relaxed);
            self.entries = 0;
        }
        if self.bytes_alloc != 0 {
            self.sh
                .progress
                .bytes_alloc
                .fetch_add(self.bytes_alloc, Ordering::Relaxed);
            self.bytes_alloc = 0;
        }
        if self.bytes_logical != 0 {
            self.sh
                .progress
                .bytes_logical
                .fetch_add(self.bytes_logical, Ordering::Relaxed);
            self.bytes_logical = 0;
        }
    }
}

impl Drop for PendingProgress<'_> {
    fn drop(&mut self) {
        self.flush();
    }
}

/// テスト用のファイルシステム判定モック。
///
/// 実際の NFS/SMB マウントを CI で用意できないため、パスごとの
/// ボリュームIDと分類を差し替える。
#[cfg(test)]
#[cfg_attr(not(unix), allow(dead_code))]
#[derive(Clone, Copy, Debug)]
pub(crate) struct FsMock {
    pub volume: fn(&Path) -> Option<u64>,
    pub info: fn(&Path) -> platform::FsInfo,
}

#[derive(Clone, Debug)]
pub struct EngineConfig {
    pub root: PathBuf,
    pub follow_links: bool,
    pub one_file_system: bool,
    pub excludes: Vec<String>,
    /// 隠しファイル・システムファイルを走査・集計から除外する
    /// (--exclude-hidden)。既定は false で、隠しファイル / フォルダも含める。
    pub skip_hidden: bool,
    pub min_size: u64,
    pub max_depth: Option<u16>,
    pub max_nodes: u64,
    pub threads: usize,
    pub rate_limit: u64,
    pub skip_cloud_placeholders: bool,
    pub want_allocated: bool,
    /// 共有ブロック (clone / reflink) をスキャン内で1回だけ計上する。
    pub shared_blocks: bool,
    /// 削除時の同一性検証用のファイル ID を収集する (`--allow-delete` 時のみ)。
    pub want_identity: bool,
    pub skip_pseudo: bool,
    /// ネットワークプロファイル (UNC / マウントされたネットワークFS)。
    /// Windows では追加のネットワーク往復を避けるためハードリンク判定を省略し、
    /// リンク追従は同一ボリュームに制限する。
    pub network: bool,
    /// ルートが Windows の UNC / ネットワークドライブか。
    /// `--profile local` を明示してもネットワーク上の ID 収集を避ける。
    pub root_is_network: bool,
    /// `--allow-network-delete` によるネットワーク削除の明示 opt-in。
    pub allow_network_delete: bool,
    /// --local-only: ネットワークFSへの走査を一切行わない。
    pub local_only: bool,
    /// テスト用のファイルシステム判定モック。
    #[cfg(test)]
    #[cfg_attr(not(unix), allow(dead_code))]
    pub(crate) fs_mock: Option<FsMock>,
}

impl EngineConfig {
    /// 現在の削除能力。
    ///
    /// `network` は性能プロファイルであり、削除安全性には使わない。
    /// 実際のネットワークルートだけを未検証として拒否する。Unix の
    /// ネストしたネットワークマウントは、走査時の `identity_scope` と
    /// 削除時の `DeleteCapabilities::for_target` で別途拒否する。
    pub fn delete_capabilities(&self) -> crate::delete::capability::DeleteCapabilities {
        if self.root_is_network {
            if self.allow_network_delete {
                crate::delete::capability::DeleteCapabilities::network_server_enforced()
            } else {
                crate::delete::capability::DeleteCapabilities::network_unverified()
            }
        } else {
            crate::delete::capability::DeleteCapabilities::local()
        }
    }

    /// 削除時の同一性検証用 ID を収集するか。
    ///
    /// ネットワークの性能プロファイルでは収集を止めない。実際のネットワーク
    /// ルートと、Unix の `identity_scope` が不許可にしたボリュームだけを
    /// 対象外にする。
    pub fn collect_identity(&self) -> bool {
        // 既存のブロック理由と能力モデルの両方を尊重する。能力モデルだけに
        // 一本化するのは、他のブロック理由を移行した後に行う。
        self.want_identity
            && self.identity_blocked_reason().is_none()
            && self.delete_capabilities().identity_trust.allows_delete()
    }

    /// ネットワークのために ID 収集を停止している理由。
    ///
    /// `network` は性能プロファイルなので含めない。実際のネットワーク
    /// ルートだけを理由にする。
    pub fn identity_blocked_reason(&self) -> Option<crate::delete::DeleteBlockReason> {
        if self.root_is_network && !self.allow_network_delete {
            Some(crate::delete::DeleteBlockReason::NetworkRoot)
        } else {
            None
        }
    }
}

/// 走査エラーの種別。reason code とパラメータを持ち、自然言語の文言は持たない。
///
/// 正本 (日本語) の文言は `ScanError::message()` が生成する。Locale 別の表示は
/// l10n (`crate::l10n`) が担当する。JSON は B-02 B案で `path` + `code` のみを
/// 出力し、OS の生文字列を含めない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanErrorKind {
    /// ディレクトリの列挙を開始できなかった。
    ReadDirFailed { source: OsError },
    /// ディレクトリ列挙中にエラーが発生した。
    ReaddirIterFailed { source: OsError },
    /// エントリの種別を取得できなかった。
    FileTypeFailed { source: OsError },
    /// エントリのメタデータを取得できなかった。
    MetadataFailed { source: OsError },
    /// リンク先のメタデータを取得できなかった。
    LinkTargetFailed { source: OsError },
    /// 割当サイズを取得できず、見かけのサイズで代替した。
    AllocatedUnavailable,
    /// ルートのボリュームを取得できず、-x / --local-only の境界判定を適用できない。
    RootVolumeUnavailable,
    /// ワーカースレッドを作成できなかった。
    WorkerSpawnFailed,
    /// 走査ワーカーが異常終了した。
    WorkerPanicked,
}

impl ScanErrorKind {
    /// 安定した reason code (英語のスネークケース)。
    ///
    /// dskr 独自の識別子であり、`OsError::code()` / `OsErrorKind` とは別物。
    pub fn code(&self) -> &'static str {
        match self {
            ScanErrorKind::ReadDirFailed { .. } => "read_dir_failed",
            ScanErrorKind::ReaddirIterFailed { .. } => "readdir_iter_failed",
            ScanErrorKind::FileTypeFailed { .. } => "file_type_failed",
            ScanErrorKind::MetadataFailed { .. } => "metadata_failed",
            ScanErrorKind::LinkTargetFailed { .. } => "link_target_failed",
            ScanErrorKind::AllocatedUnavailable => "allocated_unavailable",
            ScanErrorKind::RootVolumeUnavailable => "root_volume_unavailable",
            ScanErrorKind::WorkerSpawnFailed => "worker_spawn_failed",
            ScanErrorKind::WorkerPanicked => "worker_panicked",
        }
    }

    /// 正本 (日本語) の文言。Locale に依存しない固定文言。
    ///
    /// OS の生メッセージ (`OsError::message()`) は翻訳単位として扱わず、
    /// 補足情報としてそのまま添える。
    pub(crate) fn message(&self) -> String {
        match self {
            ScanErrorKind::ReadDirFailed { source }
            | ScanErrorKind::FileTypeFailed { source }
            | ScanErrorKind::MetadataFailed { source }
            | ScanErrorKind::LinkTargetFailed { source } => source.message().to_string(),
            ScanErrorKind::ReaddirIterFailed { source } => {
                format!("ディレクトリ列挙中にエラー: {}", source.message())
            }
            ScanErrorKind::AllocatedUnavailable => {
                "割当サイズを取得できないため、見かけのサイズで代替しました".into()
            }
            ScanErrorKind::RootVolumeUnavailable => {
                "ルートのボリュームを取得できないため、-x / --local-only の境界判定を適用できません (走査はルートのみ)"
                    .into()
            }
            ScanErrorKind::WorkerSpawnFailed => "ワーカースレッドを作成できませんでした".into(),
            ScanErrorKind::WorkerPanicked => "内部エラー: 走査ワーカーが異常終了しました".into(),
        }
    }
}

#[derive(Debug)]
pub struct ScanError {
    pub path: String,
    pub kind: ScanErrorKind,
}

impl ScanError {
    /// 安定した reason code (英語のスネークケース)。
    ///
    /// dskr 独自の識別子であり、OS のエラーコードとは別物。
    pub fn code(&self) -> &'static str {
        self.kind.code()
    }

    /// 正本 (日本語) の文言。
    ///
    /// Locale に依存しない固定文言。Locale 別の表示は l10n
    /// (`crate::l10n::scan_error_message`) が担当する。JSON (schema 2) には
    /// 出力しない (`errors[]` は `path` + `code`)。人間向け表示でのみ使用する。
    pub fn message(&self) -> String {
        self.kind.message()
    }
}

pub struct ScanOutcome {
    pub tree: Tree,
    pub errors: Vec<ScanError>,
    /// 2 本以上のパスが存在するハードリンクのグループ (node index)。
    /// 削除時に allocated の計上先を残存リンクへ移すために使う。
    pub hardlink_groups: HashMap<(u64, u128), Vec<u32>>,
    pub truncated: bool,
    pub cancelled: bool,
    pub entries: u64,
    pub dirs: u64,
    pub error_count: u64,
    pub bytes_alloc: u64,
    pub bytes_logical: u64,
    pub elapsed: Duration,
    pub root: PathBuf,
}

/// バッチ内の名前への参照。ワーカーの `BatchNames` 内の範囲を指す。
#[derive(Clone, Copy)]
struct NameSpan {
    start: u32,
    len: u32,
}

/// バッチ登録前のファイル名を保持するワーカーローカルな arena。
///
/// `PendingNode` が `OsString` を所有すると、1 エントリごとに確保が発生する。
/// 名前を連続領域に置き、flush 時に Tree の NameArena へコピーする。
#[derive(Default)]
struct BatchNames {
    bytes: Vec<u8>,
}

impl BatchNames {
    fn push(&mut self, name: &OsStr) -> NameSpan {
        let bytes = name.as_encoded_bytes();
        let start = self.bytes.len();
        debug_assert!(start <= u32::MAX as usize);
        debug_assert!(bytes.len() <= u32::MAX as usize);
        self.bytes.extend_from_slice(bytes);
        NameSpan {
            start: start as u32,
            len: bytes.len() as u32,
        }
    }

    fn bytes(&self, span: NameSpan) -> &[u8] {
        let start = span.start as usize;
        let end = start.saturating_add(span.len as usize);
        self.bytes.get(start..end).unwrap_or(&[])
    }

    fn all(&self) -> &[u8] {
        &self.bytes
    }

    fn len(&self) -> usize {
        self.bytes.len()
    }

    fn clear(&mut self) {
        self.bytes.clear();
    }
}

/// 1 ディレクトリ分の名前バッファの上限。
const NAME_FLUSH_BYTES: usize = 1 << 20;

type PendingNode = (
    NameSpan,
    Node,
    PendingHardlink,
    Option<NodeIdentity>,
    Option<Box<PendingShared>>,
);

/// Windows のハードリンク候補キー。volume 0 を None の代わりに使い、
/// `Option` の判別子なしで 24 byte に収める。
#[cfg(windows)]
#[derive(Clone, Copy, Debug, Default)]
struct PendingHardlink {
    volume: u64,
    file_id_lo: u64,
    file_id_hi: u64,
}

#[cfg(windows)]
impl PendingHardlink {
    const NONE: Self = Self {
        volume: 0,
        file_id_lo: 0,
        file_id_hi: 0,
    };

    fn new((volume, file_id): (u64, u128)) -> Self {
        Self {
            volume,
            file_id_lo: file_id as u64,
            file_id_hi: (file_id >> 64) as u64,
        }
    }

    fn is_none(self) -> bool {
        self.volume == 0
    }

    fn key(self) -> (u64, u128) {
        (
            self.volume,
            (u128::from(self.file_id_hi) << 64) | u128::from(self.file_id_lo),
        )
    }
}

#[cfg(not(windows))]
type PendingHardlink = Option<(u64, u128)>;

#[cfg(windows)]
const NO_HARDLINK: PendingHardlink = PendingHardlink::NONE;
#[cfg(not(windows))]
const NO_HARDLINK: PendingHardlink = None;

#[cfg(windows)]
fn pending_hardlink(key: Option<(u64, u128)>) -> PendingHardlink {
    key.map(PendingHardlink::new)
        .unwrap_or(PendingHardlink::NONE)
}

#[cfg(not(windows))]
fn pending_hardlink(key: Option<(u64, u128)>) -> PendingHardlink {
    key
}

/// バッチ登録前の共有ブロック情報。
struct PendingShared {
    namespace: PhysicalNamespace,
    capability: SharedCapability,
    ranges: Vec<SharedRange>,
    status: Option<SharedBlockStatus>,
}

/// ノード index が確定した後の共有ブロック情報。
struct SharedRecord {
    node: u32,
    own_alloc: u64,
    namespace: PhysicalNamespace,
    capability: SharedCapability,
    ranges: Vec<SharedRange>,
    status: Option<SharedBlockStatus>,
}

/// ワーカーごとに再利用する走査用バッファ。
#[derive(Default)]
struct WorkerBuffers {
    /// Linux の getdents64 用バッファ。
    dir: Vec<u8>,
    /// Windows のネイティブ列挙用バッファ (8 byte 整列)。
    #[cfg(windows)]
    win_dir: Vec<u64>,
    /// 子パスの組み立て用バッファ。
    child_path: PathBuf,
    /// flush 前のファイル名を保持する arena。
    names: BatchNames,
    /// flush 前のノードを保持するバッチ。
    batch: Vec<PendingNode>,
    /// Unix のハードリンク実体ごとの計上状態とノード一覧 (ワーカー局所)。
    hardlinks: WorkerHardlinks,
}

#[cfg(not(windows))]
type WorkerHardlinks = HashMap<(u64, u128), HardlinkGroup>;
#[cfg(windows)]
type WorkerHardlinks = ();

/// ハードリンク実体 (volume, index) ごとの計上状態。
///
/// ノード ID は走査の途中では確定しないため、`add_file` の時点でエントリを
/// 作り `counted` で初回を判定する。ノードはバッチ登録時に追記する。
#[cfg(not(windows))]
struct HardlinkGroup {
    counted: bool,
    nodes: Vec<u32>,
}

/// Windows の 64-bit FileId 用ハードリンク候補。
///
/// ボリュームシリアルも含めて 16 byte に収め、ソート時の移動を抑える。
#[cfg(windows)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HardlinkCandidate {
    file_id: u64,
    volume: u32,
    node: u32,
}

#[cfg(windows)]
impl HardlinkCandidate {
    fn new(node: u32, (volume, file_id): (u64, u64)) -> Self {
        debug_assert_eq!(u64::from(volume as u32), volume);
        Self {
            file_id,
            volume: volume as u32,
            node,
        }
    }

    fn key(self) -> (u64, u128) {
        (u64::from(self.volume), u128::from(self.file_id))
    }

    fn same_key(self, other: Self) -> bool {
        self.volume == other.volume && self.file_id == other.file_id
    }
}

/// ReFS の 128-bit FileId 用ハードリンク候補。
#[cfg(windows)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HardlinkCandidate128 {
    file_id_lo: u64,
    file_id_hi: u64,
    volume: u64,
    node: u32,
}

#[cfg(windows)]
impl HardlinkCandidate128 {
    fn new(node: u32, (volume, file_id): (u64, u128)) -> Self {
        Self {
            file_id_lo: file_id as u64,
            file_id_hi: (file_id >> 64) as u64,
            volume,
            node,
        }
    }

    fn key(self) -> (u64, u128) {
        (
            self.volume,
            (u128::from(self.file_id_hi) << 64) | u128::from(self.file_id_lo),
        )
    }

    fn same_key(self, other: Self) -> bool {
        self.volume == other.volume
            && self.file_id_hi == other.file_id_hi
            && self.file_id_lo == other.file_id_lo
    }
}

#[derive(Clone, Copy)]
struct NodeIdentity {
    id: FileId,
    link_like: bool,
}

/// ディレクトリ配下で削除用 ID を収集してよいかのスコープ。
#[derive(Clone, Copy)]
struct IdentityScope {
    allowed: bool,
    /// Unix の st_dev。マウントポイントの一意な識別子ではなく、
    /// ファイルシステム分類キャッシュのキーとしてのみ使う。
    volume: Option<u64>,
}

enum Msg {
    Dir {
        path: PathBuf,
        node: u32,
        depth: u16,
        identity: IdentityScope,
    },
    Stop,
}

struct Shared {
    cfg: EngineConfig,
    tx: Sender<Msg>,
    pending: AtomicU64,
    /// 完了通知用。`pending` が唯一の真実で、この mutex は待機専用。
    done_mu: Mutex<()>,
    done_cv: Condvar,
    tree: Arc<Mutex<Tree>>,
    /// Unix のワーカーごとのハードリンク計上マップ。走査後に統合する。
    #[cfg(not(windows))]
    worker_hardlinks: Mutex<Vec<HashMap<(u64, u128), HardlinkGroup>>>,
    /// Windows は列挙時の FileId を使い、走査後に重複をまとめる。
    #[cfg(windows)]
    hardlink_candidates: Mutex<Vec<HardlinkCandidate>>,
    /// ReFS の 128-bit FileId 候補。
    #[cfg(windows)]
    hardlink_candidates_128: Mutex<Vec<HardlinkCandidate128>>,
    visited: Mutex<HashSet<(u64, u64)>>,
    progress: Arc<Progress>,
    control: Arc<Control>,
    pacer: Pacer,
    errors: Arc<Mutex<Vec<ScanError>>>,
    root_volume: Option<u64>,
    /// ルートのドライブレター (Windows のリンク越境判定用)
    #[cfg_attr(not(windows), allow(dead_code))]
    root_drive: Option<u8>,
    truncated: AtomicBool,
    /// st_dev → ファイルシステム分類。
    /// `--local-only` と削除用 ID 収集で共有する。
    #[cfg_attr(windows, allow(dead_code))]
    fs_class_cache: Mutex<HashMap<u64, platform::FsInfo>>,
    /// st_dev → 共有ブロック capability (Linux のみ)。
    #[cfg(target_os = "linux")]
    shared_fs_cache: Mutex<HashMap<u64, Option<linux::LinuxFsInfo>>>,
    /// 共有ブロック対象ファイルの記録。
    shared_records: Mutex<Vec<SharedRecord>>,
    /// これまでに保持した共有範囲の数。上限で baseline に切り替える。
    #[cfg(any(target_os = "linux", windows))]
    shared_range_count: AtomicUsize,
    /// ファイル単位で判定できなかった共有状態。
    shared_statuses: Mutex<Vec<SharedBlockStatus>>,
}

/// 200ms 窓のトークンバケット。rate=0 は無制限。
/// 低レート指定 (50/s等) でも窓あたり最低1トークンを保証する。
/// 窓の計算には単調時計を使う (壁時計の NTP 調整に影響されない)。
struct Pacer {
    tokens_per_window: u64,
    window_ms: u64,
    start: Instant,
    inner: Mutex<(u64, u64)>, // (window, tokens)
}

impl Pacer {
    fn new(rate: u64) -> Self {
        let window_ms = 200;
        let mut tokens_per_window = rate.saturating_mul(window_ms) / 1000;
        if rate > 0 {
            tokens_per_window = tokens_per_window.max(1);
        }
        Pacer {
            tokens_per_window,
            window_ms,
            start: Instant::now(),
            inner: Mutex::new((0, 0)),
        }
    }

    fn acquire(&self) {
        if self.tokens_per_window == 0 {
            return;
        }
        loop {
            let now = self.start.elapsed().as_millis() as u64;
            let w = now / self.window_ms;
            {
                let mut g = lock(&self.inner);
                if g.0 != w {
                    *g = (w, self.tokens_per_window);
                }
                if g.1 > 0 {
                    g.1 -= 1;
                    return;
                }
            }
            let next_ms = (w + 1) * self.window_ms;
            let sleep_ms = next_ms.saturating_sub(now).clamp(1, 20);
            std::thread::sleep(Duration::from_millis(sleep_ms));
        }
    }
}

/// ルートと対象が同一ボリュームか。どちらかが不明なら一致とみなさない。
/// 不明値を 0 などの実在し得る値に読み替えないためのヘルパ。
fn same_volume(root: Option<u64>, volume: Option<u64>) -> bool {
    match (root, volume) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// リンク追従時に、別ボリュームへ越境しない設定か。
fn link_cross_blocked_for(
    cfg: &EngineConfig,
    root_volume: Option<u64>,
    volume: Option<u64>,
) -> bool {
    let restrict = cfg.one_file_system || cfg.local_only || cfg.network || cfg!(windows);
    restrict && !same_volume(root_volume, volume)
}

/// Windows のネイティブ列挙を使ってよいか。
///
/// ネットワークプロファイルとネットワーク上のルートは、追加の往復を
/// 避けるため従来の `std::fs::read_dir` を使う。
#[cfg(windows)]
fn use_native_directory(cfg: &EngineConfig) -> bool {
    !cfg.network && !cfg.root_is_network
}

/// ルートパスのドライブレター (Windows のみ)。
fn root_drive_of(p: &Path) -> Option<u8> {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if let Some(Component::Prefix(pc)) = p.components().next() {
            match pc.kind() {
                Prefix::Disk(d) | Prefix::VerbatimDisk(d) => return Some(d),
                _ => {}
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        let _ = p;
        None
    }
}

/// スキャンを実行し、完了 (またはキャンセル) までブロックする。
/// TUI からは別スレッドで呼び出すことを想定。
pub fn run(cfg: EngineConfig, progress: Arc<Progress>, control: Arc<Control>) -> ScanOutcome {
    let threads = cfg.threads.max(1);
    #[cfg(feature = "probe")]
    probe::reset();
    let (tx, rx) = unbounded::<Msg>();

    // Windows の長いパス (>260) は拡張長表記で走査する。表示・レポートは元の表記。
    #[cfg(windows)]
    let fs_root: PathBuf = path::to_extended(&cfg.root);
    #[cfg(not(windows))]
    let fs_root: PathBuf = cfg.root.clone();

    let root_md = fs::metadata(&fs_root).ok();
    let root_mtime = root_md.as_ref().map(platform::mtime_secs).unwrap_or(0);
    let root_volume = platform::volume_of(&fs_root);

    let initial_tree = Tree::with_root(cfg.root.as_os_str(), root_mtime);
    let tree_arc = Arc::new(Mutex::new(initial_tree));
    let root = lock(&tree_arc).root;

    let mut visited = HashSet::new();
    if cfg.follow_links {
        if let Some(md) = &root_md {
            if let Some(k) = platform::dir_key(md, &fs_root) {
                visited.insert(k);
            }
        }
    }

    let errors_arc: Arc<Mutex<Vec<ScanError>>> = Arc::new(Mutex::new(Vec::new()));

    let shared = Arc::new(Shared {
        tx: tx.clone(),
        pending: AtomicU64::new(0),
        done_mu: Mutex::new(()),
        done_cv: Condvar::new(),
        tree: tree_arc,
        #[cfg(not(windows))]
        worker_hardlinks: Mutex::new(Vec::new()),
        #[cfg(windows)]
        hardlink_candidates: Mutex::new(Vec::new()),
        #[cfg(windows)]
        hardlink_candidates_128: Mutex::new(Vec::new()),
        visited: Mutex::new(visited),
        progress: progress.clone(),
        control: control.clone(),
        pacer: Pacer::new(cfg.rate_limit),
        errors: errors_arc,
        root_volume,
        root_drive: root_drive_of(&fs_root),
        truncated: AtomicBool::new(false),
        fs_class_cache: Mutex::new(HashMap::new()),
        #[cfg(target_os = "linux")]
        shared_fs_cache: Mutex::new(HashMap::new()),
        shared_records: Mutex::new(Vec::new()),
        #[cfg(any(target_os = "linux", windows))]
        shared_range_count: AtomicUsize::new(0),
        shared_statuses: Mutex::new(Vec::new()),
        cfg,
    });

    let root_identity = shared.root_identity_scope(&fs_root, root_md.as_ref());
    if root_identity.allowed {
        if let Some(md) = &root_md {
            if let Some(id) = platform::file_id(md, &fs_root, false) {
                lock(&shared.tree).set_id(root, id, false);
            }
        }
    }

    if shared.root_volume.is_none() && (shared.cfg.one_file_system || shared.cfg.local_only) {
        shared.record_error(
            Path::new("<volume>"),
            ScanErrorKind::RootVolumeUnavailable,
            None,
        );
    }

    let mut handles = Vec::with_capacity(threads);
    for worker_id in 0..threads {
        let sh = shared.clone();
        let rx = rx.clone();
        match std::thread::Builder::new()
            .name("dskr-worker".into())
            .spawn(move || worker(sh, rx, worker_id))
        {
            Ok(h) => handles.push(h),
            Err(e) => {
                eprintln!("警告: ワーカースレッドを作成できません: {e}");
                break;
            }
        }
    }

    if handles.is_empty() {
        shared.record_error(
            Path::new("<internal>"),
            ScanErrorKind::WorkerSpawnFailed,
            None,
        );
    } else {
        // ルートタスク投入
        let pending = shared.pending.fetch_add(1, Ordering::Release) + 1;
        #[cfg(feature = "probe")]
        probe::pending(pending);
        #[cfg(not(feature = "probe"))]
        let _ = pending;
        let _ = shared.tx.send(Msg::Dir {
            path: fs_root.clone(),
            node: root,
            depth: 0,
            identity: root_identity,
        });

        // 完了 or キャンセル待ち。通常完了は通知で即座に検出し、
        // キャンセルは 5ms のタイムアウトで確認する。
        shared.wait_done(Duration::from_millis(5));

        // ワーカー停止
        for _ in 0..handles.len() {
            let _ = tx.send(Msg::Stop);
        }
    }
    drop(tx);
    for h in handles {
        let _ = h.join();
    }

    let cancelled = shared.control.state() == ControlState::Cancelling;

    // ワーカーは join 済みなので shared への参照はこのスレッドのみ。
    // 所有権を取り出してツリーを回収する。
    let shared =
        Arc::try_unwrap(shared).unwrap_or_else(|_| panic!("scan: shared reference leaked"));
    let mut tree = Arc::try_unwrap(shared.tree)
        .ok()
        .map(|m| m.into_inner().unwrap_or_else(PoisonError::into_inner))
        .expect("scan: tree");
    #[cfg(feature = "probe")]
    let finalize_start = Instant::now();
    // 走査範囲内で実際に 2 本以上見つかったものだけを残す。
    #[cfg(not(windows))]
    let mut hardlink_groups: HashMap<(u64, u128), Vec<u32>> = {
        let maps = shared
            .worker_hardlinks
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        let mut merged: HashMap<(u64, u128), Vec<u32>> = HashMap::new();
        for map in maps {
            for (key, group) in map {
                merged.entry(key).or_default().extend(group.nodes);
            }
        }
        merged.retain(|_, nodes| nodes.len() > 1);
        merged
    };
    #[cfg(windows)]
    let mut hardlink_groups = hardlink_groups_from_candidates(
        shared
            .hardlink_candidates
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner),
    );
    #[cfg(windows)]
    hardlink_groups.extend(hardlink_groups_from_candidates_128(
        shared
            .hardlink_candidates_128
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner),
    ));
    assign_hardlink_representatives(&mut tree, &mut hardlink_groups);
    let mut shared_records = std::mem::take(&mut *lock(&shared.shared_records));
    let shared_statuses = std::mem::take(&mut *lock(&shared.shared_statuses));
    collapse_hardlink_shared_records(&mut shared_records, &hardlink_groups);
    align_shared_hardlink_records(&mut shared_records, &hardlink_groups);
    finalize_shared(&mut tree, &shared.cfg, shared_records, shared_statuses);
    #[cfg(feature = "probe")]
    probe::finalize(finalize_start.elapsed());
    #[cfg(feature = "probe")]
    let aggregate_start = Instant::now();
    tree.aggregate();
    #[cfg(feature = "probe")]
    probe::aggregate(aggregate_start.elapsed());
    // ハードリンクの重複排除を走査後に行うため、走査中の進捗値を確定値へ直す。
    shared.progress.bytes_alloc.store(
        tree.nodes[tree.root as usize].total_alloc,
        Ordering::Relaxed,
    );
    // max_depth だけでなく、max_nodes による打ち切りもノード単位で立つ。
    // 全体レポートの truncated に反映する。
    let tree_truncated = tree.is_truncated();
    let errors = Arc::try_unwrap(shared.errors)
        .ok()
        .map(|m| m.into_inner().unwrap_or_else(PoisonError::into_inner))
        .expect("scan: errors");

    let now = Instant::now();
    let elapsed = shared
        .control
        .active_elapsed_at(shared.progress.elapsed_at(now), now);

    #[cfg(feature = "probe")]
    probe::summary(tree.nodes.len(), elapsed, threads);

    ScanOutcome {
        entries: shared.progress.entries.load(Ordering::Relaxed),
        dirs: shared.progress.dirs.load(Ordering::Relaxed),
        error_count: shared.progress.errors.load(Ordering::Relaxed),
        bytes_alloc: shared.progress.bytes_alloc.load(Ordering::Relaxed),
        bytes_logical: shared.progress.bytes_logical.load(Ordering::Relaxed),
        elapsed,
        tree,
        errors,
        hardlink_groups,
        truncated: shared.truncated.load(Ordering::Relaxed) || tree_truncated,
        cancelled,
        root: shared.cfg.root.clone(),
    }
}

/// Windows の走査後ハードリンク候補を (volume, index) ごとにまとめる。
///
/// 0 B ファイルは候補に含めないため、空ファイルだけの木ではソートも行わない。
#[cfg(windows)]
fn hardlink_groups_from_candidates(
    mut candidates: Vec<HardlinkCandidate>,
) -> HashMap<(u64, u128), Vec<u32>> {
    if let Some(first) = candidates.first() {
        let volume = first.volume;
        if candidates
            .iter()
            .all(|candidate| candidate.volume == volume)
        {
            candidates.sort_unstable_by_key(|candidate| candidate.file_id);
        } else {
            candidates.sort_unstable_by(|a, b| {
                a.volume
                    .cmp(&b.volume)
                    .then_with(|| a.file_id.cmp(&b.file_id))
            });
        }
    }
    let mut groups: HashMap<(u64, u128), Vec<u32>> = HashMap::new();
    let mut start = 0;
    while start < candidates.len() {
        let first = candidates[start];
        let key = first.key();
        let mut end = start + 1;
        while end < candidates.len() && candidates[end].same_key(first) {
            end += 1;
        }
        if end - start > 1 {
            groups.insert(
                key,
                candidates[start..end]
                    .iter()
                    .map(|candidate| candidate.node)
                    .collect(),
            );
        }
        start = end;
    }
    groups
}

/// ReFS の 128-bit FileId 候補を (volume, index) ごとにまとめる。
#[cfg(windows)]
fn hardlink_groups_from_candidates_128(
    mut candidates: Vec<HardlinkCandidate128>,
) -> HashMap<(u64, u128), Vec<u32>> {
    if let Some(first) = candidates.first() {
        let volume = first.volume;
        if candidates
            .iter()
            .all(|candidate| candidate.volume == volume)
        {
            candidates.sort_unstable_by(|a, b| {
                a.file_id_hi
                    .cmp(&b.file_id_hi)
                    .then_with(|| a.file_id_lo.cmp(&b.file_id_lo))
            });
        } else {
            candidates.sort_unstable_by(|a, b| {
                a.volume
                    .cmp(&b.volume)
                    .then_with(|| a.file_id_hi.cmp(&b.file_id_hi))
                    .then_with(|| a.file_id_lo.cmp(&b.file_id_lo))
            });
        }
    }
    let mut groups: HashMap<(u64, u128), Vec<u32>> = HashMap::new();
    let mut start = 0;
    while start < candidates.len() {
        let first = candidates[start];
        let key = first.key();
        let mut end = start + 1;
        while end < candidates.len() && candidates[end].same_key(first) {
            end += 1;
        }
        if end - start > 1 {
            groups.insert(
                key,
                candidates[start..end]
                    .iter()
                    .map(|candidate| candidate.node)
                    .collect(),
            );
        }
        start = end;
    }
    groups
}

/// ハードリンクの代表に共有レコードを寄せる。
///
/// Unix の走査では allocated を最初に見たノードに持たせるため、走査後の
/// 代表（パス順の先頭）と共有レコードのノードがずれる。代表に集まる
/// レコードが1件だけのグループに限って付け替え、複数ある場合は集計の
/// 衝突を避けるため変更しない。
fn align_shared_hardlink_records(
    records: &mut [SharedRecord],
    groups: &HashMap<(u64, u128), Vec<u32>>,
) {
    let record_nodes: HashSet<u32> = records.iter().map(|record| record.node).collect();
    let mut rep_of = HashMap::new();
    let mut records_per_rep = HashMap::new();
    for nodes in groups.values() {
        let Some(&representative) = nodes.first() else {
            continue;
        };
        let count = nodes
            .iter()
            .filter(|node| record_nodes.contains(node))
            .count();
        if count == 0 {
            continue;
        }
        for &node in nodes {
            rep_of.insert(node, representative);
        }
        records_per_rep.insert(representative, count);
    }
    for record in records.iter_mut() {
        if let Some(&representative) = rep_of.get(&record.node) {
            if records_per_rep.get(&representative) == Some(&1) {
                record.node = representative;
            }
        }
    }
}

/// Windows ではハードリンクの全ノードが共有レコードを持つため、代表 1 件にまとめる。
///
/// 同じ実体の記録が複数残ると namespace 内で同一ファイルを共有相手として
/// 誤認する。失敗状態がある場合は安全側でそれを残す。
fn collapse_hardlink_shared_records(
    records: &mut Vec<SharedRecord>,
    groups: &HashMap<(u64, u128), Vec<u32>>,
) {
    let mut rep_of = HashMap::new();
    for nodes in groups.values() {
        let Some(&representative) = nodes.first() else {
            continue;
        };
        for &node in nodes {
            rep_of.insert(node, representative);
        }
    }
    if rep_of.is_empty() {
        return;
    }

    let mut kept: Vec<SharedRecord> = Vec::with_capacity(records.len());
    let mut index_by_rep: HashMap<u32, usize> = HashMap::new();
    for mut record in records.drain(..) {
        let Some(&representative) = rep_of.get(&record.node) else {
            kept.push(record);
            continue;
        };
        record.node = representative;
        if let Some(&index) = index_by_rep.get(&representative) {
            let existing = &mut kept[index];
            existing.own_alloc = existing.own_alloc.max(record.own_alloc);
            if existing.status.is_none() && record.status.is_some() {
                existing.status = record.status;
                existing.ranges = record.ranges;
            }
        } else {
            index_by_rep.insert(representative, kept.len());
            kept.push(record);
        }
    }
    *records = kept;
}

/// 共有ブロックの記録を namespace ごとに集計し、Tree へ反映する。
///
/// `exact` は namespace ごとの capability と comparability で決まる。
/// FIEMAP は `AddressSpaceComparability::Verified` の namespace だけで
/// 収集するため、未検証 profile は baseline になり exact は false になる。
fn finalize_shared(
    tree: &mut Tree,
    cfg: &EngineConfig,
    records: Vec<SharedRecord>,
    mut statuses: Vec<SharedBlockStatus>,
) {
    if !cfg.shared_blocks {
        tree.shared_blocks = SharedBlockSummary::disabled();
        tree.shared_once = None;
        return;
    }
    if !cfg!(any(target_os = "linux", windows)) {
        tree.shared_blocks =
            SharedBlockSummary::unavailable(SharedBlockStatus::UnsupportedPlatform);
        tree.shared_once = None;
        return;
    }

    let mut groups: HashMap<PhysicalNamespace, Vec<SharedRecord>> = HashMap::new();
    for record in records {
        groups.entry(record.namespace).or_default().push(record);
    }

    let mut values = Vec::new();
    if values.try_reserve_exact(tree.nodes.len()).is_err() {
        tree.shared_blocks =
            SharedBlockSummary::unavailable(SharedBlockStatus::ResourceLimitExceeded);
        tree.shared_once = None;
        return;
    }
    values.resize(tree.nodes.len(), 0);
    let mut shared_nodes = Vec::new();

    let mut total = Some(0u64);
    let mut exact = true;
    let mut baseline = false;

    for group in groups.values() {
        let Some(first) = group.first() else {
            continue;
        };
        let capability = first.capability;
        let failure = group.iter().find_map(|record| record.status);

        if capability == SharedCapability::CannotShare && failure.is_none() {
            let mut sum = 0u64;
            let mut ok = true;
            for record in group {
                values[record.node as usize] = record.own_alloc;
                match sum.checked_add(record.own_alloc) {
                    Some(next) => sum = next,
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok {
                total = None;
                statuses.push(SharedBlockStatus::SharedOnceOverflow);
            } else {
                total = total.and_then(|value| value.checked_add(sum));
                if total.is_none() {
                    statuses.push(SharedBlockStatus::SharedOnceOverflow);
                }
            }
            statuses.push(SharedBlockStatus::Exact);
            continue;
        }

        let needs_baseline = failure.is_some()
            || !matches!(
                capability,
                SharedCapability::CanShare | SharedCapability::Optional
            );
        if needs_baseline {
            baseline = true;
            exact = false;
            shared_nodes.extend(group.iter().map(|record| record.node));
            let status = failure.unwrap_or(SharedBlockStatus::UnverifiedAddressSpace);
            statuses.push(status);
            let mut sum = 0u64;
            let mut ok = true;
            for record in group {
                values[record.node as usize] = record.own_alloc;
                match sum.checked_add(record.own_alloc) {
                    Some(next) => sum = next,
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok {
                total = None;
                statuses.push(SharedBlockStatus::SharedOnceOverflow);
            } else {
                total = total.and_then(|value| value.checked_add(sum));
                if total.is_none() {
                    statuses.push(SharedBlockStatus::SharedOnceOverflow);
                }
            }
            continue;
        }

        let mut inputs = Vec::with_capacity(group.len());
        let mut input_failure = None;
        for record in group {
            match build_owner_key(tree, record.node) {
                Ok(owner_key) => inputs.push(SharedFileInput {
                    node: record.node,
                    owner_key,
                    own_alloc: Some(record.own_alloc),
                    ranges: record.ranges.clone(),
                }),
                Err(status) => {
                    input_failure = Some(status);
                    break;
                }
            }
        }
        if let Some(status) = input_failure {
            baseline = true;
            exact = false;
            shared_nodes.extend(group.iter().map(|record| record.node));
            statuses.push(status);
            let mut sum = 0u64;
            let mut ok = true;
            for record in group {
                values[record.node as usize] = record.own_alloc;
                match sum.checked_add(record.own_alloc) {
                    Some(next) => sum = next,
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok {
                total = None;
                statuses.push(SharedBlockStatus::SharedOnceOverflow);
            } else {
                total = total.and_then(|value| value.checked_add(sum));
                if total.is_none() {
                    statuses.push(SharedBlockStatus::SharedOnceOverflow);
                }
            }
            continue;
        }

        let computed = compute_namespace(inputs, SharedBlockLimits::default());
        if computed.result.baseline {
            // compute 側の fallback でも、削除後の再スキャン判定に使うため
            // グループ全ノードを共有関係として記録する。
            shared_nodes.extend(group.iter().map(|record| record.node));
        }
        exact &= computed.result.exact;
        baseline |= computed.result.baseline;
        statuses.extend(computed.result.statuses.iter().copied());
        shared_nodes.extend(computed.shared_nodes.iter().copied());
        for (node, value) in computed.per_node {
            values[node as usize] = value;
        }
        match (total, computed.result.shared_once) {
            (Some(current), Some(value)) => total = current.checked_add(value),
            _ => total = None,
        }
        if total.is_none() {
            statuses.push(SharedBlockStatus::SharedOnceOverflow);
        }
    }

    // ファイルシステム分類自体に失敗したファイルや allocated を取得できない
    // ファイルは記録がないため、全体値を公開できない。
    if statuses.contains(&SharedBlockStatus::UnsupportedFilesystem)
        || statuses.contains(&SharedBlockStatus::AllocatedUnavailable)
    {
        total = None;
    }

    statuses.sort_unstable();
    statuses.dedup();
    let published = total.is_some();
    if !published {
        shared_nodes.clear();
        for group in groups.values() {
            shared_nodes.extend(group.iter().map(|record| record.node));
        }
    }
    shared_nodes.sort_unstable();
    shared_nodes.dedup();
    tree.shared_nodes = shared_nodes;
    tree.shared_blocks = SharedBlockSummary {
        applied: true,
        published,
        shared_blocks_once: total,
        exact: exact && published,
        baseline,
        statuses,
    };
    if published {
        tree.shared_once = Some(values);
        tree.aggregate_shared_once();
    } else {
        tree.shared_once = None;
    }
}

/// ハードリンクグループの allocated を、ルートからのパス順で最小のノードへ
/// 集約する。並列走査の順序に依存せず、フォルダ別集計を再現可能にする。
fn assign_hardlink_representatives(tree: &mut Tree, groups: &mut HashMap<(u64, u128), Vec<u32>>) {
    for nodes in groups.values_mut() {
        let mut keyed: Vec<(PathBuf, u32)> = nodes
            .iter()
            .map(|&idx| (node_path(tree, idx), idx))
            .collect();
        keyed.sort_by(|a, b| a.0.cmp(&b.0));
        nodes.clear();
        nodes.extend(keyed.iter().map(|&(_, idx)| idx));

        // Unix は走査中に代表以外を 0 にしている。Windows の走査後グループは
        // 全ノードが同じ割当サイズを持つため、合計ではなく最大値を使う
        // (同じ実体なので本来は同値)。
        let alloc = nodes
            .iter()
            .map(|&idx| tree.nodes[idx as usize].total_alloc)
            .max()
            .unwrap_or(0);
        for &idx in nodes.iter() {
            tree.set_file_alloc(idx, 0);
        }
        if let Some(&rep) = nodes.first() {
            tree.set_file_alloc(rep, alloc);
        }
    }
}

fn node_path(tree: &Tree, idx: u32) -> PathBuf {
    let mut names = Vec::new();
    let mut cur = idx;
    while cur != tree.root {
        let n = tree.node(cur);
        if n.parent == u32::MAX {
            break;
        }
        names.push(tree.name(cur));
        cur = n.parent;
    }
    let mut path = PathBuf::from(tree.name(tree.root));
    for name in names.iter().rev() {
        path.push(name);
    }
    path
}

fn worker(sh: Arc<Shared>, rx: crossbeam_channel::Receiver<Msg>, worker_id: usize) {
    let mut buffers = WorkerBuffers::default();
    loop {
        if sh.control.state() == ControlState::Cancelling {
            break;
        }
        match rx.recv() {
            Ok(Msg::Stop) | Err(_) => break,
            Ok(Msg::Dir {
                path,
                node,
                depth,
                identity,
            }) => {
                if sh.control.state() == ControlState::Cancelling {
                    sh.release_pending();
                    break;
                }
                // パニックしても pending を取りこぼさず、ワーカーも継続する
                let guard = PendingGuard(&sh);
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    process_dir(&sh, path, node, depth, identity, worker_id, &mut buffers)
                }));
                drop(guard);
                if result.is_err() {
                    sh.record_error(Path::new("<internal>"), ScanErrorKind::WorkerPanicked, None);
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        let map = std::mem::take(&mut buffers.hardlinks);
        if !map.is_empty() {
            lock(&sh.worker_hardlinks).push(map);
        }
    }
    #[cfg(feature = "probe")]
    probe::flush_worker();
}

/// タスク完了時に pending を減算するガード (パニック時も Drop される)。
struct PendingGuard<'a>(&'a Shared);

impl Drop for PendingGuard<'_> {
    fn drop(&mut self) {
        self.0.release_pending();
    }
}

fn is_excluded(excludes: &[String], name: &OsStr) -> bool {
    if excludes.is_empty() {
        return false;
    }
    let s = name.to_string_lossy();
    excludes.iter().any(|pat| path::glob_match(pat, &s))
}

fn set_child_path(dst: &mut PathBuf, parent: &Path, name: &OsStr) {
    dst.clear();
    dst.push(parent);
    dst.push(name);
}

fn process_dir(
    sh: &Arc<Shared>,
    path: PathBuf,
    node: u32,
    depth: u16,
    parent_identity: IdentityScope,
    worker_id: usize,
    buffers: &mut WorkerBuffers,
) {
    #[cfg(not(feature = "probe"))]
    let _ = worker_id;
    // TUI 用の「現在のディレクトリ」表示。ディレクトリごとにロックと文字列
    // 確保をすると巨大な木で走査と競合するため、一定間隔でだけ更新する。
    let dirs = sh.progress.dirs.fetch_add(1, Ordering::Relaxed) + 1;
    if dirs == 1 || dirs % CURRENT_DIR_UPDATE_INTERVAL == 0 {
        let mut cur = lock(&sh.progress.current);
        *cur = path.to_string_lossy().into_owned();
    }
    let mut progress = PendingProgress::new(sh);

    sh.control.wait_if_paused();
    if sh.control.state() == ControlState::Cancelling {
        return;
    }

    let dir = &mut buffers.dir;
    let child_path_buf = &mut buffers.child_path;
    let names = &mut buffers.names;
    let batch = &mut buffers.batch;
    let hardlinks = &mut buffers.hardlinks;
    #[cfg(windows)]
    let win_dir = &mut buffers.win_dir;
    #[cfg(windows)]
    let _ = dir;
    names.clear();
    batch.clear();

    #[cfg(feature = "probe")]
    let open_start = probe::start();
    #[cfg(windows)]
    let mut rd = {
        let use_native = use_native_directory(&sh.cfg);
        let native = if use_native {
            DirReader::open_native(&path, win_dir)
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "network profile",
            ))
        };
        match native {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::Unsupported => {
                match DirReader::open_std(&path) {
                    Ok(rd) => rd,
                    Err(e) => {
                        sh.record_error(
                            &path,
                            ScanErrorKind::ReadDirFailed {
                                source: OsError::from_io(&e),
                            },
                            Some(node),
                        );
                        return;
                    }
                }
            }
            Err(e) => {
                sh.record_error(
                    &path,
                    ScanErrorKind::ReadDirFailed {
                        source: OsError::from_io(&e),
                    },
                    Some(node),
                );
                return;
            }
        }
    };
    #[cfg(not(windows))]
    let mut rd = match DirReader::open(&path, dir) {
        Ok(rd) => rd,
        Err(e) => {
            sh.record_error(
                &path,
                ScanErrorKind::ReadDirFailed {
                    source: OsError::from_io(&e),
                },
                Some(node),
            );
            return;
        }
    };
    #[cfg(feature = "probe")]
    probe::dir_open(open_start);

    loop {
        #[cfg(feature = "probe")]
        let readdir_start = probe::start();
        let next_entry = rd.next();
        #[cfg(feature = "probe")]
        probe::readdir(readdir_start);
        let Some(entry_result) = next_entry else {
            break;
        };
        if sh.control.state() == ControlState::Cancelling {
            break;
        }
        if sh.control.state() == ControlState::Paused {
            sh.control.wait_if_paused();
            if sh.control.state() == ControlState::Cancelling {
                break;
            }
        }
        // 巨大ディレクトリでもバッチを有界に保つ。上限に達していたら
        // ここまでの分を登録してから次のエントリへ進む。
        if (batch.len() >= BATCH_FLUSH_LIMIT || names.len() >= NAME_FLUSH_BYTES)
            && !sh.flush_batch(node, batch, names, hardlinks)
        {
            // ノード上限に達した (親の truncated は push_locked が立てる)。
            break;
        }
        #[cfg(test)]
        let entry_result = if readdir_fault::should_fail(&path) {
            Err(std::io::Error::other("injected readdir error"))
        } else {
            entry_result
        };
        let entry = match entry_result {
            Ok(entry) => entry,
            Err(e) => {
                // エントリ名は得られないため、列挙に失敗したディレクトリを記録する。
                // このエラーを無視すると、取得できなかった項目が無通知で欠落する。
                sh.record_error(
                    &path,
                    ScanErrorKind::ReaddirIterFailed {
                        source: OsError::from_io(&e),
                    },
                    Some(node),
                );
                continue;
            }
        };
        sh.pacer.acquire();
        progress.record_entry();
        #[cfg(feature = "probe")]
        probe::worker_entry(worker_id);

        let name = entry.name();
        if sh.cfg.skip_hidden && platform::is_hidden_name(name) {
            continue;
        }
        if is_excluded(&sh.cfg.excludes, name) {
            continue;
        }
        let mut kind = entry.kind();

        // Windows のローカル NTFS / ReFS / exFAT / FAT32 通常ファイルは、
        // 列挙時の情報だけで登録する。圧縮 / スパース / 再解析ポイントは
        // 従来経路でメタデータを確認する。
        #[cfg(windows)]
        if let Some(native) = entry.native() {
            // 共有ブロック集計ではパスとメタデータを使ってファイル単位の
            // 分類・extent 取得を行うため、ネイティブ高速経路を使わない。
            if kind.is_file()
                && !sh.cfg.shared_blocks
                && !native.is_reparse()
                && !platform::attributes_are_compressed_or_sparse(native.attributes)
            {
                if sh.cfg.max_depth.is_some_and(|m| depth + 1 > m) {
                    sh.mark_truncated(node);
                    continue;
                }
                if sh.cfg.skip_hidden
                    && platform::attributes_have_hidden_or_system(native.attributes)
                {
                    continue;
                }
                sh.add_file_native(
                    batch,
                    names,
                    name,
                    node,
                    depth + 1,
                    native,
                    parent_identity.allowed,
                    &mut progress,
                );
                continue;
            }
            // 通常のディレクトリも列挙時の属性・時刻だけで登録する。
            // 再解析ポイントと、メタデータや ID が必要な
            // オプション付き走査は従来経路で確認する。
            if kind.is_dir()
                && !native.is_reparse()
                && !sh.cfg.local_only
                && !sh.cfg.one_file_system
                && !sh.cfg.follow_links
            {
                if sh.cfg.max_depth.is_some_and(|m| depth + 1 > m) {
                    sh.mark_truncated(node);
                    continue;
                }
                if sh.cfg.skip_hidden
                    && platform::attributes_have_hidden_or_system(native.attributes)
                {
                    continue;
                }
                child_path_buf.clear();
                child_path_buf.push(&path);
                child_path_buf.push(name);
                if sh.cfg.skip_pseudo && path::is_pseudo_path(child_path_buf.as_path()) {
                    continue;
                }
                let child_identity = IdentityScope {
                    allowed: parent_identity.allowed && sh.cfg.collect_identity(),
                    volume: None,
                };
                let volume = None;
                if sh.dir_allowed(child_path_buf.as_path(), volume, false) {
                    let identity = if sh.cfg.collect_identity()
                        && parent_identity.allowed
                        && native.volume != 0
                        && native.file_id != 0
                    {
                        Some(NodeIdentity {
                            id: FileId::new(native.volume, native.file_id, native.file_id_source),
                            link_like: false,
                        })
                    } else {
                        None
                    };
                    if !sh.queue_dir(
                        node,
                        name,
                        child_path_buf.clone(),
                        depth + 1,
                        native.mtime,
                        identity,
                        child_identity,
                    ) {
                        break;
                    }
                    continue;
                }
            }
        }

        #[cfg(windows)]
        set_child_path(child_path_buf, &path, name);
        #[cfg(windows)]
        let metadata_path = child_path_buf.as_path();
        #[cfg(not(windows))]
        let metadata_path: &Path = Path::new("");
        #[cfg(windows)]
        let native_reparse = entry.native().is_some_and(|n| n.is_reparse());
        #[cfg(not(windows))]
        let native_reparse = false;
        let mut pre_md = None;
        if kind == EntryKind::Unknown || native_reparse {
            #[cfg(feature = "probe")]
            let meta_start = probe::start();
            let meta_result = entry.metadata(metadata_path);
            #[cfg(feature = "probe")]
            probe::meta(meta_start);
            match meta_result {
                Ok(md) => {
                    kind = EntryKind::from_metadata(&md);
                    pre_md = Some(md);
                }
                Err(e) => {
                    set_child_path(child_path_buf, &path, name);
                    sh.record_error(
                        child_path_buf.as_path(),
                        ScanErrorKind::FileTypeFailed {
                            source: OsError::from_io(&e),
                        },
                        Some(node),
                    );
                    continue;
                }
            }
        }

        // max_depth を超えるエントリ (ファイル・ディレクトリ・リンク) は作らない
        if sh.cfg.max_depth.is_some_and(|m| depth + 1 > m) {
            sh.mark_truncated(node);
            continue;
        }

        #[cfg(feature = "probe")]
        probe::meta_call();
        let md = match pre_md {
            Some(md) => md,
            None => {
                #[cfg(feature = "probe")]
                let meta_start = probe::start();
                let meta_result = entry.metadata(metadata_path);
                #[cfg(feature = "probe")]
                probe::meta(meta_start);
                match meta_result {
                    Ok(m) => m,
                    Err(e) => {
                        set_child_path(child_path_buf, &path, name);
                        sh.record_error(
                            child_path_buf.as_path(),
                            ScanErrorKind::MetadataFailed {
                                source: OsError::from_io(&e),
                            },
                            Some(node),
                        );
                        continue;
                    }
                }
            }
        };
        if sh.cfg.skip_hidden && platform::has_hidden_or_system_attribute(&md) {
            continue;
        }
        let is_reparse = platform::is_reparse_point(&md);

        if kind.is_dir() && !kind.is_symlink() && !is_reparse {
            #[cfg(not(windows))]
            set_child_path(child_path_buf, &path, name);
            if sh.cfg.skip_pseudo && path::is_pseudo_path(child_path_buf.as_path()) {
                continue;
            }
            let child_identity = sh.identity_scope(child_path_buf.as_path(), &md, parent_identity);
            let volume = child_identity.volume.or_else(|| {
                if sh.wants_volume(false) {
                    platform::volume_of(child_path_buf.as_path())
                } else {
                    None
                }
            });
            if !sh.dir_allowed(child_path_buf.as_path(), volume, false) {
                let id = sh.identity(&md, child_path_buf.as_path(), false, child_identity.allowed);
                batch.push((
                    names.push(name),
                    Node::blocked(node, depth + 1, platform::mtime_secs(&md)),
                    NO_HARDLINK,
                    id,
                    None,
                ));
                continue;
            }
            if sh.cfg.follow_links && !sh.mark_visited(&md, child_path_buf.as_path()) {
                let id = sh.identity(&md, child_path_buf.as_path(), false, child_identity.allowed);
                batch.push((
                    names.push(name),
                    Node::other(node, depth + 1, 0, md.len(), platform::mtime_secs(&md)),
                    NO_HARDLINK,
                    id,
                    None,
                ));
                continue;
            }
            let id = sh.identity(&md, child_path_buf.as_path(), false, child_identity.allowed);
            if !sh.queue_dir(
                node,
                name,
                child_path_buf.clone(),
                depth + 1,
                platform::mtime_secs(&md),
                id,
                child_identity,
            ) {
                break; // ノード上限、またはワーカー停止
            }
            continue;
        }

        if kind.is_file() {
            #[cfg(not(windows))]
            let needs_path = sh.cfg.shared_blocks || sh.cfg.collect_identity();
            #[cfg(all(not(windows), test))]
            let needs_path = needs_path || sh.cfg.fs_mock.is_some();
            #[cfg(not(windows))]
            if needs_path {
                set_child_path(child_path_buf, &path, name);
            }
            #[cfg(not(windows))]
            let file_path = if needs_path {
                child_path_buf.as_path()
            } else {
                Path::new("")
            };
            #[cfg(windows)]
            let file_path = child_path_buf.as_path();
            let child_identity = sh.identity_scope(file_path, &md, parent_identity);
            // ネイティブ列挙で取得した FileId を走査時の同一性として共有ブロック
            // 計測へ渡す。ReFS では 128-bit FileId がディレクトリ列挙時点で
            // 取得でき、後から開くハンドルとの照合に使える。
            #[cfg(windows)]
            let scan_id = entry.native().and_then(|native| {
                (native.volume != 0 && native.file_id != 0)
                    .then(|| FileId::new(native.volume, native.file_id, native.file_id_source))
            });
            #[cfg(not(windows))]
            let scan_id = None;
            sh.add_file(
                batch,
                names,
                name,
                node,
                depth + 1,
                &md,
                file_path,
                scan_id,
                None,
                child_identity.allowed,
                &mut progress,
                hardlinks,
            );
            continue;
        }

        // シンボリックリンク / 再解析ポイント (ジャンクション等) / 特殊ファイル
        // 既定では辿らない。辿るのは --follow-links 指定時のみ。
        // リンク自体は、リンクが存在する親ディレクトリのスコープで判定する。
        #[cfg(not(windows))]
        set_child_path(child_path_buf, &path, name);
        let leaf_id = sh.identity(
            &md,
            child_path_buf.as_path(),
            kind.is_symlink() || is_reparse,
            parent_identity.allowed,
        );
        let leaf = |names: &mut BatchNames| {
            (
                names.push(name),
                Node::other(node, depth + 1, 0, md.len(), platform::mtime_secs(&md)),
                NO_HARDLINK,
                leaf_id,
                None,
            )
        };
        if (kind.is_symlink() || is_reparse) && sh.cfg.follow_links {
            // 厳格モード (-x / --local-only) ではリンクを一切辿らない。
            // リンク先のメタデータ取得自体が別FS (ネットワーク等) への
            // アクセスになり得るため。
            if sh.cfg.local_only || sh.cfg.one_file_system {
                batch.push(leaf(names));
                continue;
            }
            // Windows: リンク先が別ドライブ/UNC なら辿らない (read_link は外部に触れない)
            #[cfg(windows)]
            if platform::link_leaves_volume(child_path_buf.as_path(), sh.root_drive) {
                batch.push(leaf(names));
                continue;
            }
            let volume = if sh.wants_volume(true) {
                platform::volume_of(child_path_buf.as_path())
            } else {
                None
            };
            if sh.link_cross_blocked(volume) {
                batch.push(leaf(names));
                continue;
            }
            match fs::metadata(child_path_buf.as_path()) {
                Ok(tmd) if tmd.is_dir() => {
                    if !sh.dir_allowed(child_path_buf.as_path(), volume, true) {
                        batch.push(leaf(names));
                        continue;
                    }
                    if !sh.mark_visited(&tmd, child_path_buf.as_path()) {
                        batch.push(leaf(names));
                        continue;
                    }
                    // リンク先は独立したファイルシステムとして分類する。
                    // リンク元の親ディレクトリの分類を継承しない。
                    let target_identity =
                        sh.identity_scope(child_path_buf.as_path(), &tmd, parent_identity);
                    let link_id =
                        sh.identity(&md, child_path_buf.as_path(), true, parent_identity.allowed);
                    if !sh.queue_dir(
                        node,
                        name,
                        child_path_buf.clone(),
                        depth + 1,
                        platform::mtime_secs(&tmd),
                        link_id,
                        target_identity,
                    ) {
                        break;
                    }
                }
                Ok(tmd) => {
                    // リンク先がファイルの場合も直接走査と同じフィルタ
                    // (min_size / クラウドプレースホルダ) を適用する。
                    // サイズはリンク先、削除時の ID はリンク自身を使う。
                    #[cfg(target_os = "linux")]
                    let tmd = super::meta::entry_metadata_from_std(&tmd);
                    let target_identity =
                        sh.identity_scope(child_path_buf.as_path(), &tmd, parent_identity);
                    let link_id =
                        sh.identity(&md, child_path_buf.as_path(), true, parent_identity.allowed);
                    sh.add_file(
                        batch,
                        names,
                        name,
                        node,
                        depth + 1,
                        &tmd,
                        child_path_buf.as_path(),
                        None,
                        link_id,
                        target_identity.allowed,
                        &mut progress,
                        hardlinks,
                    );
                }
                Err(e) => {
                    sh.record_error(
                        child_path_buf.as_path(),
                        ScanErrorKind::LinkTargetFailed {
                            source: OsError::from_io(&e),
                        },
                        Some(node),
                    );
                }
            }
        } else {
            batch.push(leaf(names));
        }
    }

    // 残りを登録する。上限超過で打ち切られていれば batch は空になっている。
    sh.flush_batch(node, batch, names, hardlinks);
}

/// 分類結果をキャッシュへ first-wins で格納する。
///
/// 同じ st_dev に対して複数ワーカーが同時に分類しても、先に格納された
/// `FsInfo` (class と local_only_network の組) を以後の全員が使う。
#[cfg(unix)]
fn store_fs_info(
    cache: &Mutex<HashMap<u64, platform::FsInfo>>,
    volume: u64,
    info: platform::FsInfo,
) -> platform::FsInfo {
    let mut cache = lock(cache);
    match cache.entry(volume) {
        Entry::Occupied(entry) => *entry.get(),
        Entry::Vacant(entry) => {
            entry.insert(info);
            info
        }
    }
}

impl Shared {
    /// バッチをツリーへ登録する。ノード上限に達した場合は false。
    ///
    /// Tree Mutex はバッチ単位で 1 回だけ取る。上限で打ち切った場合、
    /// 残りのバッチは破棄される (呼び出し元は走査を止める)。
    fn flush_batch(
        &self,
        parent: u32,
        batch: &mut Vec<PendingNode>,
        names: &mut BatchNames,
        hardlinks: &mut WorkerHardlinks,
    ) -> bool {
        if batch.is_empty() {
            names.clear();
            return true;
        }
        #[cfg(windows)]
        let mut links: Vec<HardlinkCandidate> = Vec::new();
        #[cfg(windows)]
        let mut links_128: Vec<HardlinkCandidate128> = Vec::new();
        #[cfg(not(windows))]
        let mut links: Vec<(u32, (u64, u128))> = Vec::new();
        let mut complete = true;
        #[cfg(feature = "probe")]
        probe::batch(batch.len());
        {
            let mut t = lock_tree(self);
            let max_nodes = self.max_nodes();
            let collect_identity = self.cfg.collect_identity();
            t.with_children_batch(parent, max_nodes, |children_batch| {
                children_batch.reserve(batch.len());
                children_batch.begin_name_batch(names.all());
                for (span, n, hardlink, identity, shared) in batch.drain(..) {
                    let own_alloc = n.total_alloc;
                    let name = names.bytes(span);
                    match children_batch.push_batch_item(span.start, name, n) {
                        Some(idx) => {
                            if collect_identity {
                                if let Some(identity) = identity {
                                    if identity.id.is_known() {
                                        children_batch.set_id(idx, identity.id, identity.link_like);
                                    }
                                }
                            }
                            #[cfg(windows)]
                            if !hardlink.is_none() {
                                let (volume, file_id) = hardlink.key();
                                if hardlink.file_id_hi == 0 {
                                    if let Ok(volume32) = u32::try_from(volume) {
                                        links.push(HardlinkCandidate::new(
                                            idx,
                                            (u64::from(volume32), hardlink.file_id_lo),
                                        ));
                                    } else {
                                        links_128.push(HardlinkCandidate128::new(
                                            idx,
                                            (volume, file_id),
                                        ));
                                    }
                                } else {
                                    links_128
                                        .push(HardlinkCandidate128::new(idx, (volume, file_id)));
                                }
                            }
                            #[cfg(not(windows))]
                            if let Some(key) = hardlink {
                                links.push((idx, key));
                            }
                            if let Some(shared) = shared {
                                let PendingShared {
                                    namespace,
                                    capability,
                                    ranges,
                                    status,
                                } = *shared;
                                lock(&self.shared_records).push(SharedRecord {
                                    node: idx,
                                    own_alloc,
                                    namespace,
                                    capability,
                                    ranges,
                                    status,
                                });
                            }
                        }
                        None => {
                            complete = false;
                            break;
                        }
                    }
                }
            });
        }
        if !links.is_empty() {
            #[cfg(not(windows))]
            {
                for (idx, key) in links {
                    if let Some(group) = hardlinks.get_mut(&key) {
                        group.nodes.push(idx);
                    }
                }
            }
            #[cfg(windows)]
            {
                let mut candidates = lock(&self.hardlink_candidates);
                candidates.extend(links);
            }
        }
        #[cfg(windows)]
        if !links_128.is_empty() {
            let mut candidates = lock(&self.hardlink_candidates_128);
            candidates.extend(links_128);
        }
        #[cfg(windows)]
        let _ = hardlinks;
        names.clear();
        complete
    }

    /// 未処理タスク数を 1 減らす。
    ///
    /// 0 への遷移を観測したスレッドだけが待機側を起こす。待機側は
    /// `done_mu` を保持して「pending の確認 → 待機」を行うため、
    /// 確認と待機の間に通知が割り込んでも起床は失われない。
    fn release_pending(&self) {
        if self.pending.fetch_sub(1, Ordering::AcqRel) == 1 {
            let _g = lock(&self.done_mu);
            self.done_cv.notify_all();
        }
    }

    /// 未処理タスクが 0 になるか、キャンセルされるまで待つ。
    ///
    /// 通常完了は通知で即座に戻る。キャンセルは `tick` ごとに状態を確認する
    /// (Control へ通知用の配線を増やさないためのタイムアウト方式)。
    /// 通知漏れでハングしないよう、タイムアウトは常に設定する。
    fn wait_done(&self, tick: Duration) {
        let mut g = lock(&self.done_mu);
        loop {
            if self.pending.load(Ordering::Acquire) == 0 {
                return;
            }
            let (next, res) = self
                .done_cv
                .wait_timeout(g, tick)
                .unwrap_or_else(|e| e.into_inner());
            g = next;
            if res.timed_out() && self.control.state() == ControlState::Cancelling {
                return;
            }
        }
    }

    /// ボリュームIDの取得が必要か (余計な stat を避ける)
    fn wants_volume(&self, is_link: bool) -> bool {
        self.cfg.one_file_system
            || self.cfg.local_only
            || (is_link && (self.cfg.network || cfg!(windows)))
    }

    /// メタデータから得たボリュームID。テストではモックで差し替える。
    #[cfg(unix)]
    fn fs_volume<M: UnixMeta + ?Sized>(&self, path: &Path, md: &M) -> Option<u64> {
        #[cfg(test)]
        if let Some(mock) = self.cfg.fs_mock {
            return (mock.volume)(path);
        }
        let _ = path;
        platform::metadata_volume(md)
    }

    /// ボリューム単位でファイルシステム分類をキャッシュする。
    ///
    /// st_dev はマウントポイントの一意な識別子ではないが、同じ st_dev は
    /// 同じファイルシステム実体を指すため、bind mount を含めて分類を共有できる。
    #[cfg(unix)]
    fn fs_info(&self, path: &Path, volume: Option<u64>) -> platform::FsInfo {
        if let Some(vol) = volume {
            if let Some(info) = lock(&self.fs_class_cache).get(&vol).copied() {
                return info;
            }
        }
        // 分類はロック外で行う。結果の格納は first-wins。
        let info = self.classify_fs_path(path);
        if let Some(vol) = volume {
            store_fs_info(&self.fs_class_cache, vol, info)
        } else {
            info
        }
    }

    #[cfg(unix)]
    fn classify_fs_path(&self, path: &Path) -> platform::FsInfo {
        #[cfg(test)]
        if let Some(mock) = self.cfg.fs_mock {
            return (mock.info)(path);
        }
        platform::classify_fs(path)
    }

    /// 共有ブロックの状態を重複なく記録する。
    fn record_shared_status(&self, status: SharedBlockStatus) {
        let mut statuses = lock(&self.shared_statuses);
        if !statuses.contains(&status) {
            statuses.push(status);
        }
    }

    #[cfg(target_os = "linux")]
    fn collect_shared(
        &self,
        path: &Path,
        md: &EntryMetadata,
        own_alloc: u64,
    ) -> Option<Box<PendingShared>> {
        let volume = platform::metadata_volume(md)?;
        let info = {
            let mut cache = lock(&self.shared_fs_cache);
            if let Some(info) = cache.get(&volume) {
                *info
            } else {
                let info = linux::classify_fs(path, md);
                cache.insert(volume, info);
                info
            }
        };
        let Some(fs) = info else {
            self.record_shared_status(SharedBlockStatus::UnsupportedFilesystem);
            return None;
        };

        let (ranges, status) = match fs.capability {
            SharedCapability::CannotShare => (Vec::new(), None),
            SharedCapability::CanShare | SharedCapability::Optional
                if fs.comparability == AddressSpaceComparability::Verified =>
            {
                match linux::collect_file_ranges(
                    path,
                    md,
                    &fs,
                    own_alloc,
                    SharedBlockLimits::default().max_ranges_per_file,
                ) {
                    Ok(collected) => {
                        let mut ranges = collected.ranges;
                        let max_total = SharedBlockLimits::default().max_total_memory
                            / std::mem::size_of::<SharedRange>();
                        let used = self
                            .shared_range_count
                            .fetch_add(ranges.len(), Ordering::Relaxed);
                        if used.saturating_add(ranges.len()) > max_total {
                            // 容量も解放して上限を超えて保持しない。
                            ranges = Vec::new();
                            (ranges, Some(SharedBlockStatus::ResourceLimitExceeded))
                        } else {
                            (ranges, None)
                        }
                    }
                    Err(status) => (Vec::new(), Some(status)),
                }
            }
            _ => (Vec::new(), Some(SharedBlockStatus::UnverifiedAddressSpace)),
        };
        Some(Box::new(PendingShared {
            namespace: fs.namespace,
            capability: fs.capability,
            ranges,
            status,
        }))
    }

    #[cfg(windows)]
    fn collect_shared(
        &self,
        path: &Path,
        md: &EntryMetadata,
        own_alloc: u64,
        scan_id: Option<FileId>,
    ) -> Option<Box<PendingShared>> {
        let limits = SharedBlockLimits::default();
        let collected =
            windows::collect_shared_file(path, md, scan_id, own_alloc, limits.max_ranges_per_file);
        Some(self.finish_shared_collected(collected, limits))
    }

    #[cfg(windows)]
    fn collect_shared_with_open(
        &self,
        path: &Path,
        md: &Metadata,
        own_alloc: u64,
        scan_id: Option<FileId>,
        file: &mut platform::OpenedMetadataFile,
    ) -> Box<PendingShared> {
        let limits = SharedBlockLimits::default();
        let collected = windows::collect_shared_file_with_open(
            path,
            md,
            scan_id,
            own_alloc,
            limits.max_ranges_per_file,
            file,
        );
        self.finish_shared_collected(collected, limits)
    }

    #[cfg(windows)]
    fn finish_shared_collected(
        &self,
        collected: windows::WindowsCollected,
        limits: SharedBlockLimits,
    ) -> Box<PendingShared> {
        let mut ranges = collected.ranges;
        let mut status = collected.status;
        if !ranges.is_empty() {
            let max_total = limits.max_total_memory / std::mem::size_of::<SharedRange>();
            let used = self
                .shared_range_count
                .fetch_add(ranges.len(), Ordering::Relaxed);
            if used.saturating_add(ranges.len()) > max_total {
                // 容量も解放して上限を超えて保持しない。
                ranges = Vec::new();
                status = Some(SharedBlockStatus::ResourceLimitExceeded);
            }
        }
        Box::new(PendingShared {
            namespace: collected.namespace,
            capability: collected.capability,
            ranges,
            status,
        })
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    fn collect_shared(
        &self,
        _path: &Path,
        _md: &EntryMetadata,
        _own_alloc: u64,
    ) -> Option<Box<PendingShared>> {
        self.record_shared_status(SharedBlockStatus::UnsupportedPlatform);
        None
    }

    /// 子ノードの ID 収集スコープを決める。
    ///
    /// - 同じ st_dev なら親の許可状態を継承
    /// - 異なる st_dev なら分類し、Local のときだけ許可
    /// - 親が不許可なら分類せず不許可を継承
    #[cfg(unix)]
    fn identity_scope<M: UnixMeta + ?Sized>(
        &self,
        path: &Path,
        md: &M,
        parent: IdentityScope,
    ) -> IdentityScope {
        let volume = self.fs_volume(path, md);
        if !self.cfg.collect_identity() || !parent.allowed {
            return IdentityScope {
                allowed: false,
                volume,
            };
        }
        let allowed = match (parent.volume, volume) {
            (Some(a), Some(b)) if a == b => true,
            _ => self.fs_info(path, volume).class == platform::FsClass::Local,
        };
        IdentityScope { allowed, volume }
    }

    #[cfg(not(unix))]
    fn identity_scope(
        &self,
        _path: &Path,
        _md: &EntryMetadata,
        parent: IdentityScope,
    ) -> IdentityScope {
        IdentityScope {
            allowed: parent.allowed && self.cfg.collect_identity(),
            volume: None,
        }
    }

    /// ルートのスコープ。ルートの分類に失敗した場合は安全側で不許可。
    #[cfg(unix)]
    fn root_identity_scope(&self, path: &Path, md: Option<&Metadata>) -> IdentityScope {
        let volume = md.and_then(|m| self.fs_volume(path, m));
        if !self.cfg.collect_identity() || md.is_none() {
            return IdentityScope {
                allowed: false,
                volume,
            };
        }
        let info = self.fs_info(path, volume);
        IdentityScope {
            allowed: info.class == platform::FsClass::Local,
            volume,
        }
    }

    #[cfg(not(unix))]
    fn root_identity_scope(&self, _path: &Path, _md: Option<&Metadata>) -> IdentityScope {
        IdentityScope {
            allowed: self.cfg.collect_identity(),
            volume: None,
        }
    }

    /// このディレクトリへ入ってよいか。
    ///
    /// - `--local-only`: ネットワークFS (Unix) / ルートと異なるボリューム (Windows) を除外
    /// - `-x`: ルートと同一ボリュームのみ
    /// - リンク追従: `-x` / `--local-only` / network / Windows では越境しない
    fn dir_allowed(&self, child: &Path, volume: Option<u64>, is_link: bool) -> bool {
        #[cfg(windows)]
        let _ = child;
        if self.cfg.local_only {
            #[cfg(windows)]
            if !same_volume(self.root_volume, volume) {
                return false;
            }
            #[cfg(not(windows))]
            {
                // 既存の --local-only 挙動を維持するため、ID 分類とは別の
                // local_only_network を使う。
                if self.fs_info(child, volume).local_only_network {
                    return false;
                }
            }
        }
        if self.cfg.one_file_system && !same_volume(self.root_volume, volume) {
            return false;
        }
        if is_link {
            let restrict = self.cfg.one_file_system
                || self.cfg.local_only
                || self.cfg.network
                || cfg!(windows);
            if restrict && !same_volume(self.root_volume, volume) {
                return false;
            }
        }
        true
    }

    /// リンク先がルートのボリュームを越えるため辿らない設定か。
    fn link_cross_blocked(&self, volume: Option<u64>) -> bool {
        link_cross_blocked_for(&self.cfg, self.root_volume, volume)
    }

    /// リンク追従時の重複・循環検出。初出なら true。
    #[cfg(unix)]
    fn mark_visited<M: UnixMeta + ?Sized>(&self, md: &M, path: &Path) -> bool {
        match platform::dir_key(md, path) {
            Some(k) => lock(&self.visited).insert(k),
            None => true,
        }
    }

    #[cfg(not(unix))]
    fn mark_visited(&self, md: &EntryMetadata, path: &Path) -> bool {
        match platform::dir_key(md, path) {
            Some(k) => lock(&self.visited).insert(k),
            None => true,
        }
    }

    /// ハードリンク判定が必要か。Windows のネットワークプロファイルでは
    /// 追加のネットワーク往復 (ハンドルオープン) を避けるため省略する。
    fn want_hardlink(&self) -> bool {
        !(self.cfg.network && cfg!(windows))
    }

    /// 削除時の同一性検証用 ID。要求されていない、またはスコープ外なら None。
    #[cfg(unix)]
    fn identity<M: UnixMeta + ?Sized>(
        &self,
        md: &M,
        path: &Path,
        link_like: bool,
        allowed: bool,
    ) -> Option<NodeIdentity> {
        if !self.cfg.collect_identity() || !allowed {
            return None;
        }
        platform::file_id(md, path, link_like).map(|id| NodeIdentity { id, link_like })
    }

    #[cfg(not(unix))]
    fn identity(
        &self,
        md: &EntryMetadata,
        path: &Path,
        link_like: bool,
        allowed: bool,
    ) -> Option<NodeIdentity> {
        if !self.cfg.collect_identity() || !allowed {
            return None;
        }
        platform::file_id(md, path, link_like).map(|id| NodeIdentity { id, link_like })
    }

    /// Windows のネイティブ列挙で得た通常ファイルをバッチへ追加する。
    ///
    /// NTFS の割当サイズは従来の `GetCompressedFileSizeW` 相当に合わせて
    /// 論理サイズを使う。ReFS / exFAT / FAT32 はクラスタ丸めを含む
    /// 列挙時の実割当を使う。
    /// 圧縮 / スパースは呼び出し側で従来経路へ回す。
    #[cfg(windows)]
    #[allow(clippy::too_many_arguments)]
    fn add_file_native(
        &self,
        batch: &mut Vec<PendingNode>,
        names: &mut BatchNames,
        name: &OsStr,
        parent: u32,
        depth: u16,
        entry: &NativeEntry,
        identity_allowed: bool,
        progress: &mut PendingProgress<'_>,
    ) -> bool {
        let logical = entry.logical_size;
        let allocated = entry.allocated_size();
        if logical < self.cfg.min_size {
            return false;
        }
        if self.cfg.skip_cloud_placeholders
            && platform::attributes_are_cloud_placeholder(entry.attributes)
        {
            return false;
        }
        let collect_alloc = self.cfg.want_allocated || (cfg!(windows) && !self.cfg.network);
        // ハードリンクの実体キーは全ファイルで候補に残し、走査後に重複だけを
        // まとめる。0 B は割当 0 なので候補にしない。
        let hardlink = if self.want_hardlink()
            && collect_alloc
            && logical > 0
            && entry.file_id != 0
            && entry.volume != 0
        {
            PendingHardlink::new((entry.volume, entry.file_id))
        } else {
            PendingHardlink::NONE
        };
        // 削除用 ID は割当 0 でも収集する。ハードリンク候補とは条件が異なる。
        let identity = if self.cfg.collect_identity()
            && identity_allowed
            && entry.file_id != 0
            && entry.volume != 0
        {
            Some(NodeIdentity {
                id: FileId::new(entry.volume, entry.file_id, entry.file_id_source),
                link_like: false,
            })
        } else {
            None
        };
        batch.push((
            names.push(name),
            Node::file(parent, depth, allocated, logical, entry.mtime),
            hardlink,
            identity,
            None,
        ));
        progress.record_file(allocated, logical);
        true
    }

    /// ファイルノードをバッチへ追加する。min_size とクラウドプレースホルダ
    /// 除外を適用し、ハードリンクの重複計上もここで処理する。
    /// 追加した場合は true を返す。
    #[allow(clippy::too_many_arguments)]
    fn add_file(
        &self,
        batch: &mut Vec<PendingNode>,
        names: &mut BatchNames,
        name: &OsStr,
        parent: u32,
        depth: u16,
        md: &EntryMetadata,
        path: &Path,
        scan_id: Option<FileId>,
        id_override: Option<NodeIdentity>,
        identity_allowed: bool,
        progress: &mut PendingProgress<'_>,
        hardlinks: &mut WorkerHardlinks,
    ) -> bool {
        #[cfg(windows)]
        let _ = hardlinks;
        #[cfg(not(windows))]
        let _ = scan_id;
        let logical = md.len();
        if logical < self.cfg.min_size {
            return false;
        }
        if self.cfg.skip_cloud_placeholders && platform::is_cloud_placeholder(md) {
            return false;
        }
        // 割当サイズとハードリンクキー (Windows では 1 回のハンドルオープンで両方)。
        // Windows ローカルでは表示が logical でも allocated を取得しておく。
        // そうしないと TUI の「ディスク使用量」切替や JSON の allocated が
        // 見かけのサイズになってしまう。ネットワークでは余計な往復を避ける。
        let collect_alloc = self.cfg.want_allocated || (cfg!(windows) && !self.cfg.network);
        // リンク自身の ID (id_override) は親スコープで決まるが、リンク先の
        // ファイル ID はリンク先のスコープでのみ収集する。
        let collect_own_identity = self.cfg.collect_identity() && identity_allowed;
        #[cfg(feature = "probe")]
        let size_info_start = probe::start();
        #[cfg(windows)]
        let (info, shared_handle) = if self.cfg.shared_blocks {
            platform::file_size_info_with_open(
                md,
                path,
                collect_alloc,
                self.want_hardlink(),
                collect_own_identity,
                |info, file| {
                    if info.alloc > 0 && info.alloc_exact {
                        Some(self.collect_shared_with_open(path, md, info.alloc, scan_id, file))
                    } else {
                        None
                    }
                },
            )
        } else {
            (
                platform::file_size_info(
                    md,
                    path,
                    collect_alloc,
                    self.want_hardlink(),
                    collect_own_identity,
                ),
                None,
            )
        };
        #[cfg(not(windows))]
        let info = platform::file_size_info(
            md,
            path,
            collect_alloc,
            self.want_hardlink(),
            collect_own_identity,
        );
        #[cfg(feature = "probe")]
        probe::meta(size_info_start);
        if collect_alloc && !info.alloc_exact {
            self.record_error(path, ScanErrorKind::AllocatedUnavailable, Some(parent));
        }
        let own_alloc = match info.hardlink {
            Some(key) => {
                #[cfg(not(windows))]
                {
                    let group = hardlinks.entry(key).or_insert_with(|| HardlinkGroup {
                        counted: false,
                        nodes: Vec::new(),
                    });
                    if group.counted {
                        0 // 既に計上済みの実体
                    } else {
                        group.counted = true;
                        info.alloc
                    }
                }
                #[cfg(windows)]
                {
                    // 重複排除は走査後に FileId の重複で行う。
                    let _ = key;
                    info.alloc
                }
            }
            None => info.alloc,
        };
        let identity = if self.cfg.collect_identity() {
            id_override.or_else(|| {
                if collect_own_identity {
                    info.id.map(|id| NodeIdentity {
                        id,
                        link_like: false,
                    })
                } else {
                    None
                }
            })
        } else {
            None
        };
        let shared = if self.cfg.shared_blocks && own_alloc > 0 && info.alloc_exact {
            #[cfg(windows)]
            {
                match shared_handle {
                    Some(shared) => shared,
                    None => self.collect_shared(path, md, own_alloc, scan_id),
                }
            }
            #[cfg(not(windows))]
            {
                self.collect_shared(path, md, own_alloc)
            }
        } else if self.cfg.shared_blocks && !info.alloc_exact {
            self.record_shared_status(SharedBlockStatus::AllocatedUnavailable);
            None
        } else {
            None
        };
        let hardlink = pending_hardlink(info.hardlink);
        batch.push((
            names.push(name),
            Node::file(parent, depth, own_alloc, logical, platform::mtime_secs(md)),
            hardlink,
            identity,
            shared,
        ));
        progress.record_file(own_alloc, logical);
        true
    }

    /// ディレクトリノードを登録して走査タスクを投入する。
    /// ノード上限に達した、またはワーカーが停止した場合は false。
    #[allow(clippy::too_many_arguments)]
    fn queue_dir(
        &self,
        parent: u32,
        name: &OsStr,
        path: PathBuf,
        depth: u16,
        mtime: i64,
        identity: Option<NodeIdentity>,
        scope: IdentityScope,
    ) -> bool {
        let idx = {
            let mut t = lock_tree(self);
            match self.push_locked(&mut t, parent, name, Node::dir(parent, depth, mtime)) {
                Some(i) => {
                    // identity はリンク自身のスコープで既に判定済み。
                    // リンク先のスコープ (scope) が不許可でも、ローカル上の
                    // リンク自身の ID は保持できる。
                    if self.cfg.collect_identity() {
                        if let Some(identity) = identity {
                            if identity.id.is_known() {
                                t.set_id(i, identity.id, identity.link_like);
                            }
                        }
                    }
                    i
                }
                None => return false,
            }
        };
        let pending = self.pending.fetch_add(1, Ordering::Release) + 1;
        #[cfg(feature = "probe")]
        probe::pending(pending);
        #[cfg(not(feature = "probe"))]
        let _ = pending;
        if self
            .tx
            .send(Msg::Dir {
                path,
                node: idx,
                depth,
                identity: scope,
            })
            .is_err()
        {
            self.release_pending();
            return false;
        }
        true
    }

    fn push_locked(&self, t: &mut Tree, parent: u32, name: &OsStr, n: Node) -> Option<u32> {
        t.push_child_capped(parent, name, n, self.max_nodes())
    }

    fn max_nodes(&self) -> u64 {
        if self.cfg.max_nodes == 0 {
            u64::MAX
        } else {
            self.cfg.max_nodes
        }
    }

    fn mark_truncated(&self, node: u32) {
        self.truncated.store(true, Ordering::Relaxed);
        let mut t = lock_tree(self);
        t.mark_truncated(node);
    }

    fn record_error(&self, path: &Path, kind: ScanErrorKind, node: Option<u32>) {
        self.progress.errors.fetch_add(1, Ordering::Relaxed);
        {
            let mut v = lock(&self.errors);
            if v.len() < MAX_RECORDED_ERRORS {
                v.push(ScanError {
                    path: path.to_string_lossy().into_owned(),
                    kind,
                });
            }
        }
        if let Some(n) = node {
            let mut t = lock_tree(self);
            t.nodes[n as usize].err_count += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::scan::node::NodeKind;
    use tempfile::tempdir;

    fn cfg(root: &Path) -> EngineConfig {
        EngineConfig {
            root: root.to_path_buf(),
            follow_links: false,
            one_file_system: false,
            excludes: Vec::new(),
            skip_hidden: false,
            min_size: 0,
            max_depth: None,
            max_nodes: MAX_NODES_DEFAULT,
            threads: 1,
            rate_limit: 0,
            skip_cloud_placeholders: false,
            want_allocated: true,
            shared_blocks: false,
            want_identity: false,
            skip_pseudo: false,
            network: false,
            root_is_network: false,
            allow_network_delete: false,
            local_only: false,
            fs_mock: None,
        }
    }

    #[test]
    fn volume_comparison_requires_known_values() {
        assert!(same_volume(Some(1), Some(1)));
        assert!(!same_volume(Some(1), Some(2)));
        assert!(!same_volume(None, Some(1)));
        assert!(!same_volume(Some(1), None));
        assert!(!same_volume(None, None));
    }

    #[cfg(windows)]
    #[test]
    fn native_directory_is_disabled_for_network_profiles() {
        let dir = tempdir().unwrap();
        let mut c = cfg(dir.path());
        c.network = false;
        c.root_is_network = false;
        assert!(use_native_directory(&c));

        c.network = true;
        assert!(!use_native_directory(&c));

        c.network = false;
        c.root_is_network = true;
        assert!(!use_native_directory(&c));
    }

    #[test]
    fn delete_capabilities_use_actual_network_root_not_profile() {
        use crate::delete::capability::{DeleteOperation, OperationPolicy};

        let dir = tempdir().unwrap();
        let mut c = cfg(dir.path());
        c.want_identity = true;

        let local = c.delete_capabilities();
        assert_eq!(
            local.scope,
            crate::delete::capability::CapabilityScope::LocalVolume
        );
        assert!(local.allows(DeleteOperation::File));
        assert!(local.allows(DeleteOperation::EmptyDir));
        assert!(c.collect_identity());

        // 性能プロファイルが network でも、実際のルートがローカルなら
        // 削除能力と ID 収集はローカルのまま。
        c.network = true;
        assert_eq!(
            c.delete_capabilities().scope,
            crate::delete::capability::CapabilityScope::LocalVolume
        );
        assert!(c.delete_capabilities().allows(DeleteOperation::File));
        assert!(c.collect_identity());

        c.network = false;
        c.root_is_network = true;
        let network = c.delete_capabilities();
        assert_eq!(
            network.scope,
            crate::delete::capability::CapabilityScope::NetworkShare
        );
        assert_eq!(network.file_delete, OperationPolicy::Denied);
        assert_eq!(network.empty_dir_delete, OperationPolicy::Denied);
        assert!(!network.allows(DeleteOperation::File));
        assert!(!network.allows(DeleteOperation::EmptyDir));
        assert!(!c.collect_identity());

        // 明示 opt-in 時だけサーバー権限に委ねる能力になり、ID を収集する。
        c.allow_network_delete = true;
        let network = c.delete_capabilities();
        assert_eq!(
            network.identity_trust,
            crate::delete::capability::IdentityTrust::ServerEnforced
        );
        assert!(network.allows(DeleteOperation::File));
        assert!(network.allows(DeleteOperation::EmptyDir));
        assert!(c.collect_identity());
    }

    #[cfg(windows)]
    #[test]
    fn windows_link_cross_blocks_other_volumes() {
        let dir = tempdir().unwrap();
        let mut c = cfg(dir.path());
        c.one_file_system = false;
        c.local_only = false;
        c.network = false;

        assert!(!link_cross_blocked_for(&c, Some(1), Some(1)));
        assert!(link_cross_blocked_for(&c, Some(1), Some(2)));
        assert!(link_cross_blocked_for(&c, None, Some(1)));
        assert!(link_cross_blocked_for(&c, Some(1), None));
    }

    #[cfg(unix)]
    #[test]
    fn fs_cache_first_classification_wins_for_same_volume() {
        let cache = Mutex::new(HashMap::new());
        let first = platform::FsInfo {
            class: platform::FsClass::Local,
            local_only_network: false,
        };
        let second = platform::FsInfo {
            class: platform::FsClass::Network,
            local_only_network: true,
        };

        assert_eq!(store_fs_info(&cache, 10, first), first);
        assert_eq!(store_fs_info(&cache, 10, second), first);
        assert_eq!(lock(&cache).get(&10).copied(), Some(first));
    }

    #[cfg(unix)]
    #[test]
    fn fs_cache_unknown_false_is_kept_first() {
        let cache = Mutex::new(HashMap::new());
        let failed = platform::FsInfo {
            class: platform::FsClass::Unknown,
            local_only_network: false,
        };
        let later = platform::FsInfo {
            class: platform::FsClass::Local,
            local_only_network: false,
        };

        assert_eq!(store_fs_info(&cache, 11, failed), failed);
        assert_eq!(store_fs_info(&cache, 11, later), failed);
        assert_eq!(lock(&cache).get(&11).copied(), Some(failed));
    }

    #[cfg(unix)]
    #[test]
    fn fs_cache_keeps_class_and_local_only_combination_intact() {
        let cache = Mutex::new(HashMap::new());
        // 実装上は Local + true は通常現れないが、キャッシュが class と
        // local_only_network を別々に混ぜないことを確認する。
        let first = platform::FsInfo {
            class: platform::FsClass::Local,
            local_only_network: true,
        };
        let second = platform::FsInfo {
            class: platform::FsClass::Network,
            local_only_network: false,
        };

        assert_eq!(store_fs_info(&cache, 12, first), first);
        assert_eq!(store_fs_info(&cache, 12, second), first);
        assert_eq!(lock(&cache).get(&12).copied(), Some(first));
    }

    #[cfg(unix)]
    #[test]
    fn same_volume_uses_first_fs_info_for_different_paths() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("root");
        fs::create_dir_all(root.join("samevol-a")).unwrap();
        fs::create_dir_all(root.join("samevol-b")).unwrap();
        fs::write(root.join("samevol-a/a.txt"), b"a").unwrap();
        fs::write(root.join("samevol-b/b.txt"), b"b").unwrap();

        let mut c = cfg(&root);
        c.want_identity = true;
        c.threads = 1;
        c.fs_mock = mock_fs();
        let out = run(c, Arc::new(Progress::new()), Arc::new(Control::new()));

        let a = find_node(&out, &["samevol-a"]).unwrap();
        let b = find_node(&out, &["samevol-b"]).unwrap();
        assert_eq!(
            out.tree.id(a).is_known(),
            out.tree.id(b).is_known(),
            "same st_dev must use the same first FsInfo"
        );
        let af = find_node(&out, &["samevol-a", "a.txt"]).unwrap();
        let bf = find_node(&out, &["samevol-b", "b.txt"]).unwrap();
        assert_eq!(
            out.tree.id(af).is_known(),
            out.tree.id(bf).is_known(),
            "descendants must inherit the same FsInfo"
        );
    }

    #[cfg(unix)]
    fn path_has_prefix(path: &Path, prefix: &str) -> bool {
        path.components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with(prefix))
    }

    #[cfg(unix)]
    fn mock_fs_info(path: &Path) -> platform::FsInfo {
        if path_has_prefix(path, "recover") {
            // ネットワーク配下にあるローカルマウント。親が不許可なので
            // 子孫は再許可されないことを確認する。
            platform::FsInfo {
                class: platform::FsClass::Local,
                local_only_network: false,
            }
        } else if path_has_prefix(path, "net") || path_has_prefix(path, "to_net") {
            platform::FsInfo {
                class: platform::FsClass::Network,
                local_only_network: true,
            }
        } else if path_has_prefix(path, "fuse") {
            platform::FsInfo {
                class: platform::FsClass::Unknown,
                local_only_network: true,
            }
        } else if path_has_prefix(path, "unknown") {
            platform::FsInfo {
                class: platform::FsClass::Unknown,
                local_only_network: false,
            }
        } else if path_has_prefix(path, "samevol-a") {
            platform::FsInfo {
                class: platform::FsClass::Local,
                local_only_network: false,
            }
        } else if path_has_prefix(path, "samevol-b") {
            platform::FsInfo {
                class: platform::FsClass::Network,
                local_only_network: true,
            }
        } else {
            platform::FsInfo {
                class: platform::FsClass::Local,
                local_only_network: false,
            }
        }
    }

    #[cfg(unix)]
    fn mock_fs_volume(path: &Path) -> Option<u64> {
        if path_has_prefix(path, "recover") || path_has_prefix(path, "localmount") {
            Some(3)
        } else if path_has_prefix(path, "net") || path_has_prefix(path, "to_net") {
            Some(2)
        } else if path_has_prefix(path, "fuse") {
            Some(5)
        } else if path_has_prefix(path, "unknown") {
            Some(4)
        } else if path_has_prefix(path, "samevol-a") || path_has_prefix(path, "samevol-b") {
            Some(6)
        } else {
            Some(1)
        }
    }

    #[cfg(unix)]
    fn mock_fs() -> Option<FsMock> {
        Some(FsMock {
            volume: mock_fs_volume,
            info: mock_fs_info,
        })
    }

    fn find_node(out: &ScanOutcome, names: &[&str]) -> Option<u32> {
        let mut cur = out.tree.root;
        for name in names {
            cur = out
                .tree
                .children(cur)
                .iter()
                .copied()
                .find(|&i| out.tree.name(i).to_string_lossy() == *name)?;
        }
        Some(cur)
    }

    #[cfg(unix)]
    fn assert_unknown(out: &ScanOutcome, names: &[&str]) {
        let idx = find_node(out, names).unwrap_or_else(|| panic!("node {names:?}"));
        assert_eq!(
            out.tree.id(idx),
            FileId::UNKNOWN,
            "ID must be UNKNOWN: {names:?}"
        );
    }

    #[cfg(unix)]
    fn assert_known(out: &ScanOutcome, names: &[&str]) {
        let idx = find_node(out, names).unwrap_or_else(|| panic!("node {names:?}"));
        assert!(out.tree.id(idx).is_known(), "ID must be known: {names:?}");
    }

    fn wait_until(mut f: impl FnMut() -> bool, timeout: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn control_transitions_keep_cancel_winning() {
        let c = Control::new();
        assert_eq!(c.state(), ControlState::Running);
        c.pause();
        assert_eq!(c.state(), ControlState::Paused);
        c.resume();
        assert_eq!(c.state(), ControlState::Running);
        c.pause();
        c.cancel();
        assert_eq!(c.state(), ControlState::Cancelling);
        // キャンセル後に resume / pause しても Running には戻らない。
        c.resume();
        assert_eq!(c.state(), ControlState::Cancelling);
        c.pause();
        assert_eq!(c.state(), ControlState::Cancelling);
    }

    #[test]
    fn paused_duration_excludes_resumed_time() {
        let c = Control::new();
        assert_eq!(c.paused_duration(), Duration::ZERO);
        assert_eq!(
            c.active_elapsed(Duration::from_secs(10)),
            Duration::from_secs(10)
        );

        c.pause();
        std::thread::sleep(Duration::from_millis(30));
        let during = c.paused_duration();
        assert!(during >= Duration::from_millis(15), "{during:?}");
        assert!(c.active_elapsed(Duration::from_secs(10)) < Duration::from_secs(10));

        c.resume();
        let after_resume = c.paused_duration();
        assert!(after_resume >= during);
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(c.paused_duration(), after_resume);

        // 再停止すると加算され、キャンセルで止まる。
        c.pause();
        std::thread::sleep(Duration::from_millis(15));
        assert!(c.paused_duration() > after_resume);
        c.cancel();
        let after_cancel = c.paused_duration();
        std::thread::sleep(Duration::from_millis(15));
        assert_eq!(c.paused_duration(), after_cancel);
    }

    #[test]
    fn cancel_releases_paused_waiter() {
        let c = Arc::new(Control::new());
        c.pause();
        let (tx, rx) = std::sync::mpsc::channel();
        let waiter = c.clone();
        let h = std::thread::spawn(move || {
            waiter.wait_if_paused();
            let _ = tx.send(());
        });
        // 再開もキャンセルもしていないので待機したまま。
        assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
        c.cancel();
        rx.recv_timeout(Duration::from_secs(2))
            .expect("cancel で待機が解除される");
        h.join().unwrap();
    }

    #[test]
    fn cancel_stops_scan_promptly() {
        let dir = tempdir().unwrap();
        for i in 0..200 {
            fs::write(dir.path().join(format!("f{i}")), b"x").unwrap();
        }

        let mut c = cfg(dir.path());
        c.threads = 2;
        // 走査を意図的に遅くして、キャンセルがポーリング待ちにならないことを見る。
        c.rate_limit = 50;
        let progress = Arc::new(Progress::new());
        let control = Arc::new(Control::new());
        let p = progress.clone();
        let ctl = control.clone();
        let handle = std::thread::spawn(move || run(c, p, ctl));

        assert!(
            wait_until(
                || progress.entries.load(Ordering::Relaxed) > 0,
                Duration::from_secs(2)
            ),
            "走査が開始されませんでした"
        );

        let start = Instant::now();
        control.cancel();
        let out = handle.join().unwrap();
        assert!(out.cancelled);
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "キャンセルから復帰まで {:?} かかりました",
            start.elapsed()
        );
    }

    #[test]
    fn huge_directory_is_flushed_in_batches_without_losing_nodes() {
        let dir = tempdir().unwrap();
        let total = 200u32;
        for i in 0..total {
            fs::write(dir.path().join(format!("f{i:04}")), b"x").unwrap();
        }
        let out = run(
            cfg(dir.path()),
            Arc::new(Progress::new()),
            Arc::new(Control::new()),
        );
        assert!(!out.cancelled);
        assert!(!out.truncated);
        let root = out.tree.node(out.tree.root);
        assert_eq!(
            out.tree.children(out.tree.root).len(),
            total as usize,
            "全ファイルが登録される"
        );
        assert_eq!(u64::from(root.file_count), u64::from(total));
        assert_eq!(out.entries, u64::from(total));
        assert_eq!(out.bytes_logical, u64::from(total));
        assert_eq!(out.bytes_alloc, root.total_alloc);
        // 途中 flush で同じノードが二重登録されていないこと。
        let mut seen = out.tree.children(out.tree.root).to_vec();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), total as usize);
    }

    #[test]
    fn batch_flush_stops_at_max_nodes() {
        let dir = tempdir().unwrap();
        for i in 0..200u32 {
            fs::write(dir.path().join(format!("f{i:04}")), b"x").unwrap();
        }
        let mut c = cfg(dir.path());
        c.max_nodes = 120;
        let out = run(c, Arc::new(Progress::new()), Arc::new(Control::new()));
        assert!(out.truncated);
        assert!(out.tree.nodes.len() <= 120);
    }

    #[cfg(windows)]
    #[test]
    fn native_scan_collects_delete_ids_including_empty_files() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("empty"), b"").unwrap();
        fs::write(dir.path().join("file"), b"x").unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        fs::write(dir.path().join("sub/inner"), b"y").unwrap();

        let mut c = cfg(dir.path());
        c.want_identity = true;
        let out = run(c, Arc::new(Progress::new()), Arc::new(Control::new()));

        for names in [
            &["empty"][..],
            &["file"][..],
            &["sub"][..],
            &["sub", "inner"][..],
        ] {
            let idx = find_node(&out, names).expect("node");
            let path = names
                .iter()
                .fold(dir.path().to_path_buf(), |p, n| p.join(n));
            let md = fs::symlink_metadata(&path).unwrap();
            let actual = out.tree.id(idx);
            assert!(actual.is_known(), "delete id unknown: {names:?}");
            let expected =
                platform::file_id_with_source(&md, &path, false, actual.source).expect("file id");
            assert_eq!(actual, expected, "delete id: {names:?}");
            // 通常ファイル・ディレクトリともに NTFS ネイティブ列挙の
            // 64-bit FileId を使う。
            assert_eq!(
                actual.source,
                crate::scan::node::IdentitySource::WindowsFileIndex64,
                "delete id source: {names:?}"
            );
        }
    }

    #[test]
    fn hardlink_alloc_is_counted_once() {
        let dir = tempdir().unwrap();
        let a = dir.path().join("a");
        fs::write(&a, b"hello").unwrap();
        fs::hard_link(&a, dir.path().join("b")).unwrap();

        let out = run(
            cfg(dir.path()),
            Arc::new(Progress::new()),
            Arc::new(Control::new()),
        );
        assert_eq!(out.hardlink_groups.len(), 1);
        let nodes = out.hardlink_groups.values().next().unwrap();
        assert_eq!(nodes.len(), 2);
        assert_eq!(out.tree.node(out.tree.root).file_count, 2);
        // 割当サイズは代表 1 本だけに計上される。
        let allocs: Vec<u64> = nodes
            .iter()
            .map(|&i| out.tree.node(i).total_alloc)
            .collect();
        assert_eq!(
            allocs.iter().filter(|&&a| a > 0).count(),
            1,
            "割当は 1 本だけに計上: {allocs:?}"
        );
        assert_eq!(
            out.tree.node(out.tree.root).total_alloc,
            allocs.iter().copied().sum::<u64>()
        );
    }

    #[test]
    fn pause_resume_and_cancel_are_observed() {
        let dir = tempdir().unwrap();
        for i in 0..500 {
            fs::write(dir.path().join(format!("f{i}")), b"x").unwrap();
        }

        let mut c = cfg(dir.path());
        c.threads = 1;
        c.rate_limit = 100; // 20 トークン / 200ms。500件では数秒かかる。
        let progress = Arc::new(Progress::new());
        let control = Arc::new(Control::new());
        let p = progress.clone();
        let ctl = control.clone();
        let handle = std::thread::spawn(move || run(c, p, ctl));

        assert!(
            wait_until(
                || progress.entries.load(Ordering::Relaxed) >= 10,
                Duration::from_secs(2)
            ),
            "走査が開始されませんでした"
        );

        control.pause();
        std::thread::sleep(Duration::from_millis(150));
        let paused = progress.entries.load(Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(200));
        let after_pause = progress.entries.load(Ordering::Relaxed);
        assert!(
            after_pause <= paused + 2,
            "一時停止中に走査が進みました: {paused} -> {after_pause}"
        );

        control.resume();
        assert!(
            wait_until(
                || progress.entries.load(Ordering::Relaxed) > after_pause,
                Duration::from_secs(2)
            ),
            "再開後に走査が進みませんでした"
        );

        control.cancel();
        let out = handle.join().unwrap();
        assert!(out.cancelled, "中止が ScanOutcome に反映されていません");
    }

    #[test]
    fn readdir_iteration_error_is_recorded_and_scan_continues() {
        let dir = tempdir().unwrap();
        for i in 0..6 {
            fs::write(dir.path().join(format!("f{i}")), b"x").unwrap();
        }

        readdir_fault::arm(dir.path(), 2);
        let out = run(
            cfg(dir.path()),
            Arc::new(Progress::new()),
            Arc::new(Control::new()),
        );

        assert!(out.error_count >= 1, "列挙中エラーが記録されていません");
        assert!(
            out.errors
                .iter()
                .any(|e| e.path == dir.path().to_string_lossy()),
            "列挙に失敗したディレクトリが errors にありません: {:?}",
            out.errors
        );
        assert!(
            out.tree.node(out.tree.root).file_count < 6,
            "エラー後のエントリまで数えられています"
        );
        assert!(
            out.tree.node(out.tree.root).file_count >= 1,
            "エラー後も走査を継続していません"
        );
    }

    #[cfg(unix)]
    #[test]
    fn nested_network_and_unknown_suppress_identity_and_delete() {
        use std::os::unix::fs::symlink;

        let dir = tempdir().unwrap();
        let root = dir.path().join("root");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("local.txt"), b"local").unwrap();
        fs::create_dir_all(root.join("localmount")).unwrap();
        fs::write(root.join("localmount/local.txt"), b"local").unwrap();
        fs::create_dir_all(root.join("net/deep")).unwrap();
        fs::write(root.join("net/net.txt"), b"net").unwrap();
        fs::write(root.join("net/deep/deep.txt"), b"net").unwrap();
        fs::create_dir_all(root.join("net/recover")).unwrap();
        fs::write(root.join("net/recover/recover.txt"), b"local").unwrap();
        fs::create_dir_all(root.join("unknown")).unwrap();
        fs::write(root.join("unknown/u.txt"), b"unknown").unwrap();
        fs::create_dir_all(root.join("fuse")).unwrap();
        fs::write(root.join("fuse/f.txt"), b"fuse").unwrap();
        symlink(root.join("local.txt"), root.join("net/lnk")).unwrap();

        let mut c = cfg(&root);
        c.want_identity = true;
        c.threads = 2;
        c.fs_mock = mock_fs();
        let out = run(c, Arc::new(Progress::new()), Arc::new(Control::new()));

        assert!(out.tree.id(0).is_known(), "local root ID");
        assert_known(&out, &["local.txt"]);
        assert_known(&out, &["localmount"]);
        assert_known(&out, &["localmount", "local.txt"]);

        for names in [
            &["net"][..],
            &["net", "net.txt"],
            &["net", "deep"],
            &["net", "deep", "deep.txt"],
            &["net", "recover"],
            &["net", "recover", "recover.txt"],
            &["unknown"],
            &["unknown", "u.txt"],
            &["fuse"],
            &["fuse", "f.txt"],
            &["net", "lnk"],
        ] {
            assert_unknown(&out, names);
        }

        // ネットワーク / Unknown 上の削除は拒否し、ローカルは成功する。
        for (rel, names) in [
            ("net/net.txt", &["net", "net.txt"][..]),
            ("unknown/u.txt", &["unknown", "u.txt"][..]),
            ("fuse/f.txt", &["fuse", "f.txt"][..]),
        ] {
            let idx = find_node(&out, names).unwrap();
            let path = root.join(rel);
            let err = crate::delete::remove_target(
                &path,
                out.tree.node(idx).kind,
                out.tree.id(idx),
                out.tree.id_link_like(idx),
                false,
            )
            .unwrap_err();
            assert!(err.contains("走査時"), "{rel}: {err}");
            assert!(path.exists(), "{rel}");
        }

        let local_idx = find_node(&out, &["local.txt"]).unwrap();
        crate::delete::remove_target(
            &root.join("local.txt"),
            out.tree.node(local_idx).kind,
            out.tree.id(local_idx),
            out.tree.id_link_like(local_idx),
            false,
        )
        .unwrap();
        assert!(!root.join("local.txt").exists());
    }

    #[cfg(unix)]
    #[test]
    fn root_network_or_unknown_suppresses_all_identity() {
        let dir = tempdir().unwrap();
        for name in ["net-root", "unknown-root"] {
            let root = dir.path().join(name);
            fs::create_dir_all(&root).unwrap();
            fs::write(root.join("f.txt"), b"x").unwrap();
            std::fs::create_dir_all(root.join("sub")).unwrap();
            fs::write(root.join("sub/g.txt"), b"y").unwrap();

            let mut c = cfg(&root);
            c.want_identity = true;
            c.fs_mock = mock_fs();
            let out = run(c, Arc::new(Progress::new()), Arc::new(Control::new()));

            assert!(
                !out.tree.id(0).is_known(),
                "root ID must be UNKNOWN: {name}"
            );
            assert_unknown(&out, &["f.txt"]);
            assert_unknown(&out, &["sub"]);
            assert_unknown(&out, &["sub", "g.txt"]);
        }
    }

    #[cfg(unix)]
    #[test]
    fn followed_link_uses_target_scope_not_parent_scope() {
        use std::os::unix::fs::symlink;

        let dir = tempdir().unwrap();
        let root = dir.path().join("root");
        let outside = dir.path().join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(outside.join("net2")).unwrap();
        fs::write(outside.join("net2/n.txt"), b"net").unwrap();
        fs::create_dir_all(outside.join("local2")).unwrap();
        fs::write(outside.join("local2/l.txt"), b"local").unwrap();
        symlink(outside.join("net2"), root.join("to_net")).unwrap();
        symlink(outside.join("local2"), root.join("to_local")).unwrap();
        symlink(outside.join("net2/n.txt"), root.join("to_net_file")).unwrap();

        let mut c = cfg(&root);
        c.want_identity = true;
        c.follow_links = true;
        c.threads = 1;
        c.fs_mock = mock_fs();
        let out = run(c, Arc::new(Progress::new()), Arc::new(Control::new()));

        // リンク自体はローカルにあるため ID を持つ。
        assert_known(&out, &["to_net"]);
        assert_known(&out, &["to_local"]);
        // リンク先の分類は独立しており、ネットワーク先の子孫は UNKNOWN。
        assert_unknown(&out, &["to_net", "n.txt"]);
        assert_known(&out, &["to_local", "l.txt"]);

        // ファイルリンクはリンク自身の ID を保持し、リンク先の ID は使わない。
        let link_idx = find_node(&out, &["to_net_file"]).unwrap();
        let link_path = root.join("to_net_file");
        let link_md = std::fs::symlink_metadata(&link_path).unwrap();
        let link_id = platform::file_id(&link_md, &link_path, true).unwrap();
        let target_md = std::fs::metadata(outside.join("net2/n.txt")).unwrap();
        let target_id = platform::file_id(&target_md, &outside.join("net2/n.txt"), false).unwrap();
        assert_eq!(out.tree.id(link_idx), link_id);
        assert_ne!(link_id, target_id);
    }

    #[cfg(unix)]
    #[test]
    fn local_only_uses_legacy_network_flag_not_identity_class() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("root");
        fs::create_dir_all(root.join("fuse")).unwrap();
        fs::write(root.join("fuse/f.txt"), b"fuse").unwrap();
        fs::create_dir_all(root.join("unknown")).unwrap();
        fs::write(root.join("unknown/u.txt"), b"unknown").unwrap();
        fs::create_dir_all(root.join("local")).unwrap();
        fs::write(root.join("local/l.txt"), b"local").unwrap();

        let mut c = cfg(&root);
        c.want_identity = true;
        c.local_only = true;
        c.threads = 1;
        c.fs_mock = mock_fs();
        let out = run(c, Arc::new(Progress::new()), Arc::new(Control::new()));

        let fuse = find_node(&out, &["fuse"]).unwrap();
        assert_eq!(out.tree.node(fuse).kind, NodeKind::Blocked);
        // FUSE は local_only_network=true のため走査対象外。
        assert_unknown(&out, &["fuse"]);
        assert!(find_node(&out, &["fuse", "f.txt"]).is_none());
        // Unknown は既存 --local-only では除外しないが、ID は収集しない。
        assert!(find_node(&out, &["unknown", "u.txt"]).is_some());
        assert_unknown(&out, &["unknown"]);
        assert_unknown(&out, &["unknown", "u.txt"]);
        assert_known(&out, &["local", "l.txt"]);
    }

    /// 共有ブロックの exact 判定用フィクスチャ。a / b は同一 namespace。
    #[cfg(any(target_os = "linux", windows))]
    fn shared_tree_fixture() -> (Tree, u32, u32) {
        use std::ffi::OsStr;
        let mut tree = Tree::with_root(OsStr::new("root"), 0);
        let a = tree
            .push_child_capped(
                0,
                OsStr::new("a"),
                Node::file(0, 1, 4096, 4096, 0),
                MAX_NODES_DEFAULT,
            )
            .unwrap();
        let b = tree
            .push_child_capped(
                0,
                OsStr::new("b"),
                Node::file(0, 2, 4096, 4096, 0),
                MAX_NODES_DEFAULT,
            )
            .unwrap();
        (tree, a, b)
    }

    #[cfg(any(target_os = "linux", windows))]
    fn shared_record(
        node: u32,
        namespace: PhysicalNamespace,
        capability: SharedCapability,
        status: Option<SharedBlockStatus>,
    ) -> SharedRecord {
        SharedRecord {
            node,
            own_alloc: 4096,
            namespace,
            capability,
            ranges: if status.is_none() {
                vec![SharedRange {
                    start: 0,
                    end: 4096,
                }]
            } else {
                Vec::new()
            },
            status,
        }
    }

    #[cfg(any(target_os = "linux", windows))]
    fn btrfs_namespace(byte: u8) -> PhysicalNamespace {
        PhysicalNamespace::LinuxBtrfs {
            btrfs_fsid: [byte; 16],
        }
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn finalize_shared_marks_verified_profile_exact() {
        let dir = tempdir().unwrap();
        let mut c = cfg(dir.path());
        c.shared_blocks = true;
        let (mut tree, a, b) = shared_tree_fixture();

        finalize_shared(
            &mut tree,
            &c,
            vec![
                shared_record(a, btrfs_namespace(7), SharedCapability::CanShare, None),
                shared_record(b, btrfs_namespace(7), SharedCapability::CanShare, None),
            ],
            Vec::new(),
        );

        let summary = &tree.shared_blocks;
        assert!(summary.applied && summary.published);
        assert!(summary.exact, "{:?}", summary.statuses);
        assert!(!summary.baseline);
        assert_eq!(summary.shared_blocks_once, Some(4096));
        let values = tree.shared_once.as_ref().unwrap();
        assert_eq!(values[a as usize] + values[b as usize], 4096);
        assert_eq!(values[tree.root as usize], 4096);
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn finalize_shared_keeps_unverified_profile_baseline() {
        let dir = tempdir().unwrap();
        let mut c = cfg(dir.path());
        c.shared_blocks = true;
        let (mut tree, a, b) = shared_tree_fixture();

        finalize_shared(
            &mut tree,
            &c,
            vec![
                shared_record(
                    a,
                    btrfs_namespace(7),
                    SharedCapability::CanShare,
                    Some(SharedBlockStatus::UnverifiedAddressSpace),
                ),
                shared_record(
                    b,
                    btrfs_namespace(7),
                    SharedCapability::CanShare,
                    Some(SharedBlockStatus::UnverifiedAddressSpace),
                ),
            ],
            Vec::new(),
        );

        let summary = &tree.shared_blocks;
        assert!(summary.published);
        assert!(!summary.exact);
        assert!(summary.baseline);
        assert_eq!(summary.shared_blocks_once, Some(8192));
        assert!(summary
            .statuses
            .contains(&SharedBlockStatus::UnverifiedAddressSpace));
        let values = tree.shared_once.as_ref().unwrap();
        assert_eq!(values[a as usize], 4096);
        assert_eq!(values[b as usize], 4096);
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn finalize_shared_records_group_nodes_on_compute_fallback() {
        let dir = tempdir().unwrap();
        let mut c = cfg(dir.path());
        c.shared_blocks = true;
        let (mut tree, a, b) = shared_tree_fixture();

        // own_alloc と範囲長が一致しないため compute_namespace が baseline に戻る。
        let mut ra = shared_record(a, btrfs_namespace(7), SharedCapability::CanShare, None);
        let mut rb = shared_record(b, btrfs_namespace(7), SharedCapability::CanShare, None);
        ra.ranges.clear();
        rb.ranges.clear();

        finalize_shared(&mut tree, &c, vec![ra, rb], Vec::new());

        let summary = &tree.shared_blocks;
        assert!(summary.published);
        assert!(summary.baseline);
        assert!(!summary.exact);
        assert_eq!(summary.shared_blocks_once, Some(8192));
        assert!(tree.shared_nodes.contains(&a));
        assert!(tree.shared_nodes.contains(&b));
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn shared_records_follow_hardlink_representative() {
        let a = 10;
        let b = 11;
        let mut groups = HashMap::new();
        groups.insert((7, 7), vec![a, b]);

        let mut records = vec![shared_record(
            b,
            btrfs_namespace(7),
            SharedCapability::CanShare,
            None,
        )];
        align_shared_hardlink_records(&mut records, &groups);
        assert_eq!(records[0].node, a);

        let mut records = vec![
            shared_record(a, btrfs_namespace(7), SharedCapability::CanShare, None),
            shared_record(b, btrfs_namespace(7), SharedCapability::CanShare, None),
        ];
        align_shared_hardlink_records(&mut records, &groups);
        // 複数レコードが同じ代表に集まる場合は衝突を避けて変更しない。
        assert_eq!(records[0].node, a);
        assert_eq!(records[1].node, b);
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn collapse_hardlink_shared_records_merges_duplicate_records() {
        let a = 10;
        let b = 11;
        let mut groups = HashMap::new();
        groups.insert((7, 7), vec![a, b]);

        let mut records = vec![
            shared_record(b, btrfs_namespace(7), SharedCapability::CanShare, None),
            shared_record(a, btrfs_namespace(7), SharedCapability::CanShare, None),
        ];
        collapse_hardlink_shared_records(&mut records, &groups);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].node, a);
        assert_eq!(records[0].own_alloc, 4096);

        // 失敗状態の記録が混在していても代表へ統合し、検証不能を失わない。
        let failed_record = shared_record(
            b,
            btrfs_namespace(7),
            SharedCapability::CanShare,
            Some(SharedBlockStatus::QueryFailed),
        );
        let ok_record = shared_record(a, btrfs_namespace(7), SharedCapability::CanShare, None);
        records = vec![ok_record, failed_record];
        collapse_hardlink_shared_records(&mut records, &groups);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].node, a);
        assert_eq!(records[0].status, Some(SharedBlockStatus::QueryFailed));
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn finalize_shared_keeps_non_sharing_filesystem_exact() {
        let dir = tempdir().unwrap();
        let mut c = cfg(dir.path());
        c.shared_blocks = true;
        let (mut tree, a, b) = shared_tree_fixture();
        let other = tree
            .push_child_capped(
                0,
                std::ffi::OsStr::new("other"),
                Node::file(0, 3, 4096, 4096, 0),
                MAX_NODES_DEFAULT,
            )
            .unwrap();

        let mut no_share = shared_record(
            other,
            PhysicalNamespace::Linux {
                st_dev: 9,
                fsid: [0; 2],
            },
            SharedCapability::CannotShare,
            None,
        );
        no_share.ranges.clear();

        finalize_shared(
            &mut tree,
            &c,
            vec![
                shared_record(a, btrfs_namespace(7), SharedCapability::CanShare, None),
                shared_record(b, btrfs_namespace(7), SharedCapability::CanShare, None),
                no_share,
            ],
            Vec::new(),
        );

        let summary = &tree.shared_blocks;
        assert!(summary.published);
        assert!(summary.exact);
        assert!(!summary.baseline);
        // 検証済み namespace の 4096 + 共有しない namespace の 4096。
        assert_eq!(summary.shared_blocks_once, Some(8192));
        let values = tree.shared_once.as_ref().unwrap();
        assert_eq!(values[other as usize], 4096);
        assert_eq!(values[tree.root as usize], 8192);
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn finalize_shared_identity_failure_falls_back_to_baseline() {
        for status in [
            SharedBlockStatus::ChangedDuringScan,
            SharedBlockStatus::QueryFailed,
        ] {
            let dir = tempdir().unwrap();
            let mut c = cfg(dir.path());
            c.shared_blocks = true;
            let (mut tree, a, _b) = shared_tree_fixture();

            finalize_shared(
                &mut tree,
                &c,
                vec![shared_record(
                    a,
                    PhysicalNamespace::Windows {
                        volume_serial: 7,
                        cluster_size: 4096,
                    },
                    SharedCapability::CanShare,
                    Some(status),
                )],
                Vec::new(),
            );

            let summary = &tree.shared_blocks;
            assert!(summary.published);
            assert!(summary.baseline);
            assert!(!summary.exact);
            assert_eq!(summary.shared_blocks_once, Some(4096));
            assert!(summary.statuses.contains(&status), "{status:?}");
            let values = tree.shared_once.as_ref().unwrap();
            assert_eq!(values[a as usize], 4096);
        }
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn finalize_shared_requires_every_namespace_exact() {
        let dir = tempdir().unwrap();
        let mut c = cfg(dir.path());
        c.shared_blocks = true;
        let (mut tree, a, b) = shared_tree_fixture();
        let other = tree
            .push_child_capped(
                0,
                std::ffi::OsStr::new("other"),
                Node::file(0, 3, 4096, 4096, 0),
                MAX_NODES_DEFAULT,
            )
            .unwrap();

        finalize_shared(
            &mut tree,
            &c,
            vec![
                shared_record(a, btrfs_namespace(7), SharedCapability::CanShare, None),
                shared_record(b, btrfs_namespace(7), SharedCapability::CanShare, None),
                shared_record(
                    other,
                    btrfs_namespace(8),
                    SharedCapability::CanShare,
                    Some(SharedBlockStatus::UnverifiedAddressSpace),
                ),
            ],
            Vec::new(),
        );

        let summary = &tree.shared_blocks;
        assert!(summary.published);
        assert!(!summary.exact);
        assert!(summary.baseline);
        // 検証済み namespace の 4096 + 未検証 namespace の own_alloc 4096。
        assert_eq!(summary.shared_blocks_once, Some(8192));
    }

    #[cfg(windows)]
    #[test]
    fn hardlink_candidate_sorting_groups_single_and_multi_volume_candidates() {
        let groups = hardlink_groups_from_candidates(vec![
            HardlinkCandidate::new(9, (1, 30)),
            HardlinkCandidate::new(10, (1, 10)),
            HardlinkCandidate::new(11, (1, 10)),
            HardlinkCandidate::new(12, (2, 20)),
            HardlinkCandidate::new(13, (2, 20)),
            HardlinkCandidate::new(14, (2, 5)),
        ]);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[&(1, 10)], vec![10, 11]);
        assert_eq!(groups[&(2, 20)], vec![12, 13]);
        assert!(!groups.contains_key(&(1, 30)));
        assert!(!groups.contains_key(&(2, 5)));

        let id_a = (u128::from(7u64) << 64) | 4;
        let id_b = (u128::from(7u64) << 64) | 8;
        let id_c = (u128::from(9u64) << 64) | 1;
        let groups = hardlink_groups_from_candidates_128(vec![
            HardlinkCandidate128::new(1, (1, id_b)),
            HardlinkCandidate128::new(2, (1, id_a)),
            HardlinkCandidate128::new(3, (1, id_a)),
            HardlinkCandidate128::new(4, (2, id_c)),
            HardlinkCandidate128::new(5, (2, id_c)),
            HardlinkCandidate128::new(6, (2, id_b)),
        ]);
        assert_eq!(groups.len(), 2);
        let mut group_a = groups[&(1, id_a)].clone();
        group_a.sort_unstable();
        assert_eq!(group_a, vec![2, 3]);
        let mut group_c = groups[&(2, id_c)].clone();
        group_c.sort_unstable();
        assert_eq!(group_c, vec![4, 5]);
        assert!(!groups.contains_key(&(1, id_b)));
        assert!(!groups.contains_key(&(2, id_b)));
    }

    #[test]
    fn pending_node_layout_stays_compact() {
        // 共有ブロック情報は `--shared-blocks` 有効時だけ値を持つため、
        // 通常走査のバッチ要素を大きくしないよう Box で間接化する。
        let size = std::mem::size_of::<PendingNode>();
        assert!(size <= 176, "PendingNode が大きすぎます: {size}");
        #[cfg(windows)]
        {
            let candidate = std::mem::size_of::<HardlinkCandidate>();
            assert!(
                candidate <= 16,
                "HardlinkCandidate が大きすぎます: {candidate}"
            );
            let candidate_128 = std::mem::size_of::<HardlinkCandidate128>();
            assert!(
                candidate_128 <= 32,
                "HardlinkCandidate128 が大きすぎます: {candidate_128}"
            );
        }
    }
}
