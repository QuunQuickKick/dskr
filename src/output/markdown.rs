use std::io::{self, Write};

use super::text::render_tree_html_escaped;
use super::{
    collect_top_dirs_and_files, count, human_bytes, md_code, md_text, percent,
    push_md_code_content, OutputOptions, PercentFormatCache, SizeFormatCache, ROW_WRITE_CHUNK,
};
use crate::l10n::{blocked_note, root_kind_display, shown_note};
use crate::report::ReportMeta;
use crate::scan::engine::ScanOutcome;

fn push_md_code_path(out: &mut String, path: &str, root_prefix: &str, escaped_root: &str) {
    out.push_str("<code>");
    if let Some(suffix) = path.strip_prefix(root_prefix) {
        out.push_str(escaped_root);
        push_md_code_content(out, suffix);
    } else {
        push_md_code_content(out, path);
    }
    out.push_str("</code>");
}

pub(crate) fn write_markdown(
    w: &mut dyn Write,
    outcome: &ScanOutcome,
    meta: &ReportMeta,
    opts: &OutputOptions,
) -> io::Result<()> {
    let root = outcome.tree.node(outcome.tree.root);
    let total = opts.metric(&outcome.tree, outcome.tree.root);
    let t = crate::l10n::report_labels(opts.locale);

    writeln!(w, "# {}: {}", t.h1, md_code(&meta.root))?;
    writeln!(w)?;
    writeln!(
        w,
        "- {}: {}",
        t.generated_at,
        md_text(&meta.generated_at_local)
    )?;
    writeln!(
        w,
        "- {}: {} ({})",
        t.target,
        md_code(&meta.root),
        root_kind_display(opts.locale, meta.root_kind)
    )?;
    if let Some(volume) = &meta.volume {
        if let Some(filesystem) = &volume.filesystem {
            writeln!(w, "- {}: {}", t.filesystem, md_text(filesystem))?;
        }
        match (volume.available_bytes, volume.total_bytes) {
            (Some(available), Some(total)) => writeln!(
                w,
                "- {}: {} / {}: {}",
                t.free_space,
                md_text(&human_bytes(opts, available)),
                t.total_space,
                md_text(&human_bytes(opts, total))
            )?,
            (Some(available), None) => writeln!(
                w,
                "- {}: {}",
                t.free_space,
                md_text(&human_bytes(opts, available))
            )?,
            _ => {}
        }
    }
    writeln!(
        w,
        "- {}: {} {} / {} {} / {:.2} {} / {} {}",
        t.scan,
        count(meta.entries),
        t.entries_unit,
        count(meta.dirs),
        t.folders_unit,
        meta.elapsed_ms as f64 / 1000.0,
        t.seconds_unit,
        meta.threads,
        t.threads_unit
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
        writeln!(w, "- **{}**", note)?;
    }
    if meta.cancelled {
        writeln!(w, "- **{}**", t.cancelled_note)?;
    }
    if meta.truncated {
        writeln!(w, "- **{}**", t.truncated_note)?;
    }
    if meta.errors > 0 {
        writeln!(w, "- **{}**", t.incomplete_note)?;
    }
    let blocked = outcome.tree.blocked_count();
    if blocked > 0 {
        writeln!(w, "- **{}**", blocked_note(opts.locale, blocked))?;
    }
    writeln!(w)?;

    writeln!(w, "## {}", t.summary)?;
    writeln!(w)?;
    writeln!(w, "| {} | {} |", t.item, t.value)?;
    writeln!(w, "|---|---:|")?;
    writeln!(
        w,
        "| {} ({}) | {} |",
        t.total,
        opts.metric_label(),
        human_bytes(opts, total)
    )?;
    writeln!(
        w,
        "| {} ({}) | {} |",
        t.total,
        t.apparent_total,
        human_bytes(opts, root.total_logical)
    )?;
    writeln!(
        w,
        "| {} | {} |",
        t.file_count,
        count(u64::from(root.file_count))
    )?;
    writeln!(
        w,
        "| {} | {} |",
        t.folder_count,
        count(u64::from(root.dir_count))
    )?;
    writeln!(w, "| {} | {} |", t.error_count, count(meta.errors))?;
    writeln!(w)?;

    let (dirs, files) = collect_top_dirs_and_files(outcome, meta, opts.top, opts.metric);
    let mut rows = String::with_capacity(ROW_WRITE_CHUNK);
    let mut size_cache = SizeFormatCache::default();
    let mut pct_cache = PercentFormatCache::default();
    let root_prefix = meta.root.trim_end_matches(['/', '\\']);
    let mut escaped_root = String::new();
    if !root_prefix.is_empty() {
        push_md_code_content(&mut escaped_root, root_prefix);
    }
    writeln!(w, "## {} ({})", t.largest_folders, dirs.len())?;
    writeln!(w)?;
    if dirs.is_empty() {
        writeln!(w, "{}", t.none)?;
    } else {
        writeln!(
            w,
            "| {} | {} | {} | {} |",
            t.ratio, t.size, t.file_count, t.path
        )?;
        writeln!(w, "|---:|---:|---:|---|")?;
        for e in &dirs {
            if rows.len() >= ROW_WRITE_CHUNK {
                w.write_all(rows.as_bytes())?;
                rows.clear();
            }
            rows.push_str("| ");
            pct_cache.push(&mut rows, percent(e.size, total), 0, 1);
            rows.push_str("% | ");
            size_cache.push(&mut rows, opts.size, e.size, 0);
            rows.push_str(" | ");
            crate::format::push_human_count(&mut rows, e.files);
            rows.push_str(" | ");
            push_md_code_path(&mut rows, &e.path, root_prefix, &escaped_root);
            rows.push_str(" |\n");
        }
        if !rows.is_empty() {
            w.write_all(rows.as_bytes())?;
            rows.clear();
        }
    }
    writeln!(w)?;

    writeln!(w, "## {} ({})", t.largest_files, files.len())?;
    writeln!(w)?;
    if files.is_empty() {
        writeln!(w, "{}", t.none)?;
    } else {
        writeln!(w, "| {} | {} | {} |", t.ratio, t.size, t.path)?;
        writeln!(w, "|---:|---:|---|")?;
        for e in &files {
            if rows.len() >= ROW_WRITE_CHUNK {
                w.write_all(rows.as_bytes())?;
                rows.clear();
            }
            rows.push_str("| ");
            pct_cache.push(&mut rows, percent(e.size, total), 0, 1);
            rows.push_str("% | ");
            size_cache.push(&mut rows, opts.size, e.size, 0);
            rows.push_str(" | ");
            push_md_code_path(&mut rows, &e.path, root_prefix, &escaped_root);
            rows.push_str(" |\n");
        }
        if !rows.is_empty() {
            w.write_all(rows.as_bytes())?;
            rows.clear();
        }
    }
    writeln!(w)?;

    if !outcome.errors.is_empty() {
        writeln!(w, "## {}", t.error_count)?;
        writeln!(w)?;
        if (outcome.errors.len() as u64) < meta.errors {
            writeln!(
                w,
                "{}.",
                shown_note(opts.locale, meta.errors, outcome.errors.len())
            )?;
            writeln!(w)?;
        }
        writeln!(w, "| {} | {} |", t.path, t.contents)?;
        writeln!(w, "|---|---|")?;
        for e in &outcome.errors {
            writeln!(
                w,
                "| {} | {} |",
                md_code(&e.path),
                md_text(&crate::l10n::scan_error_message(opts.locale, &e.kind))
            )?;
        }
        writeln!(w)?;
    }

    if opts.depth > 0 {
        let tree = render_tree_html_escaped(outcome, meta, opts);
        writeln!(w, "<details>")?;
        writeln!(
            w,
            "<summary>{}</summary>",
            crate::l10n::folder_tree_summary(opts.locale, opts.depth)
        )?;
        writeln!(w)?;
        writeln!(w, "<pre>")?;
        w.write_all(tree.trim_end().as_bytes())?;
        writeln!(w)?;
        writeln!(w, "</pre>")?;
        writeln!(w)?;
        writeln!(w, "</details>")?;
    }

    Ok(())
}
