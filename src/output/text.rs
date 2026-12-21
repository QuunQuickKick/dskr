use std::io::{self, Write};
use std::path::MAIN_SEPARATOR;

use super::{
    ansi, collect_all, collect_top, collect_top_dirs_and_files, collect_top_sorted, count,
    human_bytes, percent, sanitize, sort_children_for, sort_entries, OutputOptions,
    PercentFormatCache, SizeFormatCache,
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
        meta.generated_at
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
    let mut line = String::with_capacity(256);
    let mut size_cache = SizeFormatCache::default();
    let mut count_buf = String::with_capacity(24);
    let mut pct_cache = PercentFormatCache::default();
    for e in &dirs {
        line.clear();
        line.push_str("  ");
        size_cache.push(&mut line, opts.size, e.size, 12);
        line.push_str("  ");
        pct_cache.push(&mut line, percent(e.size, total), 5, 1);
        line.push_str("%  ");
        push_right_aligned_count(&mut line, &mut count_buf, e.files, 10);
        line.push_str("  ");
        if color {
            line.push_str("\x1b[36m");
        }
        push_sanitized_path(&mut line, &e.path, root_prefix, &sanitized_root);
        if color {
            line.push_str("\x1b[0m");
        }
        line.push('\n');
        w.write_all(line.as_bytes())?;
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
        line.clear();
        line.push_str("  ");
        size_cache.push(&mut line, opts.size, e.size, 12);
        line.push_str("  ");
        pct_cache.push(&mut line, percent(e.size, total), 5, 1);
        line.push_str("%  ");
        push_sanitized_path(&mut line, &e.path, root_prefix, &sanitized_root);
        line.push('\n');
        w.write_all(line.as_bytes())?;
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
    let mut line = String::with_capacity(256);
    let mut size_cache = SizeFormatCache::default();
    let mut pct_cache = PercentFormatCache::default();
    let root_prefix = meta.root.trim_end_matches(['/', '\\']);
    let mut sanitized_root = String::new();
    if !root_prefix.is_empty() {
        crate::format::push_sanitized_display(&mut sanitized_root, root_prefix);
    }
    for e in entries {
        line.clear();
        size_cache.push(&mut line, opts.size, e.size, 12);
        line.push_str("  ");
        pct_cache.push(&mut line, percent(e.size, total), 5, 1);
        line.push_str("%  ");
        if opts.color && e.kind == NodeKind::Dir {
            line.push_str("\x1b[36m");
        }
        push_sanitized_path(&mut line, &e.path, root_prefix, &sanitized_root);
        match e.kind {
            NodeKind::Dir => {
                if !line.ends_with(['/', '\\']) {
                    line.push(MAIN_SEPARATOR);
                }
                if opts.color {
                    line.push_str("\x1b[0m");
                }
            }
            NodeKind::Other => line.push_str(" (link)"),
            NodeKind::Blocked => line.push_str(match opts.locale {
                crate::locale::Locale::Ja => " (対象外)",
                crate::locale::Locale::En => " (skipped)",
            }),
            NodeKind::File => {}
        }
        line.push('\n');
        w.write_all(line.as_bytes())?;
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
    let tree = &outcome.tree;
    let root_idx = tree.root;
    let total = super::root_total(outcome, opts.metric);
    let t = crate::l10n::report_labels(opts.locale);
    let mut out = String::new();
    let root = tree.node(root_idx);
    out.push_str(&format!(
        "{}  {}  {} {}\n",
        ansi(&sanitize(&meta.root), "1", color),
        human_bytes(opts, opts.metric(&outcome.tree, outcome.tree.root)),
        count(u64::from(root.file_count)),
        t.files_unit
    ));
    if opts.depth > 0 {
        let mut prefix = String::new();
        render_children(&mut out, tree, root_idx, &mut prefix, 1, total, opts, color);
    }
    out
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
        push_display_name(out, node, name_os, opts.locale);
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
            render_children(out, tree, idx, prefix, depth + 1, total, opts, color);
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
) {
    crate::format::push_sanitized_os_str(out, name);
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
