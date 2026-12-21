//! JSON / CSV レポートの書き出し (ストリーミング、追加メモリなし)。

use std::io::{self, Write};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::scan::engine::ScanOutcome;
use crate::scan::node::{NodeKind, Tree};
use crate::scan::platform::{self, VolumeInfo};
use crate::timefmt::civil_from_days;

/// JSON / CSV の公開スキーマバージョン。
/// JSON / CSV の機械可読契約の版。
///
/// - 2: `errors[]` を `path` + `code` に変更 (B-02 B案)。`message` は廃止。
///   CSV の列は不変だが、機械可読契約全体の版として同じ番号を共有する
///   (B-07-share)。旧 JSON をパースできることと、旧 schema として識別できる
///   ことは別問題であり、消費者は `schema_version` を読むこと。
/// - 4: 共有ブロックのフィールドと CSV 列を追加。
/// - 5: ルートのボリューム情報 `volume` を追加。
/// - 1: 0.5.x まで。`errors[]` は `path` + `message`。
pub const SCHEMA_VERSION: u32 = 5;

/// JSON / CSV をまとめて書き出すバッファの目安サイズ。
const REPORT_WRITE_CHUNK: usize = 256 * 1024;

#[derive(Clone)]
pub struct ReportMeta {
    pub version: &'static str,
    /// JSON / 機械可読出力用の UTC ISO-8601 日時。
    pub generated_at: String,
    /// 人間向け出力用のローカル時刻・OS 地域設定の日時。
    pub generated_at_local: String,
    pub root: String,
    pub root_kind: &'static str,
    /// 走査ルートが属するローカルボリュームの情報。取得できない場合は None。
    pub volume: Option<VolumeInfo>,
    pub profile: String,
    pub metric: &'static str,
    /// allocated (ディスク使用量) を実際に取得したか。
    /// Windows のネットワークプロファイルでは false になり得る。
    pub allocated_collected: bool,
    pub options: String, // JSON オブジェクト文字列
    pub cancelled: bool,
    pub truncated: bool,
    pub threads: usize,
    pub entries: u64,
    pub dirs: u64,
    pub errors: u64,
    pub elapsed_ms: u128,
}

fn jstr(s: &str) -> String {
    json_string(s)
}

/// JSON 文字列をバッファへ確保せずに追加する。
fn json_plain_byte(byte: u8) -> bool {
    (0x20..0x7f).contains(&byte) && byte != b'"' && byte != b'\\'
}

fn push_json_str(buf: &mut Vec<u8>, s: &str) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    buf.push(b'"');
    // 通常のファイル名・パスはエスケープ不要な ASCII なので、走査後に
    // まとめてコピーする。制御文字 (0x7f を含む) と引用符 / 逆斜線があれば
    // 従来の文字単位エスケープへフォールバックする。
    if s.bytes().all(json_plain_byte) {
        buf.extend_from_slice(s.as_bytes());
        buf.push(b'"');
        return;
    }
    for c in s.chars() {
        match c {
            '"' => buf.extend_from_slice(b"\\\""),
            '\\' => buf.extend_from_slice(b"\\\\"),
            '\n' => buf.extend_from_slice(b"\\n"),
            '\r' => buf.extend_from_slice(b"\\r"),
            '\t' => buf.extend_from_slice(b"\\t"),
            c if c.is_control() => {
                let n = c as u32;
                buf.extend_from_slice(b"\\u");
                buf.push(HEX[((n >> 12) & 0xf) as usize]);
                buf.push(HEX[((n >> 8) & 0xf) as usize]);
                buf.push(HEX[((n >> 4) & 0xf) as usize]);
                buf.push(HEX[(n & 0xf) as usize]);
            }
            c => {
                let mut tmp = [0u8; 4];
                buf.extend_from_slice(c.encode_utf8(&mut tmp).as_bytes());
            }
        }
    }
    buf.push(b'"');
}

fn push_json_os_str(buf: &mut Vec<u8>, s: &std::ffi::OsStr) {
    push_json_str(buf, &s.to_string_lossy());
}

fn push_u64(buf: &mut Vec<u8>, mut n: u64) {
    if n == 0 {
        buf.push(b'0');
        return;
    }
    let mut tmp = [0u8; 20];
    let mut i = tmp.len();
    loop {
        i -= 1;
        tmp[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    buf.extend_from_slice(&tmp[i..]);
}

fn push_i64(buf: &mut Vec<u8>, n: i64) {
    if n < 0 {
        buf.push(b'-');
        push_u64(buf, n.unsigned_abs());
    } else {
        push_u64(buf, n as u64);
    }
}

fn push_bool(buf: &mut Vec<u8>, value: bool) {
    buf.extend_from_slice(if value { b"true" } else { b"false" });
}

/// JSON 文字列リテラルへ安全にエスケープする。
pub fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// スキャン結果からレポートのメタデータを組み立てる。
/// headless 出力 (main.rs) と TUI 保存 (app.rs) の共通処理。
#[allow(clippy::too_many_arguments)]
pub fn build_meta(
    outcome: &ScanOutcome,
    root: &str,
    root_kind: &'static str,
    profile: &str,
    threads: usize,
    options_json: &str,
    metric: &'static str,
    allocated_collected: bool,
) -> ReportMeta {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs() as i64;
    let generated_at = iso_from_unix(secs, now.subsec_millis());
    let generated_at_local = crate::timefmt::locale_datetime(secs);
    ReportMeta {
        version: env!("CARGO_PKG_VERSION"),
        generated_at,
        generated_at_local,
        root: root.to_string(),
        root_kind,
        volume: platform::volume_info(std::path::Path::new(root)),
        profile: profile.to_string(),
        metric,
        allocated_collected,
        options: options_json.to_string(),
        cancelled: outcome.cancelled,
        truncated: outcome.truncated,
        threads,
        entries: outcome.entries,
        dirs: outcome.dirs,
        errors: outcome.error_count,
        elapsed_ms: outcome.elapsed.as_millis(),
    }
}

fn volume_to_json(volume: &Option<VolumeInfo>) -> String {
    let Some(v) = volume else {
        return "null".to_string();
    };
    let filesystem = v
        .filesystem
        .as_deref()
        .map(jstr)
        .unwrap_or_else(|| "null".to_string());
    let number = |value: Option<u64>| {
        value
            .map(|n| n.to_string())
            .unwrap_or_else(|| "null".to_string())
    };
    format!(
        "{{\"filesystem\":{},\"total_bytes\":{},\"available_bytes\":{}}}",
        filesystem,
        number(v.total_bytes),
        number(v.available_bytes)
    )
}

pub fn write_json(w: &mut dyn Write, outcome: &ScanOutcome, meta: &ReportMeta) -> io::Result<()> {
    let errors_truncated = meta.errors > outcome.errors.len() as u64;
    let blocked = outcome.tree.blocked_count();
    let shared = &outcome.tree.shared_blocks;
    let shared_once = shared
        .shared_blocks_once
        .map(|value| value.to_string())
        .unwrap_or_else(|| "null".to_string());
    let shared_status = shared
        .statuses
        .iter()
        .map(|status| format!("\"{}\"", status.code()))
        .collect::<Vec<_>>()
        .join(",");
    write!(
        w,
        "{{\"schema_version\":{},\"dskr_version\":{},\"generated_at\":{},\"root\":{},\"root_kind\":{},\"volume\":{},\"profile\":{},\"metric\":{},\"allocated_collected\":{},\"cancelled\":{},\"truncated\":{},\"incomplete\":{},\"errors_truncated\":{},\"blocked_folders\":{},\"shared_blocks\":{},\"shared_blocks_once\":{},\"shared_blocks_exact\":{},\"shared_blocks_baseline\":{},\"shared_blocks_status\":[{}],\"stats\":{{\"entries\":{},\"dirs\":{},\"errors\":{},\"elapsed_ms\":{},\"threads\":{}}},\"options\":{},\"errors\":[",
        SCHEMA_VERSION,
        jstr(meta.version),
        jstr(&meta.generated_at),
        jstr(&meta.root),
        jstr(meta.root_kind),
        volume_to_json(&meta.volume),
        jstr(&meta.profile),
        jstr(meta.metric),
        meta.allocated_collected,
        meta.cancelled,
        meta.truncated,
        meta.errors > 0,
        errors_truncated,
        blocked,
        shared.applied,
        shared_once,
        shared.exact,
        shared.baseline,
        shared_status,
        meta.entries,
        meta.dirs,
        meta.errors,
        meta.elapsed_ms,
        meta.threads,
        meta.options,
    )?;
    for (i, e) in outcome.errors.iter().enumerate() {
        if i > 0 {
            w.write_all(b",")?;
        }
        // B-02 B案: `path` + `code` のみ。OS の生文字列は出さない。
        write!(
            w,
            "{{\"path\":{},\"code\":{}}}",
            jstr(&e.path),
            jstr(e.code())
        )?;
    }
    w.write_all(b"],\"tree\":")?;
    write_tree_json(w, &outcome.tree)?;
    w.write_all(b"}\n")?;
    Ok(())
}

/// ノードの共通部分をバッファへ追加し、子を持つ場合は `children` 配列を
/// 開く。戻り値が true のとき、呼び出し側が `]}` で閉じる必要がある。
/// 直前に整形した mtime の JSON 数値列を保持する小さなキャッシュ。
///
/// 同じディレクトリ内のファイルは更新時刻が同じことが多く、連続する
/// 同一値では整数整形を省略できる。
#[derive(Default)]
struct JsonMtimeCache {
    last: Option<(i64, [u8; 20], usize)>,
}

impl JsonMtimeCache {
    fn push(&mut self, buf: &mut Vec<u8>, mtime: i64) {
        if mtime == 0 {
            buf.extend_from_slice(b"null");
            return;
        }
        if let Some((last, bytes, len)) = &self.last {
            if *last == mtime {
                buf.extend_from_slice(&bytes[..*len]);
                return;
            }
        }
        let start = buf.len();
        push_i64(buf, mtime);
        let len = buf.len() - start;
        if len <= 20 {
            let mut bytes = [0u8; 20];
            bytes[..len].copy_from_slice(&buf[start..]);
            self.last = Some((mtime, bytes, len));
        }
    }
}

fn append_json_node(
    buf: &mut Vec<u8>,
    mtime_cache: &mut JsonMtimeCache,
    n: &crate::scan::node::Node,
    name: &std::ffi::OsStr,
    has_children: bool,
    shared_once: Option<u64>,
) -> bool {
    if n.kind == NodeKind::File
        && n.file_count == 1
        && n.dir_count == 0
        && n.err_count == 0
        && !n.truncated
        && shared_once.is_none()
    {
        let name_bytes = name.as_encoded_bytes();
        if name_bytes.iter().all(|&byte| json_plain_byte(byte)) {
            buf.extend_from_slice(b"{\"name\":\"");
            buf.extend_from_slice(name_bytes);
            if n.total_alloc == 0 && n.total_logical == 0 {
                buf.extend_from_slice(
                    b"\",\"type\":\"file\",\"allocated\":0,\"logical\":0,\"files\":1,\"dirs\":0,\"errors\":0,\"mtime\":",
                );
            } else {
                buf.extend_from_slice(b"\",\"type\":\"file\",\"allocated\":");
                push_u64(buf, n.total_alloc);
                buf.extend_from_slice(b",\"logical\":");
                push_u64(buf, n.total_logical);
                buf.extend_from_slice(b",\"files\":1,\"dirs\":0,\"errors\":0,\"mtime\":");
            }
            mtime_cache.push(buf, n.mtime);
            buf.extend_from_slice(b",\"truncated\":false}");
            return false;
        }
    }
    buf.extend_from_slice(b"{\"name\":");
    push_json_os_str(buf, name);
    buf.extend_from_slice(b",\"type\":");
    buf.extend_from_slice(match n.kind {
        NodeKind::Dir => b"\"dir\"" as &[u8],
        NodeKind::File => b"\"file\"",
        NodeKind::Other => b"\"other\"",
        NodeKind::Blocked => b"\"blocked\"",
    });
    buf.extend_from_slice(b",\"allocated\":");
    push_u64(buf, n.total_alloc);
    buf.extend_from_slice(b",\"logical\":");
    push_u64(buf, n.total_logical);
    if let Some(value) = shared_once {
        buf.extend_from_slice(b",\"shared_once\":");
        push_u64(buf, value);
    }
    buf.extend_from_slice(b",\"files\":");
    push_u64(buf, u64::from(n.file_count));
    buf.extend_from_slice(b",\"dirs\":");
    push_u64(buf, u64::from(n.dir_count));
    buf.extend_from_slice(b",\"errors\":");
    push_u64(buf, u64::from(n.err_count));
    buf.extend_from_slice(b",\"mtime\":");
    // mtime 0 は取得できなかったことを表す (UI も "-" 表示)。
    // JSON では 1970年と誤認しないよう null にする。
    mtime_cache.push(buf, n.mtime);
    buf.extend_from_slice(b",\"truncated\":");
    buf.extend_from_slice(if n.truncated { b"true" } else { b"false" });
    if n.kind == NodeKind::Dir && has_children {
        buf.extend_from_slice(b",\"children\":[");
        true
    } else {
        buf.push(b'}');
        false
    }
}

/// JSON ツリーを明示的なスタックで preorder 出力する。
/// 再帰を使わないため、深いツリーでもスタックオーバーフローしない。
fn write_tree_json(w: &mut dyn Write, t: &Tree) -> io::Result<()> {
    let mut stack: Vec<(&[u32], usize)> = Vec::new();
    let mut out = Vec::with_capacity(REPORT_WRITE_CHUNK);
    let mut mtime_cache = JsonMtimeCache::default();
    let root = t.node(t.root);
    let root_has_children = root.kind == NodeKind::Dir && !t.children(t.root).is_empty();
    if append_json_node(
        &mut out,
        &mut mtime_cache,
        root,
        t.name(t.root),
        root_has_children,
        t.shared_once
            .as_ref()
            .and_then(|values| values.get(t.root as usize).copied()),
    ) {
        stack.push((t.children(t.root), 0));
    }
    if out.len() >= REPORT_WRITE_CHUNK {
        w.write_all(&out)?;
        out.clear();
    }
    while let Some(&(children, next)) = stack.last() {
        if next < children.len() {
            let child = children[next];
            stack.last_mut().expect("json stack").1 += 1;
            if next > 0 {
                out.push(b',');
            }
            let node = t.node(child);
            // 子を持ち得るのはディレクトリだけ。通常ファイルでは
            // 子リスト (HashMap) を参照しない。
            let has_children = node.kind == NodeKind::Dir && !t.children(child).is_empty();
            if append_json_node(
                &mut out,
                &mut mtime_cache,
                node,
                t.name(child),
                has_children,
                t.shared_once
                    .as_ref()
                    .and_then(|values| values.get(child as usize).copied()),
            ) {
                stack.push((t.children(child), 0));
            }
            if out.len() >= REPORT_WRITE_CHUNK {
                w.write_all(&out)?;
                out.clear();
            }
        } else {
            out.extend_from_slice(b"]}");
            stack.pop();
            if out.len() >= REPORT_WRITE_CHUNK {
                w.write_all(&out)?;
                out.clear();
            }
        }
    }
    if !out.is_empty() {
        w.write_all(&out)?;
    }
    Ok(())
}

/// CSV でクォート・制御文字置換が不要な印刷可能 ASCII バイトか。
fn csv_plain_byte(byte: u8) -> bool {
    (0x20..0x7f).contains(&byte) && byte != b',' && byte != b'"'
}

fn push_csv_field(buf: &mut Vec<u8>, s: &str) {
    // スプレッドシートの数式インジェクション対策:
    // 先頭が = + - @ タブ CR の場合は無害な接頭辞を付ける。
    let formula = s.starts_with(['=', '+', '-', '@', '\t', '\r']);
    // 通常のパスは制御文字も CSV の区切り / 引用符も含まない ASCII なので、
    // 走査してそのままコピーする。
    let bytes = s.as_bytes();
    if bytes.iter().all(|&b| csv_plain_byte(b)) {
        if formula {
            buf.push(b'\'');
        }
        buf.extend_from_slice(bytes);
        return;
    }
    // 端末エスケープ注入対策と CSV クォート判定。
    // 改行・タブ以外の制御文字 (\r を含む) は '?' に置換されるため、
    // クォート判定には , " \n だけを使う。
    let quoted = s.bytes().any(|b| matches!(b, b',' | b'"' | b'\n'));
    if quoted {
        buf.push(b'"');
    }
    if formula {
        buf.push(b'\'');
    }
    for c in s.chars() {
        if c.is_control() && c != '\n' && c != '\t' {
            buf.push(b'?');
        } else if quoted && c == '"' {
            buf.extend_from_slice(b"\"\"");
        } else {
            let mut tmp = [0u8; 4];
            buf.extend_from_slice(c.encode_utf8(&mut tmp).as_bytes());
        }
    }
    if quoted {
        buf.push(b'"');
    }
}

/// レポート用のファイルを安全に開く。
///
/// - Unix では新規作成時のパーミッションを 0600 にする (ファイル名の漏洩防止)
/// - `exclusive` のときは O_EXCL で開き、既存のシンボリックリンクを辿らない
pub fn create_private(path: &std::path::Path, exclusive: bool) -> io::Result<std::fs::File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true);
    if exclusive {
        opts.create_new(true);
    } else {
        opts.create(true).truncate(true);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // 既存のシンボリックリンクを辿らない (書込み先のすり替え防止)
        opts.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // 再解析ポイント自体を開き、リンク先への書込みを防ぐ
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        opts.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    opts.open(path)
}

pub fn write_csv(w: &mut dyn Write, outcome: &ScanOutcome, meta: &ReportMeta) -> io::Result<()> {
    let blocked = outcome.tree.blocked_count();
    let mut out = Vec::with_capacity(REPORT_WRITE_CHUNK);
    out.extend_from_slice(
        b"path,is_dir,allocated,logical,file_count,dir_count,error_count,truncated,cancelled,scan_truncated,scan_errors,allocated_collected,scan_blocked,schema_version,shared_once,shared_blocks_exact,shared_blocks_baseline\n",
    );
    let tree = &outcome.tree;
    // 行ごとに変化しない末尾列を、truncated の真偽別に 1 回だけ組み立てる。
    let make_tail = |truncated: bool| {
        let mut tail = Vec::with_capacity(48);
        tail.push(b',');
        push_bool(&mut tail, truncated);
        tail.push(b',');
        push_bool(&mut tail, meta.cancelled);
        tail.push(b',');
        push_bool(&mut tail, meta.truncated);
        tail.push(b',');
        push_u64(&mut tail, meta.errors);
        tail.push(b',');
        push_bool(&mut tail, meta.allocated_collected);
        tail.push(b',');
        push_u64(&mut tail, blocked);
        tail.push(b',');
        push_u64(&mut tail, u64::from(SCHEMA_VERSION));
        tail.push(b',');
        tail
    };
    let tails = [make_tail(false), make_tail(true)];
    let shared = &tree.shared_blocks;
    let mut shared_suffix = Vec::with_capacity(16);
    shared_suffix.push(b',');
    push_bool(&mut shared_suffix, shared.exact);
    shared_suffix.push(b',');
    push_bool(&mut shared_suffix, shared.baseline);
    shared_suffix.push(b'\n');
    // パスは 1 本のバッファを使い回す。行ごとの join / 再確保を避ける。
    let mut path = tree.name(tree.root).to_string_lossy().into_owned();
    let formula = path.starts_with(['=', '+', '-', '@', '\t', '\r']);
    let mut path_safe = path.as_bytes().iter().all(|&b| csv_plain_byte(b));
    let root_node = tree.node(tree.root);
    append_csv_row(
        &mut out,
        tree,
        root_node,
        tree.root,
        &path,
        path_safe,
        formula,
        &tails,
        &shared_suffix,
    );
    if out.len() >= REPORT_WRITE_CHUNK {
        w.write_all(&out)?;
        out.clear();
    }

    // 再帰せず preorder で出力する。(子リスト, 次の子, このノードに入る前の
    // パス長, このノードに入る前のパスが CSV safe だったか)
    let mut stack: Vec<(&[u32], usize, usize, bool)> = Vec::new();
    if !tree.children(tree.root).is_empty() {
        stack.push((tree.children(tree.root), 0, 0, path_safe));
    }
    while let Some(&(children, next, parent_len, saved_safe)) = stack.last() {
        if next < children.len() {
            let child = children[next];
            stack.last_mut().expect("csv stack").1 += 1;
            let (node, name_os) = tree.node_and_name(child);
            let name_bytes = name_os.as_encoded_bytes();
            let name_safe = name_bytes.iter().all(|&byte| csv_plain_byte(byte));
            let child_parent_len = path.len();
            let parent_safe = path_safe;
            path.push(std::path::MAIN_SEPARATOR);
            if name_safe {
                // SAFETY: `csv_plain_byte` は印字可能 ASCII だけを許可する。
                path.push_str(unsafe { std::str::from_utf8_unchecked(name_bytes) });
            } else {
                path.push_str(name_os.to_string_lossy().as_ref());
            }
            path_safe = parent_safe && name_safe;
            append_csv_row(
                &mut out,
                tree,
                node,
                child,
                &path,
                path_safe,
                formula,
                &tails,
                &shared_suffix,
            );
            if out.len() >= REPORT_WRITE_CHUNK {
                w.write_all(&out)?;
                out.clear();
            }
            // 子を持ち得るのはディレクトリだけ。空ディレクトリも積んで
            // 次の pop でパスを戻すため、ファイルでは子リストを参照しない。
            if node.kind == NodeKind::Dir {
                stack.push((tree.children(child), 0, child_parent_len, parent_safe));
            } else {
                path.truncate(child_parent_len);
                path_safe = parent_safe;
            }
        } else {
            stack.pop();
            path.truncate(parent_len);
            path_safe = saved_safe;
        }
    }
    if !out.is_empty() {
        w.write_all(&out)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn append_csv_row(
    out: &mut Vec<u8>,
    t: &Tree,
    n: &crate::scan::node::Node,
    i: u32,
    path: &str,
    path_safe: bool,
    formula: bool,
    tails: &[Vec<u8>; 2],
    shared_suffix: &[u8],
) {
    let shared_once = t
        .shared_once
        .as_ref()
        .and_then(|values| values.get(i as usize))
        .copied();

    if path_safe {
        if formula {
            out.push(b'\'');
        }
        out.extend_from_slice(path.as_bytes());
    } else {
        push_csv_field(out, path);
    }
    if n.kind == NodeKind::File && n.file_count == 1 && n.dir_count == 0 && n.err_count == 0 {
        if n.total_alloc == 0 && n.total_logical == 0 {
            out.extend_from_slice(b",false,0,0,1,0,0");
        } else {
            out.extend_from_slice(b",false,");
            push_u64(out, n.total_alloc);
            out.push(b',');
            push_u64(out, n.total_logical);
            out.extend_from_slice(b",1,0,0");
        }
    } else {
        out.extend_from_slice(if n.kind == NodeKind::Dir {
            b",true" as &[u8]
        } else {
            b",false"
        });
        out.push(b',');
        push_u64(out, n.total_alloc);
        out.push(b',');
        push_u64(out, n.total_logical);
        out.push(b',');
        push_u64(out, u64::from(n.file_count));
        out.push(b',');
        push_u64(out, u64::from(n.dir_count));
        out.push(b',');
        push_u64(out, u64::from(n.err_count));
    }
    out.extend_from_slice(&tails[usize::from(n.truncated)]);
    if let Some(value) = shared_once {
        push_u64(out, value);
    }
    out.extend_from_slice(shared_suffix);
}

/// UTC の ISO-8601 文字列を作る。
fn iso_from_unix(secs: i64, millis: u32) -> String {
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let (y, m, day) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        sod / 3600,
        (sod % 3600) / 60,
        sod % 60
    )
}

/// UTC の ISO-8601 日時。
pub fn iso_now() -> String {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    iso_from_unix(d.as_secs() as i64, d.subsec_millis())
}

/// レポートファイル名に使うローカル時刻のタイムスタンプ。
pub fn timestamp_slug() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    crate::timefmt::local_timestamp_slug(secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_mtime_cache_matches_direct_formatting() {
        let mut cache = JsonMtimeCache::default();
        let mut actual = Vec::new();
        let sequence = [10, 10, 0, 10, 20, 20, -1, -1, i64::MIN, i64::MIN, i64::MAX];
        for mtime in sequence {
            cache.push(&mut actual, mtime);
            actual.push(b',');
        }
        let mut expected = Vec::new();
        for mtime in sequence {
            if mtime == 0 {
                expected.extend_from_slice(b"null");
            } else {
                push_i64(&mut expected, mtime);
            }
            expected.push(b',');
        }
        assert_eq!(actual, expected);
    }

    #[test]
    fn json_escape() {
        assert_eq!(jstr("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
        assert_eq!(jstr("日本語"), "\"日本語\"");
        assert_eq!(jstr("\u{1}"), "\"\\u0001\"");
        assert_eq!(jstr("\u{7f}"), "\"\\u007f\"");
    }

    #[test]
    fn push_json_str_matches_jstr_around_ascii_fast_path() {
        for s in [
            "plain",
            "a\"b\\c\n",
            "日本語",
            "\u{1}",
            "\u{7f}",
            "a\u{85}b",
            "quote\"and\\slash",
            "tab\tline\nend",
        ] {
            let mut out = Vec::new();
            push_json_str(&mut out, s);
            assert_eq!(String::from_utf8(out).unwrap(), jstr(s), "{s:?}");
        }
    }

    #[test]
    fn csv_escape() {
        fn csv_field(s: &str) -> String {
            let mut out = Vec::new();
            push_csv_field(&mut out, s);
            String::from_utf8(out).unwrap()
        }
        assert_eq!(csv_field("plain"), "plain");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("a\"b"), "\"a\"\"b\"");
        // 数式インジェクション対策
        assert_eq!(csv_field("=cmd|calc"), "'=cmd|calc");
        assert_eq!(csv_field("+1"), "'+1");
        assert_eq!(csv_field("@x"), "'@x");
        assert_eq!(csv_field("-x,y"), "\"'-x,y\"");
        // 制御文字 (端末エスケープ) は無害化
        assert_eq!(csv_field("a\u{1b}]52;c\u{7}"), "a?]52;c?");
        // \r も制御文字として '?' に置換し、単独ではクォートしない
        assert_eq!(csv_field("a\rb"), "a?b");
        assert_eq!(csv_field("=a\rb"), "'=a?b");
    }

    #[test]
    fn build_meta_populates_utc_and_local_timestamps() {
        let dir = tempfile::tempdir().unwrap();
        let mut tree = crate::scan::node::Tree::with_root(dir.path().as_os_str(), 0);
        tree.aggregate();
        let outcome = ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: 1,
            dirs: 0,
            error_count: 0,
            bytes_alloc: 0,
            bytes_logical: 0,
            elapsed: std::time::Duration::from_millis(1),
            root: dir.path().to_path_buf(),
        };
        let meta = build_meta(
            &outcome,
            "/root",
            "local",
            "local",
            1,
            "{}",
            "allocated",
            true,
        );
        assert!(meta.generated_at.ends_with('Z'), "{:?}", meta.generated_at);
        assert!(meta.generated_at.contains('T'), "{:?}", meta.generated_at);
        assert!(!meta.generated_at_local.is_empty());
        assert!(
            meta.generated_at_local.chars().any(|c| c.is_ascii_digit()),
            "{:?}",
            meta.generated_at_local
        );
    }

    #[test]
    fn time_helpers() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        assert!(iso_now().starts_with("20"));
        assert_eq!(timestamp_slug().len(), 15);
    }

    #[cfg(unix)]
    #[test]
    fn private_report_file_does_not_follow_symlink() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        std::fs::write(&target, b"original").unwrap();
        let link = dir.path().join("report.json");
        symlink(&target, &link).unwrap();

        // exclusive 指定では既存シンボリックリンクを辿らずエラーになる
        assert!(create_private(&link, true).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"original");
        // 非 exclusive でもシンボリックリンクは辿らない
        assert!(create_private(&link, false).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"original");

        // 非 exclusive で新規作成したファイルは 0600
        let fresh = dir.path().join("fresh.json");
        let f = create_private(&fresh, false).unwrap();
        drop(f);
        let mode = std::fs::metadata(&fresh).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
