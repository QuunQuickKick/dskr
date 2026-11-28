use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::app::{App, ExportFocus, Mode, EXPORT_FORMATS};
use crate::format::{human_count, pct, sanitize_display};
use crate::path::short_path_display;
use crate::scan::node::{NodeKind, Tree};
use crate::sort::SortField;
use crate::timefmt;

const SELECTED_BG: Color = Color::Rgb(45, 50, 70);

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();

    // ヘルプは全画面表示にして、下のフッターと重ならないようにする。
    if app.mode == Mode::Help {
        draw_help(f, app, area);
        return;
    }

    let header_len: u16 = if app.scanning { 3 } else { 2 };
    let footer_len: u16 = 2 + u16::from(app.message.is_some());
    let chunks = Layout::vertical([
        Constraint::Length(header_len),
        Constraint::Min(3),
        Constraint::Length(footer_len),
    ])
    .split(area);

    draw_header(f, app, chunks[0]);
    if app.mode == Mode::Errors {
        draw_errors(f, app, chunks[1]);
    } else {
        draw_body(f, app, chunks[1]);
    }
    draw_footer(f, app, chunks[2]);

    if app.mode == Mode::ConfirmQuit {
        draw_confirm_quit(f, app, area);
    } else if app.mode == Mode::ExportForm {
        draw_export_form(f, app, area);
    } else if app.mode == Mode::ConfirmDelete {
        draw_confirm_delete(f, app, area);
    }
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let labels = crate::l10n::tui::labels(app.locale);
    let mut lines = Vec::new();
    let title = format!(
        "dskr v{}  {}  [{}]  {} {}{}",
        env!("CARGO_PKG_VERSION"),
        sanitize_display(&app.root_display),
        crate::l10n::tui::root_kind_label(app.locale, app.root_kind),
        labels.threads,
        app.threads,
        if app.allow_delete {
            labels.delete_on
        } else {
            ""
        },
    );
    lines.push(Line::from(Span::styled(
        fit_width(&title, area.width as usize),
        Style::new().bold(),
    )));

    if app.scanning {
        let p = &app.progress;
        let secs = p.elapsed().as_secs_f64().max(0.001);
        let entries = p.entries.load(std::sync::atomic::Ordering::Relaxed);
        let rate = entries as f64 / secs;
        let status = crate::l10n::tui::scan_status(app.locale, app.paused, app.cancel_requested);
        let line = format!(
            "{}  {} {}  {} / {}  {} {}  {}  ({}{})",
            status,
            human_count(entries),
            labels.entries_unit,
            app.size_format
                .format(p.bytes_alloc.load(std::sync::atomic::Ordering::Relaxed)),
            app.size_format
                .format(p.bytes_logical.load(std::sync::atomic::Ordering::Relaxed)),
            human_count(rate as u64),
            labels.entries_per_sec,
            short_path_display(
                &sanitize_display(&p.current_dir()),
                area.width.saturating_sub(30) as usize
            ),
            p.elapsed().as_secs(),
            labels.seconds_short,
        );
        lines.push(Line::from(fit_width(&line, area.width as usize)));
        lines.push(Line::from(Span::styled(
            fit_width(labels.scan_hint, area.width as usize),
            Style::new().fg(Color::DarkGray),
        )));
    } else if let Some(out) = app.outcome.as_ref() {
        let n = out.tree.node(app.cur());
        let metric = if app.show_allocated {
            n.total_alloc
        } else {
            n.total_logical
        };
        let errs = if out.error_count > 0 {
            format!(
                "  {} {} {}",
                labels.errors_brief,
                human_count(out.error_count),
                labels.errors_list_hint
            )
        } else {
            String::new()
        };
        let line = format!(
            "{} {} ({})  {} {}  {} {}  {} {} / {}{}  {:.1}{}  {} {}",
            labels.total,
            app.size_format.format(metric),
            app.metric_display_label(),
            labels.files,
            human_count(n.file_count),
            labels.folders,
            human_count(n.dir_count),
            labels.unit,
            crate::l10n::tui::size_display_label(
                app.locale,
                app.size_format.is_auto(),
                &app.size_format.display_label(),
            ),
            app.size_format.system_label(),
            errs,
            out.elapsed.as_secs_f64(),
            labels.seconds,
            labels.sort_order,
            app.sort_label(),
        );
        lines.push(Line::from(fit_width(&line, area.width as usize)));
    } else {
        lines.push(Line::from(labels.no_scan_results));
    }

    f.render_widget(Paragraph::new(lines), area);
}

/// 表示列の幅。端末幅に応じてバーや割合・更新日時を省略する。
#[derive(Clone, Copy, Debug)]
struct Columns {
    size: usize,
    pct: usize,
    bar: usize,
    name: usize,
    count: usize,
    mtime: usize,
}

/// 更新日時 `YYYY-MM-DD HH:MM` の表示幅。
const MTIME_W: usize = 16;
/// 更新日時列を出す最小の内部幅。
const MTIME_MIN_INNER: usize = 100;

impl Columns {
    fn new(inner_w: usize) -> Self {
        let size = if inner_w >= 40 { 12 } else { 10 };
        let count = if inner_w >= 40 { 12 } else { 7 };
        let pct = if inner_w >= 34 { 6 } else { 0 };
        let mtime = if inner_w >= MTIME_MIN_INNER {
            MTIME_W
        } else {
            0
        };

        let base = size
            + 2
            + pct
            + usize::from(pct > 0)
            + count
            + 1
            + if mtime > 0 { mtime + 1 } else { 0 };

        let mut bar = 0usize;
        if inner_w >= 72 {
            let available = inner_w.saturating_sub(base + 8);
            let candidate = (inner_w / 6).clamp(8, 20).min(available);
            if candidate >= 8 {
                bar = candidate;
            }
        }
        let bar_gap = if bar > 0 { 2 } else { 0 };
        let fixed = base + bar + bar_gap;
        let name = inner_w.saturating_sub(fixed).max(4);
        Columns {
            size,
            pct,
            bar,
            name,
            count,
            mtime,
        }
    }
}

fn draw_body(f: &mut Frame, app: &mut App, area: Rect) {
    let inner_w = area.width.saturating_sub(2) as usize;
    let inner_h = area.height.saturating_sub(2) as usize;

    let Some(tree) = app.tree() else {
        let labels = crate::l10n::tui::labels(app.locale);
        let msg = if app.scanning {
            labels.body_scanning
        } else {
            labels.body_no_results
        };
        f.render_widget(
            Paragraph::new(msg).block(Block::new().borders(Borders::ALL).title(" dskr ")),
            area,
        );
        return;
    };

    let cur = app.cur();
    let total = if app.show_allocated {
        tree.node(cur).total_alloc
    } else {
        tree.node(cur).total_logical
    };
    let cols = Columns::new(inner_w);

    let title = {
        let labels = crate::l10n::tui::labels(app.locale);
        let mut t = format!(" {}", sanitize_display(&app.current_path()));
        if !app.filter.is_empty() {
            t.push_str(&format!(
                "  [{}: {} ({}/{})]",
                labels.filter_hint,
                sanitize_display(&app.filter),
                app.listing.len(),
                tree.node(cur).children.len()
            ));
        }
        t.push(' ');
        fit_width(&t, area.width.saturating_sub(2) as usize)
    };
    let block = Block::new().borders(Borders::ALL).title(title);
    let inner = Rect {
        x: area.x + 1,
        y: area.y + 1,
        width: area.width.saturating_sub(2),
        height: area.height.saturating_sub(2),
    };
    f.render_widget(block, area);

    let header_rows = if inner_h >= 3 {
        2
    } else if inner_h >= 1 {
        1
    } else {
        0
    };
    let rows_h = inner_h.saturating_sub(header_rows);

    let mut lines: Vec<Line<'static>> = Vec::with_capacity(inner_h);
    if header_rows >= 1 {
        lines.push(header_line(app, &cols));
    }
    if header_rows >= 2 {
        lines.push(Line::from(Span::styled(
            "─".repeat(inner_w),
            Style::new().fg(Color::DarkGray),
        )));
    }

    if app.listing.is_empty() {
        let labels = crate::l10n::tui::labels(app.locale);
        let msg = if tree.node(cur).truncated {
            format!(" {}", labels.truncated_children)
        } else {
            format!(" {}", labels.no_children)
        };
        lines.push(Line::from(Span::styled(
            msg.to_string(),
            Style::new().fg(Color::DarkGray),
        )));
    } else {
        let len = app.listing.len();
        let start = if rows_h == 0 {
            0
        } else {
            app.sel
                .saturating_sub(rows_h / 2)
                .min(len.saturating_sub(rows_h.min(len)))
        };
        let end = (start + rows_h).min(len);
        for (vis, &idx) in app.listing[start..end].iter().enumerate() {
            let selected = start + vis == app.sel;
            lines.push(row(app, tree, idx, selected, total, &cols));
        }
    }

    f.render_widget(Paragraph::new(lines), inner);
}

fn header_line(app: &App, cols: &Columns) -> Line<'static> {
    let labels = crate::l10n::tui::labels(app.locale);
    let style = Style::new()
        .fg(Color::DarkGray)
        .add_modifier(Modifier::BOLD);
    let mut spans: Vec<Span<'static>> = Vec::new();
    let sort_field = app.sort_field;
    let arrow = app.sort_dir.arrow();

    let size_label = if sort_field == SortField::Size {
        format!("{}{arrow}", labels.size)
    } else {
        labels.size.to_string()
    };
    spans.push(Span::styled(pad_left(&size_label, cols.size), style));
    spans.push(Span::styled("  ", style));

    let ratio_w =
        cols.pct + usize::from(cols.pct > 0) + cols.bar + if cols.bar > 0 { 2 } else { 0 };
    if ratio_w > 0 {
        spans.push(Span::styled(pad_right(labels.share, ratio_w), style));
    }

    let name_label = if sort_field == SortField::Name {
        format!("{}{arrow}", labels.name)
    } else {
        labels.name.to_string()
    };
    spans.push(Span::styled(pad_right(&name_label, cols.name), style));

    let count_label = if sort_field == SortField::Count {
        format!("{}{arrow}", labels.file_count)
    } else {
        labels.file_count.to_string()
    };
    spans.push(Span::styled(" ", style));
    spans.push(Span::styled(pad_left(&count_label, cols.count), style));

    if cols.mtime > 0 {
        let mtime_label = if sort_field == SortField::Mtime {
            format!("{}{arrow}", labels.modified)
        } else {
            labels.modified.to_string()
        };
        spans.push(Span::styled(" ", style));
        spans.push(Span::styled(pad_right(&mtime_label, cols.mtime), style));
    }

    Line::from(spans)
}

#[allow(clippy::too_many_arguments)]
fn row(
    app: &App,
    tree: &Tree,
    idx: u32,
    selected: bool,
    total: u64,
    cols: &Columns,
) -> Line<'static> {
    let n = tree.node(idx);
    let metric = if app.show_allocated {
        n.total_alloc
    } else {
        n.total_logical
    };
    let p = pct(metric, total);

    let base = if selected {
        Style::new().bg(SELECTED_BG)
    } else {
        Style::new()
    };
    let dim = base.fg(Color::DarkGray);

    let size_text = pad_left(&app.size_format.format(metric), cols.size);

    let mut spans: Vec<Span<'static>> = Vec::with_capacity(10);
    spans.push(Span::styled(size_text, base));
    spans.push(Span::styled("  ", base));

    if cols.pct > 0 {
        let pct_text = format!("{p:>width$.1}%", width = cols.pct.saturating_sub(1));
        spans.push(Span::styled(pad_left(&pct_text, cols.pct), dim));
        spans.push(Span::styled(" ", base));
    }

    if cols.bar > 0 {
        let filled = ((p / 100.0) * cols.bar as f64).round() as usize;
        let filled = filled.min(cols.bar);
        let bar = format!("{}{}", "█".repeat(filled), "░".repeat(cols.bar - filled));
        spans.push(Span::styled(
            bar,
            if filled > 0 {
                base.fg(Color::Cyan)
            } else {
                dim
            },
        ));
        spans.push(Span::styled("  ", base));
    }

    let mut name = sanitize_display(&n.name.to_string_lossy());
    match n.kind {
        NodeKind::Dir => name.push('/'),
        NodeKind::Other => name.push_str(" (link)"),
        NodeKind::Blocked => {
            name.push(' ');
            name.push_str(crate::l10n::tui::labels(app.locale).skipped_mark);
        }
        NodeKind::File => {}
    }

    let marker_raw = if n.err_count > 0 {
        format!(" !{}", n.err_count)
    } else {
        String::new()
    };
    let marker = fit_width(&marker_raw, cols.name);
    let marker_w = marker.width();
    let name_avail = cols.name.saturating_sub(marker_w);
    let name = fit_width(&name, name_avail);
    let name_pad = cols.name.saturating_sub(name.width() + marker_w);

    let name_style = match n.kind {
        NodeKind::Dir => base.fg(Color::Cyan).add_modifier(Modifier::BOLD),
        NodeKind::Other | NodeKind::Blocked => dim,
        NodeKind::File => base,
    };
    spans.push(Span::styled(name, name_style));
    if !marker.is_empty() {
        spans.push(Span::styled(marker, base.fg(Color::Red)));
    }
    if name_pad > 0 {
        spans.push(Span::styled(" ".repeat(name_pad), base));
    }

    let count_text = match n.kind {
        NodeKind::Dir => human_count(n.file_count),
        _ => "-".to_string(),
    };
    spans.push(Span::styled(" ", base));
    spans.push(Span::styled(pad_left(&count_text, cols.count), dim));

    if cols.mtime > 0 {
        let mtime_text = if n.mtime > 0 {
            timefmt::local_datetime(n.mtime)
        } else {
            "-".to_string()
        };
        spans.push(Span::styled(" ", base));
        spans.push(Span::styled(pad_right(&mtime_text, cols.mtime), dim));
    }

    Line::from(spans)
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let width = area.width as usize;
    let mut lines = Vec::with_capacity(3);

    lines.push(Line::from(Span::styled(
        short_path_display(&sanitize_display(&app.current_path()), width),
        Style::new().fg(Color::Cyan),
    )));

    lines.push(Line::from(Span::styled(
        fit_width(&footer_hints(app, width), width),
        Style::new().fg(Color::DarkGray),
    )));

    if let Some(msg) = &app.message {
        lines.push(Line::from(Span::styled(
            fit_width(&format!(" {}", sanitize_display(msg)), width),
            Style::new().fg(Color::Yellow),
        )));
    }

    f.render_widget(Paragraph::new(lines), area);
}

fn footer_hints(app: &App, width: usize) -> String {
    let labels = crate::l10n::tui::labels(app.locale);
    if app.scanning {
        return if app.paused {
            labels.footer_scanning_paused.to_string()
        } else {
            labels.footer_scanning.to_string()
        };
    }

    let sort = app.sort_label();
    let delete = if app.allow_delete {
        format!("[d]{} ", labels.delete_hint)
    } else {
        String::new()
    };
    if width >= 110 {
        format!(
            "[Enter]{} [h/BS]{} [j/k]{} [s]{}:{} [S]{} [u]{}:{} [U]IEC/SI [/]{} [E]{} [e]{} {delete}[?]{} [q]{}",
            labels.open,
            labels.up,
            labels.move_hint,
            labels.sort_hint,
            sort,
            labels.reverse,
            labels.unit_hint,
            crate::l10n::tui::size_display_label(
                app.locale,
                app.size_format.is_auto(),
                &app.size_format.display_label(),
            ),
            labels.filter_hint,
            labels.errors_hint,
            labels.save_hint,
            labels.help_hint,
            labels.quit_hint,
        )
    } else if width >= 80 {
        format!(
            "[Enter]{} [h/BS]{} [s]{} [S]{} [u]{} [U]IEC/SI [/]{} {delete}[?]{} [q]{}",
            labels.open,
            labels.up,
            sort,
            labels.reverse,
            labels.unit_hint,
            labels.filter_hint,
            labels.help_hint,
            labels.quit_hint,
        )
    } else {
        format!(
            "[Enter]{} [h/BS]{} [s]{} [S]{} [/]{} [?]{} [q]{}",
            labels.open,
            labels.up,
            labels.sort_hint,
            labels.reverse,
            labels.filter_hint,
            labels.help_hint,
            labels.quit_hint,
        )
    }
}

fn draw_errors(f: &mut Frame, app: &App, area: Rect) {
    let inner_w = area.width.saturating_sub(2) as usize;
    let inner_h = area.height.saturating_sub(2) as usize;
    let labels = crate::l10n::tui::labels(app.locale);
    let (total, recorded) = app
        .outcome
        .as_ref()
        .map(|o| (o.error_count, o.errors.len()))
        .unwrap_or((0, 0));
    let title = fit_width(
        &format!(
            " {}: {}{} ({}{})  [Esc] {} ",
            labels.errors_hint,
            total,
            labels.count_unit,
            recorded,
            labels.shown_brief,
            labels.close_hint_short,
        ),
        area.width.saturating_sub(2) as usize,
    );
    let block = Block::new().borders(Borders::ALL).title(title);

    let Some(out) = app.outcome.as_ref() else {
        f.render_widget(Paragraph::new(labels.no_errors).block(block), area);
        return;
    };
    if out.errors.is_empty() {
        f.render_widget(Paragraph::new(labels.no_errors).block(block), area);
        return;
    }
    let start = app.err_sel.saturating_sub(inner_h / 2).min(
        out.errors
            .len()
            .saturating_sub(inner_h.min(out.errors.len())),
    );
    let end = (start + inner_h).min(out.errors.len());
    let mut lines = Vec::new();
    for (i, e) in out.errors[start..end].iter().enumerate() {
        let sel = start + i == app.err_sel;
        let style = if sel {
            Style::new().bg(SELECTED_BG)
        } else {
            Style::new()
        };
        let text = format!(
            "{}: {}",
            short_path_display(&sanitize_display(&e.path), inner_w / 2),
            sanitize_display(&crate::l10n::scan_error_message(app.locale, &e.kind))
        );
        lines.push(Line::from(vec![
            Span::styled(format!("{:>5} ", start + i + 1), style.fg(Color::DarkGray)),
            Span::styled(fit_width(&text, inner_w.saturating_sub(6)), style),
        ]));
    }
    f.render_widget(Paragraph::new(lines).block(block), area);
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}

fn draw_help(f: &mut Frame, app: &mut App, area: Rect) {
    f.render_widget(Clear, area);
    let lines: Vec<Line<'static>> = crate::l10n::tui::help_lines(app.locale)
        .into_iter()
        .map(|text| Line::from(fit_width(text, area.width.saturating_sub(4) as usize)))
        .collect();

    let inner_h = area.height.saturating_sub(2) as usize;
    let max_scroll = lines.len().saturating_sub(inner_h);
    app.help_max_scroll = max_scroll.min(u16::MAX as usize) as u16;
    let scroll = (app.help_scroll as usize).min(max_scroll);
    app.help_scroll = scroll as u16;

    let title = match app.locale {
        crate::locale::Locale::Ja => " ヘルプ (?/Esc/q で閉じる) ",
        crate::locale::Locale::En => " Help (close with ?/Esc/q) ",
    };
    f.render_widget(
        Paragraph::new(lines)
            .block(Block::new().borders(Borders::ALL).title(title))
            .scroll((scroll as u16, 0)),
        area,
    );
}

fn draw_confirm_quit(f: &mut Frame, app: &App, area: Rect) {
    let labels = crate::l10n::tui::labels(app.locale);
    let rect = centered(area, 62, 5);
    f.render_widget(Clear, rect);
    f.render_widget(
        Paragraph::new(vec![
            Line::from(labels.confirm_quit_body),
            Line::from(""),
            Line::from(labels.confirm_quit_keys),
        ])
        .block(
            Block::new()
                .borders(Borders::ALL)
                .title(labels.confirm_title),
        ),
        rect,
    );
}

fn draw_confirm_delete(f: &mut Frame, app: &App, area: Rect) {
    let rect = centered(area, 76, 18);
    f.render_widget(Clear, rect);
    let inner_w = rect.width.saturating_sub(2) as usize;
    let Some(target) = app.delete_target.as_ref() else {
        let labels = crate::l10n::tui::labels(app.locale);
        f.render_widget(
            Paragraph::new(labels.delete_no_target).block(
                Block::new()
                    .borders(Borders::ALL)
                    .title(labels.delete_title),
            ),
            rect,
        );
        return;
    };

    let dim = Style::new().fg(Color::DarkGray);
    let value = Style::new().fg(Color::Cyan);
    let labels = crate::l10n::tui::labels(app.locale);
    let kind = match target.kind {
        NodeKind::Dir => labels.dir_kind,
        NodeKind::File => labels.file_kind,
        NodeKind::Other => labels.link_kind,
        NodeKind::Blocked => labels.blocked_kind,
    };
    let path = target.path.display().to_string();
    let path = short_path_display(
        &sanitize_display(&path),
        inner_w.saturating_sub(labels.target_label.len()),
    );

    let mut lines: Vec<Line<'static>> = Vec::new();
    lines.push(Line::from(vec![
        Span::styled(labels.target_label, dim),
        Span::styled(fit_width(&path, inner_w.saturating_sub(9)), value),
    ]));
    lines.push(Line::from(vec![
        Span::styled(labels.kind_label, dim),
        Span::styled(kind, Style::new()),
    ]));
    lines.push(Line::from(vec![
        Span::styled(labels.size_label, dim),
        Span::styled(
            format!(
                "{} ({})",
                app.size_format.format(target.bytes),
                app.metric_display_label()
            ),
            Style::new(),
        ),
    ]));
    if target.kind == NodeKind::Dir {
        lines.push(Line::from(vec![
            Span::styled(labels.contents_label, dim),
            Span::styled(
                crate::l10n::tui::delete_contents_value(
                    app.locale,
                    human_count(target.files),
                    human_count(target.dirs),
                ),
                Style::new(),
            ),
        ]));
    }
    lines.push(Line::from(""));
    if let Some(reason) = &target.blocked_reason {
        lines.push(Line::from(Span::styled(
            fit_width(
                &format!(
                    " {}",
                    crate::l10n::delete_block_reason_message(app.locale, reason)
                ),
                inner_w,
            ),
            Style::new().fg(Color::Red).add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            fit_width(labels.close_hint, inner_w),
            dim,
        )));
    } else {
        lines.push(Line::from(Span::styled(
            fit_width(labels.irreversible, inner_w),
            Style::new().fg(Color::Red).add_modifier(Modifier::BOLD),
        )));
        if target.kind == NodeKind::Dir {
            lines.push(Line::from(Span::styled(
                fit_width(labels.dir_empty_only, inner_w),
                Style::new().fg(Color::Red),
            )));
            if target.truncated {
                lines.push(Line::from(Span::styled(
                    fit_width(labels.truncated_delete_warn, inner_w),
                    Style::new().fg(Color::Red),
                )));
            }
        } else if target.kind == NodeKind::Other {
            lines.push(Line::from(Span::styled(
                fit_width(labels.link_target_kept, inner_w),
                Style::new(),
            )));
        } else if target.kind == NodeKind::Blocked {
            lines.push(Line::from(Span::styled(
                fit_width(labels.blocked_delete_note, inner_w),
                Style::new().fg(Color::Yellow),
            )));
        }
        if app.profile_label == "network" {
            lines.push(Line::from(Span::styled(
                fit_width(labels.network_item, inner_w),
                Style::new().fg(Color::Yellow),
            )));
        }
        lines.push(Line::from(""));

        if target.kind == NodeKind::Dir {
            lines.push(Line::from(vec![
                Span::styled(labels.confirm_yes, Style::new()),
                Span::styled(
                    format!("[ {} ]", target.input),
                    Style::new().bg(SELECTED_BG).add_modifier(Modifier::BOLD),
                ),
            ]));
            lines.push(Line::from(Span::styled(
                fit_width(labels.enter_delete_esc_cancel, inner_w),
                dim,
            )));
        } else {
            lines.push(Line::from(Span::styled(
                fit_width(labels.y_delete_esc_cancel, inner_w),
                Style::new().fg(Color::Yellow),
            )));
        }
    }
    lines.push(match &target.error {
        Some(err) => Line::from(Span::styled(
            fit_width(&format!(" ! {err}"), inner_w),
            Style::new().fg(Color::Red),
        )),
        None => Line::from(""),
    });

    f.render_widget(
        Paragraph::new(lines).block(
            Block::new()
                .borders(Borders::ALL)
                .title(labels.delete_title),
        ),
        rect,
    );
}

fn draw_export_form(f: &mut Frame, app: &App, area: Rect) {
    let rect = centered(area, 72, 13);
    f.render_widget(Clear, rect);
    let inner_w = rect.width.saturating_sub(2) as usize;
    let format = EXPORT_FORMATS[app.export_sel.min(EXPORT_FORMATS.len() - 1)];
    let focus = app.export_focus;
    let marker = |f: ExportFocus| if focus == f { ">" } else { " " };
    let field_style = |f: ExportFocus| {
        if focus == f {
            Style::new().bg(SELECTED_BG).add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        }
    };
    let dim = Style::new().fg(Color::DarkGray);
    let labels = crate::l10n::tui::labels(app.locale);

    let mut lines: Vec<Line<'static>> = Vec::new();
    lines.push(Line::from(vec![
        Span::styled(
            format!(" {} {}", marker(ExportFocus::Format), labels.format_label),
            Style::new(),
        ),
        Span::styled(
            pad_right(
                &format!(
                    "{}  .{}",
                    crate::l10n::tui::export_format_label(
                        app.locale,
                        format.label(),
                        export_machine_name(format),
                    ),
                    format.extension()
                ),
                28,
            ),
            field_style(ExportFocus::Format),
        ),
    ]));

    let top_enabled = format.uses_top();
    let top_text = if top_enabled {
        format!("[ {} ]", app.export_top)
    } else {
        "—".to_string()
    };
    lines.push(Line::from(vec![
        Span::styled(
            format!(" {} {}", marker(ExportFocus::Top), labels.count_label),
            Style::new(),
        ),
        Span::styled(
            pad_right(&top_text, 28),
            if top_enabled {
                field_style(ExportFocus::Top)
            } else {
                dim
            },
        ),
        Span::styled(labels.unlimited, dim),
    ]));

    let depth_enabled = format.uses_depth();
    let depth_text = if depth_enabled {
        format!("[ {} ]", app.export_depth)
    } else {
        "—".to_string()
    };
    lines.push(Line::from(vec![
        Span::styled(
            format!(" {} {}", marker(ExportFocus::Depth), labels.depth_label),
            Style::new(),
        ),
        Span::styled(
            pad_right(&depth_text, 28),
            if depth_enabled {
                field_style(ExportFocus::Depth)
            } else {
                dim
            },
        ),
        Span::styled(labels.no_tree, dim),
    ]));

    lines.push(Line::from(vec![
        Span::styled(format!(" {} ", marker(ExportFocus::Save)), Style::new()),
        Span::styled(
            if focus == ExportFocus::Save {
                labels.export_save_active
            } else {
                labels.export_save_idle
            },
            field_style(ExportFocus::Save),
        ),
    ]));

    lines.push(Line::from(""));
    let preview = app.export_preview_path().display().to_string();
    let path = short_path_display(&sanitize_display(&preview), inner_w.saturating_sub(9));
    lines.push(Line::from(Span::styled(
        fit_width(&format!("{}{path}", labels.save_dest), inner_w),
        Style::new().fg(Color::Cyan),
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        fit_width(labels.export_keys_1, inner_w),
        dim,
    )));
    lines.push(Line::from(Span::styled(
        fit_width(labels.export_keys_2, inner_w),
        dim,
    )));
    lines.push(match &app.export_error {
        Some(err) => Line::from(Span::styled(
            fit_width(&format!(" ! {err}"), inner_w),
            Style::new().fg(Color::Red),
        )),
        None => Line::from(""),
    });

    f.render_widget(
        Paragraph::new(lines).block(
            Block::new()
                .borders(Borders::ALL)
                .title(labels.export_title),
        ),
        rect,
    );
}

/// `OutputFormat` の機械処理用の値。CLI の `--format` 引数と同じ表現。
pub(crate) fn export_machine_name(format: crate::output::OutputFormat) -> &'static str {
    use crate::output::OutputFormat;
    match format {
        OutputFormat::Report => "report",
        OutputFormat::Tree => "tree",
        OutputFormat::Flat => "flat",
        OutputFormat::Markdown => "markdown",
        OutputFormat::Html => "html",
        OutputFormat::Json => "json",
        OutputFormat::Csv => "csv",
    }
}

/// 表示幅 (日本語は2桁) で末尾を省略する (先頭を残す)。
fn fit_width(s: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    if s.width() <= max {
        return s.to_string();
    }
    let mut out = String::new();
    let mut w = 0usize;
    for c in s.chars() {
        let cw = c.width().unwrap_or(0);
        if w + cw > max.saturating_sub(1) {
            break;
        }
        out.push(c);
        w += cw;
    }
    out.push('…');
    out
}

fn pad_left(s: &str, width: usize) -> String {
    let t = fit_width(s, width);
    let pad = width.saturating_sub(t.width());
    format!("{}{}", " ".repeat(pad), t)
}

fn pad_right(s: &str, width: usize) -> String {
    let t = fit_width(s, width);
    let pad = width.saturating_sub(t.width());
    format!("{}{}", t, " ".repeat(pad))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::DeleteTarget;
    use crate::path::RootKind;
    use crate::scan::engine::{Control, Progress};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use std::sync::Arc;

    fn test_app() -> App {
        App::new(
            std::path::PathBuf::from("/tmp"),
            RootKind::Local,
            "local".to_string(),
            true,
            false,
            Arc::new(Progress::new()),
            Arc::new(Control::new()),
            2,
            "{}".to_string(),
            crate::locale::Locale::Ja,
        )
    }

    fn render(app: &mut App, w: u16, h: u16) -> String {
        let backend = TestBackend::new(w, h);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| draw(f, app)).unwrap();
        let buffer = terminal.backend().buffer();
        let mut text = String::new();
        for y in 0..h {
            for x in 0..w {
                text.push_str(buffer[(x, y)].symbol());
            }
            text.push('\n');
        }
        text
    }

    #[test]
    fn padding_handles_wide_chars() {
        assert_eq!(pad_left("あ", 4).width(), 4);
        assert_eq!(pad_right("あ", 4).width(), 4);
        assert_eq!(fit_width("abcdef", 4), "abc…");
        assert!(fit_width("あいうえお", 6).width() <= 6);
    }

    /// dskr が生成した TUI 文字列に CJK が混ざらないことを確認する
    /// (ユーザーのパスは対象外)。
    fn has_cjk(s: &str) -> bool {
        s.chars().any(|c| {
            matches!(
                c as u32,
                0x3040..=0x30FF | 0x31F0..=0x31FF | 0x4E00..=0x9FFF | 0xFF01..=0xFF60
            )
        })
    }

    fn en_app() -> App {
        App::new(
            std::path::PathBuf::from("/tmp"),
            RootKind::Local,
            "local".to_string(),
            true,
            true,
            Arc::new(Progress::new()),
            Arc::new(Control::new()),
            2,
            "{}".to_string(),
            crate::locale::Locale::En,
        )
    }

    fn sample_outcome() -> crate::scan::ScanOutcome {
        use crate::scan::node::{Node, Tree};
        let mut tree = Tree::with_root("/tmp".into(), 0);
        let dir = tree
            .push_child_capped(0, Node::dir("sub".into(), 0, 1, 0), 100)
            .unwrap();
        tree.push_child_capped(
            dir,
            Node::file("a.bin".into(), dir, 2, 100, 100, 1_704_067_200),
            100,
        )
        .unwrap();
        tree.aggregate();
        crate::scan::ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: 3,
            dirs: 2,
            error_count: 0,
            bytes_alloc: 100,
            bytes_logical: 100,
            elapsed: std::time::Duration::from_millis(5),
            root: std::path::PathBuf::from("/tmp"),
        }
    }

    /// 通常画面・ヘルプ・終了確認・削除確認・保存フォームを表示マトリクスで
    /// レンダリングし、en では CJK が出ないこと、ja は既定文言と一致することを
    /// 確認する。
    #[test]
    fn tui_en_renders_without_cjk_across_sizes() {
        let sizes = [(40u16, 10u16), (80, 24), (120, 40)];
        type Setup = (&'static str, fn(&mut App));
        let modes: &[Setup] = &[
            ("normal", |app| {
                app.finish(sample_outcome());
            }),
            ("scanning", |app| app.scanning = true),
            ("paused", |app| {
                app.scanning = true;
                app.paused = true;
            }),
            ("help", |app| {
                app.finish(sample_outcome());
                app.mode = Mode::Help;
            }),
            ("confirm_quit", |app| {
                app.scanning = true;
                app.mode = Mode::ConfirmQuit;
            }),
            ("confirm_delete", |app| {
                app.finish(sample_outcome());
                app.delete_target = Some(DeleteTarget {
                    node: 1,
                    path: std::path::PathBuf::from("/tmp/a.bin"),
                    kind: crate::scan::node::NodeKind::File,
                    expected: crate::scan::node::FileId::UNKNOWN,
                    expected_link_like: false,
                    bytes: 100,
                    files: 0,
                    dirs: 0,
                    truncated: false,
                    blocked_reason: None,
                    input: String::new(),
                    error: None,
                });
                app.mode = Mode::ConfirmDelete;
            }),
            ("confirm_delete_blocked", |app| {
                app.delete_target = Some(DeleteTarget {
                    node: 1,
                    path: std::path::PathBuf::from("/tmp/a.bin"),
                    kind: crate::scan::node::NodeKind::File,
                    expected: crate::scan::node::FileId::UNKNOWN,
                    expected_link_like: false,
                    bytes: 100,
                    files: 0,
                    dirs: 0,
                    truncated: false,
                    blocked_reason: Some(crate::delete::DeleteBlockReason::NetworkProfile),
                    input: String::new(),
                    error: None,
                });
                app.mode = Mode::ConfirmDelete;
            }),
            ("export_form", |app| {
                app.finish(sample_outcome());
                app.mode = Mode::ExportForm;
            }),
            ("errors", |app| {
                app.finish(sample_outcome());
                app.mode = Mode::Errors;
            }),
        ];

        for (name, setup) in modes {
            for (w, h) in sizes {
                let mut app = en_app();
                setup(&mut app);
                let text = render(&mut app, w, h);
                assert!(
                    !has_cjk(&text),
                    "en の {name} に CJK が混ざりました ({w}x{h}): {text}"
                );
            }
        }
    }

    /// ja は既定文言と一致する (ヘッダ・フッタ・削除確認の代表例)。
    #[test]
    fn tui_ja_keeps_canonical_texts() {
        let mut app = test_app();
        app.finish(sample_outcome());
        let text = render(&mut app, 100, 30);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("合計"), "{text}");
        assert!(compact.contains("フォルダ"), "{text}");
        assert!(compact.contains("並び順"), "{text}");
        assert!(compact.contains("ディスク使用量"), "{text}");

        app.delete_target = Some(DeleteTarget {
            node: 1,
            path: std::path::PathBuf::from("/tmp/a.bin"),
            kind: crate::scan::node::NodeKind::File,
            expected: crate::scan::node::FileId::UNKNOWN,
            expected_link_like: false,
            bytes: 100,
            files: 0,
            dirs: 0,
            truncated: false,
            blocked_reason: None,
            input: String::new(),
            error: None,
        });
        app.mode = Mode::ConfirmDelete;
        let text = render(&mut app, 80, 24);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("取り消せません"), "{text}");
        assert!(compact.contains("ファイル"), "{text}");
    }

    #[test]
    fn columns_adapt_to_width() {
        let wide = Columns::new(120);
        assert!(wide.bar >= 8);
        assert!(wide.name > 20);
        assert_eq!(wide.mtime, MTIME_W);
        let medium = Columns::new(80);
        assert_eq!(medium.mtime, 0);
        assert!(medium.name > 0);
        let narrow = Columns::new(60);
        assert_eq!(narrow.bar, 0);
        assert_eq!(narrow.mtime, 0);
        assert!(narrow.name > 0);
    }

    #[test]
    fn help_renders_full_screen_without_panic() {
        let mut app = test_app();
        app.scanning = false;
        app.mode = Mode::Help;
        for (w, h) in [(80, 24), (40, 12), (20, 8)] {
            let text = render(&mut app, w, h);
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            assert!(compact.contains("キー操作"));
        }
        assert!(crate::l10n::tui::help_lines(crate::locale::Locale::Ja)
            .iter()
            .any(|l| l.contains("削除")));
    }

    #[test]
    fn delete_dialog_renders_warning_and_input() {
        let mut app = test_app();
        app.allow_delete = true;
        app.scanning = false;
        app.mode = Mode::ConfirmDelete;
        app.delete_target = Some(DeleteTarget {
            node: 1,
            path: std::path::PathBuf::from("/tmp/victim"),
            kind: NodeKind::Dir,
            expected: crate::scan::node::FileId::UNKNOWN,
            expected_link_like: false,
            bytes: 1024,
            files: 3,
            dirs: 1,
            truncated: true,
            blocked_reason: None,
            input: "ye".to_string(),
            error: Some("確認のため yes と入力してください".to_string()),
        });

        let text = render(&mut app, 100, 30);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("削除の確認"), "{text}");
        assert!(compact.contains("victim"), "{text}");
        assert!(compact.contains("取り消せません"), "{text}");
        assert!(compact.contains("空のフォルダのみ削除"), "{text}");
        assert!(compact.contains("中身は削除しません"), "{text}");
        assert!(compact.contains("表示されていない項目"), "{text}");
        assert!(compact.contains("yes"), "{text}");
    }

    #[test]
    fn delete_dialog_explains_network_block_without_confirm() {
        let mut app = test_app();
        app.allow_delete = true;
        app.scanning = false;
        app.mode = Mode::ConfirmDelete;
        app.delete_target = Some(DeleteTarget {
            node: 1,
            path: std::path::PathBuf::from("/tmp/victim"),
            kind: NodeKind::File,
            expected: crate::scan::node::FileId::UNKNOWN,
            expected_link_like: false,
            bytes: 1024,
            files: 0,
            dirs: 0,
            truncated: false,
            blocked_reason: Some(crate::delete::DeleteBlockReason::NetworkProfile),
            input: String::new(),
            error: None,
        });

        let text = render(&mut app, 100, 30);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("ネットワークプロファイル"), "{text}");
        assert!(compact.contains("削除できません"), "{text}");
        assert!(compact.contains("[Esc]閉じる"), "{text}");
        assert!(!compact.contains("[y]削除"), "{text}");
        assert!(!compact.contains("取り消せません"), "{text}");
    }

    #[test]
    fn delete_hint_and_enabled_marker_follow_option() {
        let mut app = test_app();
        app.scanning = false;

        let disabled = render(&mut app, 120, 20);
        let disabled: String = disabled.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(!disabled.contains("[d]削除"), "{disabled}");
        assert!(!disabled.contains("削除:有効"), "{disabled}");

        app.allow_delete = true;
        let enabled = render(&mut app, 120, 20);
        let enabled: String = enabled.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(enabled.contains("[d]削除"), "{enabled}");
        assert!(enabled.contains("削除:有効"), "{enabled}");
    }

    #[test]
    fn footer_uses_bs_label_and_fits_width() {
        let mut app = test_app();
        app.scanning = false;
        app.message = Some("x".repeat(300));
        let text = render(&mut app, 60, 20);
        assert!(text.contains("BS"));
        assert!(!text.contains("⌫"));
    }

    #[test]
    fn count_column_is_aligned_regardless_of_name_width() {
        use crate::scan::node::{Node, Tree};
        let mut tree = Tree::with_root("root".into(), 0);
        let short = tree
            .push_child_capped(0, Node::dir("a".into(), 0, 1, 0), 100)
            .unwrap();
        tree.push_child_capped(short, Node::file("x".into(), short, 2, 10, 10, 0), 100)
            .unwrap();
        let long = tree
            .push_child_capped(
                0,
                Node::dir("a-very-long-directory-name".into(), 0, 1, 0),
                100,
            )
            .unwrap();
        tree.push_child_capped(long, Node::file("y".into(), long, 2, 20, 20, 0), 100)
            .unwrap();
        tree.aggregate();

        let app = test_app();
        let total = tree.node(tree.root).total_alloc;
        let cols = Columns::new(80);
        let line_a = row(&app, &tree, short, false, total, &cols);
        let line_b = row(&app, &tree, long, false, total, &cols);
        let start = |line: &Line| -> usize {
            line.spans[..line.spans.len() - 1]
                .iter()
                .map(|s| s.content.width())
                .sum()
        };
        assert_eq!(start(&line_a), start(&line_b));

        let header: String = header_line(&app, &cols)
            .spans
            .iter()
            .map(|s| s.content.to_string())
            .collect();
        assert!(header.contains("サイズ"));
        assert!(header.contains("割合"));
        assert!(header.contains("名前"));
        assert!(header.contains("ファイル数"));
    }

    #[test]
    fn default_sort_is_size_desc() {
        let app = test_app();
        assert_eq!(app.sort_field, SortField::Size);
        assert_eq!(app.sort_dir, crate::sort::SortDir::Desc);
    }

    #[test]
    fn sort_and_unit_keys() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let mut app = test_app();
        app.scanning = false;

        app.on_key(KeyEvent::new(KeyCode::Char('S'), KeyModifiers::NONE));
        assert_eq!(app.sort_dir, crate::sort::SortDir::Asc);
        app.on_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE));
        assert_eq!(app.sort_field, SortField::Name);
        // 種類を変えても方向は維持
        assert_eq!(app.sort_dir, crate::sort::SortDir::Asc);

        app.on_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::NONE));
        assert_eq!(
            app.size_format.display,
            crate::format::UnitDisplay::Fixed(0)
        );
        assert_eq!(app.size_format.system, crate::format::UnitSystem::Iec);
        app.on_key(KeyEvent::new(KeyCode::Char('U'), KeyModifiers::NONE));
        assert_eq!(app.size_format.system, crate::format::UnitSystem::Si);
        // 単位系を変えても表示単位は維持
        assert_eq!(
            app.size_format.display,
            crate::format::UnitDisplay::Fixed(0)
        );

        app.on_key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE));
        assert!(matches!(app.mode, Mode::Help));
        app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(matches!(app.mode, Mode::Normal));
    }

    #[test]
    fn body_renders_column_headers_and_largest_first() {
        use crate::scan::engine::ScanOutcome;
        use crate::scan::node::{Node, Tree};
        use std::time::Duration;

        let mut tree = Tree::with_root("/tmp".into(), 0);
        let big = tree
            .push_child_capped(0, Node::dir("big".into(), 0, 1, 0), 100)
            .unwrap();
        tree.push_child_capped(big, Node::file("x".into(), big, 2, 300, 300, 0), 100)
            .unwrap();
        let small = tree
            .push_child_capped(0, Node::dir("small".into(), 0, 1, 0), 100)
            .unwrap();
        tree.push_child_capped(small, Node::file("y".into(), small, 2, 10, 10, 0), 100)
            .unwrap();
        tree.aggregate();
        let outcome = ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: 4,
            dirs: 3,
            error_count: 0,
            bytes_alloc: 310,
            bytes_logical: 310,
            elapsed: Duration::from_millis(10),
            root: std::path::PathBuf::from("/tmp"),
        };

        let mut app = test_app();
        app.finish(outcome);
        let text = render(&mut app, 100, 24);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("サイズ↓"));
        assert!(compact.contains("割合"));
        assert!(compact.contains("名前"));
        assert!(compact.contains("ファイル数"));
        // 既定はサイズ降順なので big が small より先
        let big_pos = text.find("big/").unwrap();
        let small_pos = text.find("small/").unwrap();
        assert!(big_pos < small_pos);
    }

    #[test]
    fn mtime_column_appears_only_on_wide_screens() {
        use crate::scan::engine::ScanOutcome;
        use crate::scan::node::{Node, Tree};
        use std::time::Duration;

        let mut tree = Tree::with_root("/tmp".into(), 1_704_067_200);
        tree.push_child_capped(
            0,
            Node::file("a.txt".into(), 0, 1, 10, 10, 1_704_067_200),
            100,
        )
        .unwrap();
        tree.aggregate();
        let outcome = ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: 2,
            dirs: 1,
            error_count: 0,
            bytes_alloc: 10,
            bytes_logical: 10,
            elapsed: Duration::from_millis(10),
            root: std::path::PathBuf::from("/tmp"),
        };

        let mut app = test_app();
        app.finish(outcome);

        let wide = render(&mut app, 130, 20);
        let wide_compact: String = wide.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(wide_compact.contains("更新日時"), "{wide}");

        let narrow = render(&mut app, 100, 20);
        let narrow_compact: String = narrow.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(!narrow_compact.contains("更新日時"), "{narrow}");
    }

    #[test]
    fn export_form_renders_and_switches_format() {
        use crate::scan::engine::ScanOutcome;
        use crate::scan::node::{Node, Tree};
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        use std::time::Duration;

        let mut tree = Tree::with_root("/tmp".into(), 0);
        tree.push_child_capped(0, Node::file("a".into(), 0, 1, 1, 1, 0), 100)
            .unwrap();
        tree.aggregate();
        let outcome = ScanOutcome {
            tree,
            errors: Vec::new(),
            hardlink_groups: Default::default(),
            truncated: false,
            cancelled: false,
            entries: 2,
            dirs: 1,
            error_count: 0,
            bytes_alloc: 1,
            bytes_logical: 1,
            elapsed: Duration::from_millis(1),
            root: std::path::PathBuf::from("/tmp"),
        };

        let mut app = test_app();
        app.finish(outcome);
        app.on_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
        assert!(matches!(app.mode, Mode::ExportForm));
        assert_eq!(app.export_focus, ExportFocus::Format);

        let text = render(&mut app, 80, 24);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("保存の設定"), "{text}");
        assert!(compact.contains("形式"), "{text}");
        assert!(compact.contains("件数"), "{text}");
        assert!(compact.contains("深さ"), "{text}");
        assert!(compact.contains("保存先"), "{text}");
        assert!(compact.contains("Tab"), "{text}");
        // JSON では top/depth が無効表示。
        assert!(compact.contains("—"), "{text}");

        app.on_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        assert_eq!(
            app.current_export_format(),
            crate::output::OutputFormat::Markdown
        );
        assert_eq!(app.export_top, "10");
        assert_eq!(app.export_depth, "2");

        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Top);
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Depth);
        app.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        assert_eq!(app.export_focus, ExportFocus::Save);

        app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(matches!(app.mode, Mode::Normal));
        assert!(app.message.as_deref().unwrap_or("").contains("キャンセル"));
    }

    #[test]
    fn export_selection_covers_all_formats() {
        let exts: Vec<&str> = EXPORT_FORMATS.iter().map(|f| f.extension()).collect();
        assert_eq!(exts, vec!["json", "md", "html", "csv", "txt", "txt", "txt"]);
    }
}
