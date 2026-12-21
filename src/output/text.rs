use std::io::{self, Write};
use std::path::MAIN_SEPARATOR;

use super::{
    ansi, collect_all, collect_top, collect_top_dirs_and_files, collect_top_sorted, count,
    human_bytes, percent, sanitize, sort_children_for, sort_entries, OutputOptions,
    PercentFormatCache, SizeFormatCache, ROW_WRITE_CHUNK,
};
use crate::l10n::{blocked_note, root_kind_display, text_errors_header};
use crate::report::ReportMeta;
use crate::scan::engine::ScanOutcome;
use crate::scan::node::{NodeKind, Tree};
use crate::sort::{SortDir, SortField};

pub(crate) fn write_report(
    w: &mut dyn Write,
    outcome: &ScanOutcome,
    meta: &ReportMeta,
    opts: &OutputOptions,
) -> io::Result<()> {
    let root = outcome.tree.node(outcome.tree.root);
    let total = opts.metric(&outcome.tree, outcome.tree.root);
    let color = opts.color;
    let t = crate::l10n::report_labels(opts.locale);
    let l = |ja: &'static str, en: &'static str| -> String {
        // 桁合わせ用のラベル列 (表示幅 11 + ": ")。
        let s = match opts.locale {
            crate::locale::Locale::Ja => ja,
            crate::locale::Locale::En => en,
        };
        let pad = 11usize.saturating_sub(unicode_width::UnicodeWidthStr::width(s));
        format!("{s}{}: ", " ".repeat(pad))
    };

    writeln!(w, "{}", ansi(t.title, "1", color))?;
    writeln!(w, "{}{}", l(t.target, t.target), sanitize(&meta.root))?;
    writeln!(
        w,
        "{}{}",
        l(t.kind, t.kind),
        root_kind_display(opts.locale, meta.root_kind)
    )?;
    if let Some(volume) = &meta.volume {
        if let Some(filesystem) = &volume.filesystem {
            writeln!(
                w,
                "{}{}",
                l(t.filesystem, t.filesystem),
                sanitize(filesystem)
            )?;
        }
        match (volume.available_bytes, volume.total_bytes) {
            (Some(available), Some(total)) => writeln!(
                w,
                "{}{} / {}: {}",
                l(t.free_space, t.free_space),
                human_bytes(opts, available),
                t.total_space,
                human_bytes(opts, total)
            )?,
            (Some(available), None) => writeln!(
                w,
                "{}{}",
                l(t.free_space, t.free_space),
                human_bytes(opts, available)
            )?,
            _ => {}
        }
    }
    writeln!(
        w,
        "{}{}",
        l(t.generated_at, t.generated_at),
        sanitize(&meta.generated_at_local)
    )?;
    writeln!(
        w,
        "{}{} {} / {} {} / {:.2} {} / {} {}",
        l(t.scan, t.scan),
        count(meta.entries),
        t.entries_unit,
        count(meta.dirs),
        t.folders_unit,
        meta.elapsed_ms as f64 / 1000.0,
        t.seconds_unit,
        meta.threads,
        t.threads_unit
    )?;
    let metric = opts.metric_label();
    let apparent = t.apparent_total;
    writeln!(
        w,
        "{}{} ({metric}) / {} ({apparent})",
        l(t.total, t.total),
        human_bytes(opts, total),
        human_bytes(opts, root.total_logical)
    )?;
    let shared_value = outcome
        .tree
        .shared_blocks
        .shared_blocks_once
        .map(|value| human_bytes(opts, value));
    if let Some(note) = crate::l10n::shared_blocks_note(
        opts.locale,
        &outcome.tree.shared_blocks,
        shared_value.as_deref(),
    ) {
        writeln!(w, "{}", ansi(&note, "33", color))?;
    }
    writeln!(
        w,
        "{}{}   {}: {}   {}: {}",
        l(t.files, t.files),
        count(u64::from(root.file_count)),
        match opts.locale {
            crate::locale::Locale::Ja => "フォルダ",
            crate::locale::Locale::En => "Folders",
        },
        count(u64::from(root.dir_count)),
        match opts.locale {
            crate::locale::Locale::Ja => "エラー",
            crate::locale::Locale::En => "Errors",
        },
        count(meta.errors)
    )?;
    if meta.cancelled {
        writeln!(w, "{}", ansi(t.cancelled_note, "33", color))?;
    }
    if meta.truncated {
        writeln!(w, "{}", ansi(t.truncated_note, "33", color))?;
    }
    if meta.errors > 0 {
        writeln!(w, "{}", ansi(t.incomplete_note, "33", color))?;
    }
    let blocked = outcome.tree.blocked_count();
    if blocked > 0 {
        writeln!(
            w,
            "{}",
            ansi(&blocked_note(opts.locale, blocked), "33", color)
        )?;
    }

    let (dirs, files) = collect_top_dirs_and_files(outcome, meta, opts.top, opts.metric);
    let root_prefix = meta.root.trim_end_matches(['/', '\\']);
    let mut sanitized_root = String::new();
    if !root_prefix.is_empty() {
        crate::format::push_sanitized_display(&mut sanitized_root, root_prefix);
    }
    writeln!(w)?;
    writeln!(
        w,
        "{}",
        ansi(
            &format!("{} ({}):", t.largest_folders, dirs.len()),
            "1",
            color
        )
    )?;
    if dirs.is_empty() {
        writeln!(w, "  {}", t.none)?;
    }
    let mut rows = String::with_capacity(ROW_WRITE_CHUNK);
    let mut size_cache = SizeFormatCache::default();
    let mut count_buf = String::with_capacity(24);
    let mut pct_cache = PercentFormatCache::default();
    for e in &dirs {
        if rows.len() >= ROW_WRITE_CHUNK {
            w.write_all(rows.as_bytes())?;
            rows.clear();
        }
        rows.push_str("  ");
        size_cache.push(&mut rows, opts.size, e.size, 12);
        rows.push_str("  ");
        pct_cache.push(&mut rows, percent(e.size, total), 5, 1);
        rows.push_str("%  ");
        push_right_aligned_count(&mut rows, &mut count_buf, e.files, 10);
        rows.push_str("  ");
        if color {
            rows.push_str("\x1b[36m");
        }
        push_sanitized_path(&mut rows, &e.path, root_prefix, &sanitized_root);
        if color {
            rows.push_str("\x1b[0m");
        }
        rows.push('\n');
    }
    if !rows.is_empty() {
        w.write_all(rows.as_bytes())?;
        rows.clear();
    }

    writeln!(w)?;
    writeln!(
        w,
        "{}",
        ansi(
            &format!("{} ({}):", t.largest_files, files.len()),
            "1",
            color
        )
    )?;
    if files.is_empty() {
        writeln!(w, "  {}", t.none)?;
    }
    for e in &files {
        if rows.len() >= ROW_WRITE_CHUNK {
            w.write_all(rows.as_bytes())?;
            rows.clear();
        }
        rows.push_str("  ");
        size_cache.push(&mut rows, opts.size, e.size, 12);
        rows.push_str("  ");
        pct_cache.push(&mut rows, percent(e.size, total), 5, 1);
        rows.push_str("%  ");
        push_sanitized_path(&mut rows, &e.path, root_prefix, &sanitized_root);
        rows.push('\n');
    }
    if !rows.is_empty() {
        w.write_all(rows.as_bytes())?;
    }

    if !outcome.errors.is_empty() {
        let limit = if opts.top == 0 {
            usize::MAX
        } else {
            opts.top.max(1)
        };
        writeln!(w)?;
        writeln!(
            w,
            "{}",
            ansi(
                &text_errors_header(opts.locale, meta.errors, outcome.errors.len().min(limit)),
                "1",
                color
            )
        )?;
        for e in outcome.errors.iter().take(limit) {
            writeln!(
                w,
                "  {}: {}",
                ansi(&sanitize(&e.path), "33", color),
                sanitize(&crate::l10n::scan_error_message(opts.locale, &e.kind))
            )?;
        }
    }

    Ok(())
}

pub(crate) fn write_flat(
    w: &mut dyn Write,
    outcome: &ScanOutcome,
    meta: &ReportMeta,
    opts: &OutputOptions,
) -> io::Result<()> {
    let total = super::root_total(outcome, opts.metric);
    // 既定のサイズ降順は従来の高速経路を維持する。名前順は ASCII 比較の
    // fast path を効かせて全件を並び替え、それ以外の top > 0 は上位 N 件だけを
    // 有界ヒープで集める。無制限 (top == 0) は全件を並び替える。
    let entries =
        if opts.sort_field == SortField::Size && opts.sort_dir == SortDir::Desc && opts.top > 0 {
            collect_top(outcome, meta, opts.top, opts.metric)
        } else if opts.sort_field != SortField::Name && opts.top > 0 {
            collect_top_sorted(outcome, meta, opts)
        } else {
            let mut all = collect_all(outcome, meta, opts.metric);
            sort_entries(&mut all, opts.sort_field, opts.sort_dir, opts.top);
            all
        };
    let mut rows = String::with_capacity(ROW_WRITE_CHUNK);
    let mut size_cache = SizeFormatCache::default();
    let mut pct_cache = PercentFormatCache::default();
    let root_prefix = meta.root.trim_end_matches(['/', '\\']);
    let mut sanitized_root = String::new();
    if !root_prefix.is_empty() {
        crate::format::push_sanitized_display(&mut sanitized_root, root_prefix);
    }
    for e in entries {
        if rows.len() >= ROW_WRITE_CHUNK {
            w.write_all(rows.as_bytes())?;
            rows.clear();
        }
        size_cache.push(&mut rows, opts.size, e.size, 12);
        rows.push_str("  ");
        pct_cache.push(&mut rows, percent(e.size, total), 5, 1);
        rows.push_str("%  ");
        if opts.color && e.kind == NodeKind::Dir {
            rows.push_str("\x1b[36m");
        }
        push_sanitized_path(&mut rows, &e.path, root_prefix, &sanitized_root);
        match e.kind {
            NodeKind::Dir => {
                if !rows.ends_with(['/', '\\']) {
                    rows.push(MAIN_SEPARATOR);
                }
                if opts.color {
                    rows.push_str("\x1b[0m");
                }
            }
            NodeKind::Other => rows.push_str(" (link)"),
            NodeKind::Blocked => rows.push_str(match opts.locale {
                crate::locale::Locale::Ja => " (対象外)",
                crate::locale::Locale::En => " (skipped)",
            }),
            NodeKind::File => {}
        }
        rows.push('\n');
    }
    if !rows.is_empty() {
        w.write_all(rows.as_bytes())?;
    }
    Ok(())
}

fn push_sanitized_path(out: &mut String, path: &str, root_prefix: &str, sanitized_root: &str) {
    if let Some(suffix) = path.strip_prefix(root_prefix) {
        out.push_str(sanitized_root);
        crate::format::push_sanitized_display(out, suffix);
    } else {
        crate::format::push_sanitized_display(out, path);
    }
}

fn push_right_aligned_count(out: &mut String, count_buf: &mut String, count: u64, width: usize) {
    count_buf.clear();
    crate::format::push_human_count(count_buf, count);
    for _ in 0..width.saturating_sub(count_buf.len()) {
        out.push(' ');
    }
    out.push_str(count_buf);
}

pub(crate) fn render_tree(
    outcome: &ScanOutcome,
    meta: &ReportMeta,
    opts: &OutputOptions,
    color: bool,
) -> String {
    render_tree_inner(outcome, meta, opts, color, false)
}

/// Markdown / HTML の `<pre>` 埋め込み用。HTML エスケープを描画時に適用する。
pub(crate) fn render_tree_html_escaped(
    outcome: &ScanOutcome,
    meta: &ReportMeta,
    opts: &OutputOptions,
) -> String {
    render_tree_inner(outcome, meta, opts, false, true)
}

fn render_tree_inner(
    outcome: &ScanOutcome,
    meta: &ReportMeta,
    opts: &OutputOptions,
    color: bool,
    escape_html: bool,
) -> String {
    let tree = &outcome.tree;
    let root_idx = tree.root;
    let total = super::root_total(outcome, opts.metric);
    let t = crate::l10n::report_labels(opts.locale);
    let mut out = if opts.depth > 0 && opts.top == 0 {
        let lines = count_visible_tree_lines(tree, root_idx, 1, opts.depth);
        String::with_capacity(
            lines
                .saturating_add(1)
                .saturating_mul(64)
                .min(64 * 1024 * 1024),
        )
    } else {
        String::new()
    };
    let root = tree.node(root_idx);
    let root_label = sanitize(&meta.root);
    let root_label = if escape_html {
        let mut escaped = String::with_capacity(root_label.len());
        super::push_html_escape(&mut escaped, &root_label);
        escaped
    } else {
        root_label
    };
    out.push_str(&format!(
        "{}  {}  {} {}\n",
        ansi(&root_label, "1", color),
        human_bytes(opts, opts.metric(&outcome.tree, outcome.tree.root)),
        count(u64::from(root.file_count)),
        t.files_unit
    ));
    if opts.depth > 0 {
        let mut prefix = String::new();
        render_children(
            &mut out,
            tree,
            root_idx,
            &mut prefix,
            1,
            total,
            opts,
            color,
            escape_html,
        );
    }
    out
}

/// 描画対象になるツリー行数を見積もる。`opts.top == 0` 専用。
fn count_visible_tree_lines(tree: &Tree, parent: u32, depth: usize, max_depth: usize) -> usize {
    let kids = tree.children(parent);
    let mut lines = kids.len();
    if depth < max_depth {
        for &idx in kids {
            if tree.node(idx).kind == NodeKind::Dir {
                lines =
                    lines.saturating_add(count_visible_tree_lines(tree, idx, depth + 1, max_depth));
            }
        }
    }
    lines
}

fn glyphs(ascii: bool) -> (&'static str, &'static str, &'static str, &'static str) {
    if ascii {
        ("|-- ", "`-- ", "|   ", "    ")
    } else {
        ("├─ ", "└─ ", "│   ", "    ")
    }
}

#[allow(clippy::too_many_arguments)]
fn render_children(
    out: &mut String,
    tree: &Tree,
    parent: u32,
    prefix: &mut String,
    depth: usize,
    total: u64,
    opts: &OutputOptions,
    color: bool,
    escape_html: bool,
) {
    if opts.depth == 0 || depth > opts.depth {
        return;
    }
    let (branch, last, vertical, space) = glyphs(opts.ascii);
    let mut kids = sort_children_for(tree, parent, opts);
    let total_kids = kids.len();
    if opts.top > 0 {
        kids.truncate(opts.top);
    }
    let shown = kids.len();
    // 1 行あたりの目安を先に確保し、大きなツリーでの再確保を抑える。
    out.reserve(shown.saturating_mul(64).min(1 << 20));
    let mut size_cache = SizeFormatCache::default();
    let mut pct_cache = PercentFormatCache::default();

    for (i, &idx) in kids.iter().enumerate() {
        let is_last = i + 1 == shown && shown == total_kids;
        let connector = if is_last { last } else { branch };
        let (node, name_os) = tree.node_and_name(idx);
        let size = opts.metric(tree, idx);
        let pct = percent(size, total);
        let kind_color = match node.kind {
            NodeKind::Dir => "36",
            NodeKind::Other | NodeKind::Blocked => "2",
            NodeKind::File => "0",
        };
        out.push_str(prefix);
        out.push_str(connector);
        if color {
            out.push_str("\x1b[");
            out.push_str(kind_color);
            out.push('m');
        }
        push_display_name(out, node, name_os, opts.locale, escape_html);
        if color {
            out.push_str("\x1b[0m");
        }
        out.push_str("  ");
        size_cache.push(out, opts.size, size, 10);
        out.push_str("  ");
        pct_cache.push(out, pct, 5, 1);
        out.push('%');
        if node.kind == NodeKind::Dir {
            let unit = match opts.locale {
                crate::locale::Locale::Ja => "ファイル",
                crate::locale::Locale::En => "files",
            };
            out.push_str("  (");
            crate::format::push_human_count(out, u64::from(node.file_count));
            out.push(' ');
            out.push_str(unit);
            out.push(')');
        }
        out.push('\n');

        if node.kind == NodeKind::Dir && depth < opts.depth {
            let prefix_len = prefix.len();
            prefix.push_str(if is_last { space } else { vertical });
            render_children(
                out,
                tree,
                idx,
                prefix,
                depth + 1,
                total,
                opts,
                color,
                escape_html,
            );
            prefix.truncate(prefix_len);
        }
    }

    if shown < total_kids {
        out.push_str(prefix);
        out.push_str(last);
        out.push_str("... (");
        crate::format::push_u64(out, (total_kids - shown) as u64);
        out.push_str(" more)\n");
    }
}

fn push_display_name(
    out: &mut String,
    node: &crate::scan::node::Node,
    name: &std::ffi::OsStr,
    locale: crate::locale::Locale,
    escape_html: bool,
) {
    if escape_html {
        push_sanitized_os_str_html(out, name);
    } else {
        crate::format::push_sanitized_os_str(out, name);
    }
    match node.kind {
        NodeKind::Dir => out.push('/'),
        NodeKind::Other => out.push_str(" (link)"),
        NodeKind::Blocked => out.push_str(match locale {
            crate::locale::Locale::Ja => " (対象外)",
            crate::locale::Locale::En => " (skipped)",
        }),
        NodeKind::File => {}
    }
}

fn push_sanitized_os_str_html(out: &mut String, name: &std::ffi::OsStr) {
    let bytes = name.as_encoded_bytes();
    if bytes
        .iter()
        .all(|&b| (0x20..0x7f).contains(&b) && !matches!(b, b'&' | b'<' | b'>' | b'"' | b'\''))
    {
        // SAFETY: 印字可能 ASCII のみなので UTF-8 として妥当。
        out.push_str(unsafe { std::str::from_utf8_unchecked(bytes) });
        return;
    }
    let mut sanitized = String::new();
    crate::format::push_sanitized_os_str(&mut sanitized, name);
    super::push_html_escape(out, &sanitized);
}
