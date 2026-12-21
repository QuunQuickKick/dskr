use std::io::{self, Write};

use super::text::render_tree;
use super::{
    collect_top_dirs_and_files, count, html_escape, human_bytes, percent, push_html_escape,
    write_html_escape_pre, OutputOptions, PercentFormatCache, SizeFormatCache, ROW_WRITE_CHUNK,
};
use crate::l10n::{blocked_note, root_kind_display, shown_note};
use crate::report::ReportMeta;
use crate::scan::engine::ScanOutcome;

const STYLE: &str = r#"<style>
:root { color-scheme: light dark; }
body { font-family: system-ui, -apple-system, "Segoe UI", sans-serif; margin: 2rem auto; max-width: 1100px; padding: 0 1rem; line-height: 1.5; }
h1 { font-size: 1.5rem; margin-bottom: 0.2rem; }
h2 { font-size: 1.1rem; margin-top: 2rem; border-bottom: 1px solid #8884; padding-bottom: 0.2rem; }
.meta { color: #777; font-size: 0.9rem; }
.cards { display: flex; flex-wrap: wrap; gap: 1rem; margin: 1rem 0; }
.card { border: 1px solid #8884; border-radius: 8px; padding: 0.6rem 1rem; min-width: 10rem; }
.card .label { font-size: 0.8rem; color: #777; }
.card .value { font-size: 1.2rem; font-weight: 600; }
table { border-collapse: collapse; width: 100%; font-size: 0.92rem; }
th, td { text-align: left; padding: 0.35rem 0.6rem; border-bottom: 1px solid #8883; vertical-align: top; }
th { cursor: pointer; user-select: none; white-space: nowrap; }
td.num, th.num { text-align: right; white-space: nowrap; }
code { word-break: break-all; }
.bar { display: inline-block; width: 6rem; height: 0.6rem; background: #8883; border-radius: 3px; overflow: hidden; margin-left: 0.4rem; vertical-align: middle; }
.bar > span { display: block; height: 100%; background: #4a9; }
pre { overflow-x: auto; font-size: 0.85rem; }
details { margin-top: 1rem; }
.warn { color: #b80; }
</style>"#;

const SCRIPT: &str = r#"<script>
document.querySelectorAll('table.sortable th').forEach(function (th, index) {
  th.addEventListener('click', function () {
    var table = th.closest('table');
    var tbody = table.tBodies[0];
    var rows = Array.prototype.slice.call(tbody.rows);
    var dir = th.getAttribute('data-dir') === 'desc' ? 1 : -1;
    th.setAttribute('data-dir', dir === 1 ? 'desc' : 'asc');
    rows.sort(function (a, b) {
      var ac = a.cells[index], bc = b.cells[index];
      var av = ac.getAttribute('data-value') || ac.textContent;
      var bv = bc.getAttribute('data-value') || bc.textContent;
      var an = Number(av), bn = Number(bv);
      if (!isNaN(an) && !isNaN(bn)) { return (an - bn) * dir; }
      return av.localeCompare(bv) * dir;
    });
    rows.forEach(function (row) { tbody.appendChild(row); });
  });
});
</script>"#;

pub(crate) fn write_html(
    w: &mut dyn Write,
    outcome: &ScanOutcome,
    meta: &ReportMeta,
    opts: &OutputOptions,
) -> io::Result<()> {
    let root = outcome.tree.node(outcome.tree.root);
    let total = opts.metric(&outcome.tree, outcome.tree.root);
    let root_label = html_escape(&meta.root);
    let t = crate::l10n::report_labels(opts.locale);
    let lang = match opts.locale {
        crate::locale::Locale::Ja => "ja",
        crate::locale::Locale::En => "en",
    };

    writeln!(w, "<!DOCTYPE html>")?;
    writeln!(w, "<html lang=\"{lang}\"><head><meta charset=\"utf-8\">")?;
    writeln!(
        w,
        "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">"
    )?;
    writeln!(
        w,
        "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'\">"
    )?;
    writeln!(w, "<title>{} - {root_label}</title>", t.title)?;
    w.write_all(STYLE.as_bytes())?;
    w.write_all(b"</head><body>")?;

    writeln!(w, "<h1>{}</h1>", t.h1)?;
    writeln!(w, "<div class=\"meta\"><code>{root_label}</code></div>")?;
    if let Some(volume) = &meta.volume {
        if let Some(filesystem) = &volume.filesystem {
            writeln!(
                w,
                "<div class=\"meta\">{}: {}</div>",
                t.filesystem,
                html_escape(filesystem)
            )?;
        }
        match (volume.available_bytes, volume.total_bytes) {
            (Some(available), Some(total)) => writeln!(
                w,
                "<div class=\"meta\">{}: {} / {}: {}</div>",
                t.free_space,
                html_escape(&human_bytes(opts, available)),
                t.total_space,
                html_escape(&human_bytes(opts, total))
            )?,
            (Some(available), None) => writeln!(
                w,
                "<div class=\"meta\">{}: {}</div>",
                t.free_space,
                html_escape(&human_bytes(opts, available))
            )?,
            _ => {}
        }
    }
    writeln!(
        w,
        "<div class=\"meta\">{}: {} / {} / {} {} / {:.2} {}</div>",
        t.generated,
        html_escape(&meta.generated_at),
        root_kind_display(opts.locale, meta.root_kind),
        meta.threads,
        t.threads_unit,
        meta.elapsed_ms as f64 / 1000.0,
        t.seconds_unit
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
        writeln!(w, "<p class=\"meta\">{}</p>", html_escape(&note))?;
    }
    if meta.cancelled {
        writeln!(w, "<p class=\"warn\">{}</p>", t.cancelled_note)?;
    }
    if meta.truncated {
        writeln!(w, "<p class=\"warn\">{}</p>", t.truncated_note)?;
    }
    if meta.errors > 0 {
        writeln!(w, "<p class=\"warn\">{}</p>", t.incomplete_note)?;
    }
    let blocked = outcome.tree.blocked_count();
    if blocked > 0 {
        writeln!(
            w,
            "<p class=\"warn\">{}</p>",
            blocked_note(opts.locale, blocked)
        )?;
    }

    writeln!(w, "<div class=\"cards\">")?;
    card(
        w,
        &format!("{} ({})", t.total, opts.metric_label()),
        &human_bytes(opts, total),
    )?;
    card(w, t.apparent_total, &human_bytes(opts, root.total_logical))?;
    card(w, t.file_count, &count(u64::from(root.file_count)))?;
    card(w, t.folder_count, &count(u64::from(root.dir_count)))?;
    card(w, t.error_count, &count(meta.errors))?;
    if blocked > 0 {
        card(w, t.skipped_folders, &count(blocked))?;
    }
    writeln!(w, "</div>")?;

    let (dirs, files) = collect_top_dirs_and_files(outcome, meta, opts.top, opts.metric);
    let mut rows = String::with_capacity(ROW_WRITE_CHUNK);
    let mut size_cache = SizeFormatCache::default();
    let mut pct4 = PercentFormatCache::default();
    let mut pct1 = PercentFormatCache::default();
    let root_prefix = meta.root.trim_end_matches(['/', '\\']);
    let mut escaped_root = String::new();
    if !root_prefix.is_empty() {
        push_html_escape(&mut escaped_root, root_prefix);
    }
    writeln!(w, "<h2>{} ({})</h2>", t.largest_folders, dirs.len())?;
    if dirs.is_empty() {
        writeln!(w, "<p>{}</p>", t.none)?;
    } else {
        writeln!(w, "<table class=\"sortable\"><thead><tr>")?;
        writeln!(
            w,
            "<th class=\"num\">{}</th><th class=\"num\">{}</th><th class=\"num\">{}</th><th>{}</th>",
            t.ratio, t.size, t.file_count, t.path
        )?;
        writeln!(w, "</tr></thead><tbody>")?;
        for e in &dirs {
            if rows.len() >= ROW_WRITE_CHUNK {
                w.write_all(rows.as_bytes())?;
                rows.clear();
            }
            let p = percent(e.size, total);
            rows.push_str("<tr>\n<td class=\"num\" data-value=\"");
            pct4.push(&mut rows, p, 0, 4);
            rows.push_str("\">");
            pct1.push(&mut rows, p, 0, 1);
            rows.push_str("%<span class=\"bar\"><span style=\"width:");
            pct1.push(&mut rows, p, 0, 1);
            rows.push_str("%\"></span></span></td>\n<td class=\"num\" data-value=\"");
            crate::format::push_u64(&mut rows, e.size);
            rows.push_str("\">");
            size_cache.push(&mut rows, opts.size, e.size, 0);
            rows.push_str("</td>\n<td class=\"num\" data-value=\"");
            crate::format::push_u64(&mut rows, e.files);
            rows.push_str("\">");
            crate::format::push_human_count(&mut rows, e.files);
            rows.push_str("</td>\n<td><code>");
            push_html_escaped_path(&mut rows, &e.path, root_prefix, &escaped_root);
            rows.push_str("</code></td>\n</tr>\n");
        }
        if !rows.is_empty() {
            w.write_all(rows.as_bytes())?;
            rows.clear();
        }
        writeln!(w, "</tbody></table>")?;
    }

    writeln!(w, "<h2>{} ({})</h2>", t.largest_files, files.len())?;
    if files.is_empty() {
        writeln!(w, "<p>{}</p>", t.none)?;
    } else {
        writeln!(w, "<table class=\"sortable\"><thead><tr>")?;
        writeln!(
            w,
            "<th class=\"num\">{}</th><th class=\"num\">{}</th><th>{}</th>",
            t.ratio, t.size, t.path
        )?;
        writeln!(w, "</tr></thead><tbody>")?;
        for e in &files {
            if rows.len() >= ROW_WRITE_CHUNK {
                w.write_all(rows.as_bytes())?;
                rows.clear();
            }
            let p = percent(e.size, total);
            rows.push_str("<tr>\n<td class=\"num\" data-value=\"");
            pct4.push(&mut rows, p, 0, 4);
            rows.push_str("\">");
            pct1.push(&mut rows, p, 0, 1);
            rows.push_str("%</td>\n<td class=\"num\" data-value=\"");
            crate::format::push_u64(&mut rows, e.size);
            rows.push_str("\">");
            size_cache.push(&mut rows, opts.size, e.size, 0);
            rows.push_str("</td>\n<td><code>");
            push_html_escaped_path(&mut rows, &e.path, root_prefix, &escaped_root);
            rows.push_str("</code></td>\n</tr>\n");
        }
        if !rows.is_empty() {
            w.write_all(rows.as_bytes())?;
            rows.clear();
        }
        writeln!(w, "</tbody></table>")?;
    }

    if !outcome.errors.is_empty() {
        writeln!(w, "<h2>{}</h2>", t.error_count)?;
        if (outcome.errors.len() as u64) < meta.errors {
            writeln!(
                w,
                "<p class=\"warn\">{}</p>",
                shown_note(opts.locale, meta.errors, outcome.errors.len())
            )?;
        }
        writeln!(
            w,
            "<table><thead><tr><th>{}</th><th>{}</th></tr></thead><tbody>",
            t.path, t.contents
        )?;
        for e in &outcome.errors {
            writeln!(
                w,
                "<tr><td><code>{}</code></td><td>{}</td></tr>",
                html_escape(&e.path),
                html_escape(&crate::l10n::scan_error_message(opts.locale, &e.kind))
            )?;
        }
        writeln!(w, "</tbody></table>")?;
    }

    if opts.depth > 0 {
        let tree = render_tree(outcome, meta, opts, false);
        write!(
            w,
            "<details><summary>{}</summary><pre>",
            crate::l10n::folder_tree_summary(opts.locale, opts.depth),
        )?;
        write_html_escape_pre(w, tree.trim_end())?;
        writeln!(w, "</pre></details>")?;
    }

    w.write_all(SCRIPT.as_bytes())?;
    w.write_all(b"</body></html>\n")?;
    Ok(())
}

fn push_html_escaped_path(out: &mut String, path: &str, root_prefix: &str, escaped_root: &str) {
    if let Some(suffix) = path.strip_prefix(root_prefix) {
        out.push_str(escaped_root);
        push_html_escape(out, suffix);
    } else {
        push_html_escape(out, path);
    }
}

fn card(w: &mut dyn Write, label: &str, value: &str) -> io::Result<()> {
    writeln!(
        w,
        "<div class=\"card\"><div class=\"label\">{}</div><div class=\"value\">{}</div></div>",
        html_escape(label),
        html_escape(value)
    )
}
