use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::app::{App, ExportFocus, Mode, EXPORT_FORMATS};
use crate::format::{ellipsis, human_count, pct, sanitize_display};
use crate::metric::{node_size, Metric};
use crate::path::short_path_display;
use crate::recursive_delete::RecursiveDeleteRisk;
use crate::scan::node::{NodeKind, Tree};
use crate::sort::{SortDir, SortField};
use crate::timefmt;

const SELECTED_BG: Color = Color::Rgb(48, 78, 128);
const SELECTED_FG: Color = Color::Rgb(240, 245, 255);
const SELECTED_DIM: Color = Color::Rgb(185, 195, 215);
const SELECTED_DIR: Color = Color::Rgb(110, 230, 255);
const SELECTED_BAR_EMPTY_BG: Color = Color::Rgb(80, 105, 150);
/// 容量バーの塗り部分の背景色。
const BAR_FILLED_BG: Color = Color::Cyan;
/// 容量バーの未塗り部分の背景色。選択行の背景色とも区別できる暗色。
const BAR_EMPTY_BG: Color = Color::Rgb(60, 65, 80);

/// 選択行の基本スタイル。背景色だけでなく文字色も明るくする。
fn selected_base() -> Style {
    Style::new().bg(SELECTED_BG).fg(SELECTED_FG)
}

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();

    // ヘルプは全画面表示にして、下のフッターと重ならないようにする。
    if app.mode == Mode::Help {
        draw_help(f, app, area);
        return;
    }

    let has_volume_line = area.height >= 14
        && !app.scanning
        && !app.deleting
        && app.outcome.is_some()
        && !volume_summary_line(app).is_empty();
    let header_len: u16 = if app.scanning || app.deleting || has_volume_line {
        3
    } else {
        2
    };
    // フッタはパス + キー案内 + メッセージ。メッセージは折り返すが、
    // 本文を最低 3 行残し、最大 6 行までに抑える。
    let max_footer = area.height.saturating_sub(header_len + 3);
    let max_message_lines = max_footer
        .saturating_sub(2)
        .min(FOOTER_MESSAGE_MAX_LINES as u16) as usize;
    let message_lines = footer_message_lines(app, area.width as usize, max_message_lines);
    let footer_len: u16 = 2 + message_lines.len() as u16;
    let chunks = Layout::vertical([
        Constraint::Length(header_len),
        Constraint::Min(3),
        Constraint::Length(footer_len),
    ])
    .split(area);

    draw_header(f, app, chunks[0], has_volume_line);
    if app.mode == Mode::Errors {
        draw_errors(f, app, chunks[1]);
    } else {
        draw_body(f, app, chunks[1]);
    }
    draw_footer(f, app, chunks[2], &message_lines);

    if app.mode == Mode::ConfirmQuit {
        draw_confirm_quit(f, app, area);
    } else if app.mode == Mode::ExportForm {
        draw_export_form(f, app, area);
    } else if app.mode == Mode::ConfirmDelete {
        draw_confirm_delete(f, app, area);
    }
}

/// TUI ヘッダに表示するボリューム情報の 1 行。表示できる情報がなければ空文字列。
fn volume_summary_line(app: &App) -> String {
    let Some(volume) = app.volume.as_ref() else {
        return String::new();
    };
    let report = crate::l10n::report_labels(app.locale);
    let mut parts = Vec::new();
    if let Some(filesystem) = &volume.filesystem {
        parts.push(sanitize_display(filesystem));
    }
    match (volume.available_bytes, volume.total_bytes) {
        (Some(available), Some(total)) => parts.push(format!(
            "{}: {} / {}: {}",
            report.free_space,
            app.size_format.format(available),
            report.total_space,
            app.size_format.format(total)
        )),
        (Some(available), None) => parts.push(format!(
            "{}: {}",
            report.free_space,
            app.size_format.format(available)
        )),
        _ => {}
    }
    parts.join("  |  ")
}

fn draw_header(f: &mut Frame, app: &App, area: Rect, show_volume: bool) {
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

    if app.deleting {
        lines.push(Line::from(Span::styled(
            fit_width(labels.status_deleting, area.width as usize),
            Style::new().fg(Color::Yellow).bold(),
        )));
        lines.push(Line::from(Span::styled(
            fit_width(labels.deleting_hint, area.width as usize),
            Style::new().fg(Color::DarkGray),
        )));
    } else if app.scanning {
        let p = &app.progress;
        let now = std::time::Instant::now();
        let active = app.control.active_elapsed_at(p.elapsed_at(now), now);
        let secs = active.as_secs_f64().max(0.001);
        let entries = p.entries.load(std::sync::atomic::Ordering::Relaxed);
        let rate = entries as f64 / secs;
        let status = if app.post_delete_rescan {
            labels.status_rescanning
        } else {
            crate::l10n::tui::scan_status(app.locale, app.paused, app.cancel_requested)
        };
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
            active.as_secs(),
            labels.seconds_short,
        );
        lines.push(Line::from(fit_width(&line, area.width as usize)));
        let hint = if app.post_delete_rescan {
            labels.rescan_hint
        } else {
            labels.scan_hint
        };
        lines.push(Line::from(Span::styled(
            fit_width(hint, area.width as usize),
            Style::new().fg(Color::DarkGray),
        )));
    } else if let Some(out) = app.outcome.as_ref() {
        let n = out.tree.node(app.cur());
        let metric = node_size(&out.tree, app.cur(), app.metric);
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
        let shared_note = if app.metric == Metric::SharedOnce && out.tree.shared_blocks.exact {
            // 合計そのものが exact な shared-once なので、同じ値を二重に出さない。
            String::new()
        } else {
            out.tree
                .shared_once
                .as_ref()
                .and_then(|values| values.get(app.cur() as usize))
                .map(|value| {
                    let mark = if out.tree.shared_blocks.exact {
                        ""
                    } else {
                        "!"
                    };
                    format!(
                        "  {} {}{}",
                        crate::l10n::shared_blocks_label(app.locale),
                        app.size_format.format(*value),
                        mark
                    )
                })
                .unwrap_or_default()
        };
        let line = format!(
            "{} {} ({}){}  {} {}  {} {}  {} {} / {}{}  {:.1}{}  {} {}",
            labels.total,
            app.size_format.format(metric),
            app.metric_display_label(),
            shared_note,
            labels.files,
            human_count(u64::from(n.file_count)),
            labels.folders,
            human_count(u64::from(n.dir_count)),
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
        if show_volume {
            let volume_line = volume_summary_line(app);
            if !volume_line.is_empty() {
                lines.push(Line::from(Span::styled(
                    fit_width(&volume_line, area.width as usize),
                    Style::new().fg(Color::DarkGray),
                )));
            }
        }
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
        let msg = if app.deleting {
            labels.body_deleting
        } else if app.post_delete_rescan {
            labels.body_rescanning
        } else if app.scanning {
            labels.body_scanning
        } else {
            labels.body_no_results
        };
        // 長い日本語メッセージが切れないように折り返す。
        let text_w = area.width.saturating_sub(2) as usize;
        let lines: Vec<Line<'static>> = wrap_message(msg, text_w)
            .into_iter()
            .map(Line::from)
            .collect();
        f.render_widget(
            Paragraph::new(lines).block(Block::new().borders(Borders::ALL).title(" dskr ")),
            area,
        );
        return;
    };

    let cur = app.cur();
    let total = node_size(tree, cur, app.metric);
    let cols = Columns::new(inner_w);

    let title = {
        let labels = crate::l10n::tui::labels(app.locale);
        let title_w = area.width.saturating_sub(2) as usize;
        let path = sanitize_display(&app.current_path());
        if app.mode != Mode::Filter && !app.filter.is_empty() {
            let hint = labels.filter_clear_hint;
            let prefix = format!("[{}: ", labels.filter_hint);
            let counts = format!(" ({}/{})]: ", app.listing.len(), tree.children(cur).len());
            // 右側の [Esc] 案内を残すため、パスとフィルタ文字列を先に詰める。
            let min_path = 8.min(title_w);
            let fixed = prefix.width() + counts.width() + hint.width() + min_path + 4;
            let filter_max = title_w.saturating_sub(fixed);
            let filter = fit_width(&sanitize_display(&app.filter), filter_max);
            let status = format!("{prefix}{filter}{counts}{hint}");
            let path_w = title_w.saturating_sub(status.width() + 4);
            let mut t = format!(" {}", fit_width(&path, path_w));
            t.push_str("  ");
            t.push_str(&status);
            t.push(' ');
            fit_width(&t, title_w)
        } else {
            let t = format!(" {path} ");
            fit_width(&t, title_w)
        }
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
            "-".repeat(inner_w),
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
        format!("{} {arrow}", labels.size)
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
        format!("{} {arrow}", labels.name)
    } else {
        labels.name.to_string()
    };
    spans.push(Span::styled(pad_right(&name_label, cols.name), style));

    let count_label = if sort_field == SortField::Count {
        format!("{} {arrow}", labels.file_count)
    } else {
        labels.file_count.to_string()
    };
    spans.push(Span::styled(" ", style));
    spans.push(Span::styled(pad_left(&count_label, cols.count), style));

    if cols.mtime > 0 {
        let mtime_label = if sort_field == SortField::Mtime {
            format!("{} {arrow}", labels.modified)
        } else {
            labels.modified.to_string()
        };
        spans.push(Span::styled(" ", style));
        spans.push(Span::styled(pad_right(&mtime_label, cols.mtime), style));
    }

    Line::from(spans)
}

/// 容量バーを文字ではなく背景色付きの空白で描く。
///
/// `█` / `░` は日本語フォントで全角グリフになり、端末の文字幅計算 (1セル) と
/// 食い違って隣の名前カラムへはみ出すことがある。空白セルの背景色なら
/// フォントのグリフ幅に依存しない。
fn bar_spans(percent: f64, width: usize, selected: bool) -> [Span<'static>; 2] {
    let filled = (((percent / 100.0) * width as f64).round() as usize).min(width);
    let empty_bg = if selected {
        SELECTED_BAR_EMPTY_BG
    } else {
        BAR_EMPTY_BG
    };
    [
        Span::styled(" ".repeat(filled), Style::new().bg(BAR_FILLED_BG)),
        Span::styled(" ".repeat(width - filled), Style::new().bg(empty_bg)),
    ]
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
    let metric = node_size(tree, idx, app.metric);
    let p = pct(metric, total);

    let base = if selected {
        selected_base()
    } else {
        Style::new()
    };
    let dim = if selected {
        base.fg(SELECTED_DIM)
    } else {
        base.fg(Color::DarkGray)
    };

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
        spans.extend(bar_spans(p, cols.bar, selected));
        spans.push(Span::styled("  ", base));
    }

    let mut name = sanitize_display(&tree.name(idx).to_string_lossy());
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
        NodeKind::Dir => {
            if selected {
                base.fg(SELECTED_DIR).add_modifier(Modifier::BOLD)
            } else {
                base.fg(Color::Cyan).add_modifier(Modifier::BOLD)
            }
        }
        NodeKind::Other | NodeKind::Blocked => dim,
        NodeKind::File => base,
    };
    spans.push(Span::styled(name, name_style));
    if !marker.is_empty() {
        let marker_style = if selected {
            base.fg(Color::LightRed)
        } else {
            base.fg(Color::Red)
        };
        spans.push(Span::styled(marker, marker_style));
    }
    if name_pad > 0 {
        spans.push(Span::styled(" ".repeat(name_pad), base));
    }

    let count_text = match n.kind {
        NodeKind::Dir => human_count(u64::from(n.file_count)),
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

/// フッタに表示する操作メッセージの最大行数。
const FOOTER_MESSAGE_MAX_LINES: usize = 6;

/// TUI メッセージ用の無害化。l10n の文区切り (`\n`) は残し、
/// 各文の中の制御文字や行区切り文字は `sanitize_display` で無害化する。
fn sanitize_message_lines(text: &str) -> String {
    text.split('\n')
        .map(sanitize_display)
        .collect::<Vec<_>>()
        .join("\n")
}

/// フッタのメッセージを表示幅で折り返す。
///
/// `max_lines` を超える場合は末尾を `...` で省略し、本文の表示領域を
/// 圧迫しすぎないようにする。
fn footer_message_lines(app: &App, width: usize, max_lines: usize) -> Vec<String> {
    let Some(msg) = &app.message else {
        return Vec::new();
    };
    if width == 0 || max_lines == 0 {
        return Vec::new();
    }
    let mut lines = wrap_message(&format!(" {}", sanitize_message_lines(msg)), width);
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        if let Some(last) = lines.last_mut() {
            *last = fit_width(&format!("{last} ..."), width);
        }
    }
    lines
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect, message_lines: &[String]) {
    let width = area.width as usize;
    let mut lines = Vec::with_capacity(2 + message_lines.len());

    lines.push(Line::from(Span::styled(
        short_path_display(&sanitize_display(&app.current_path()), width),
        Style::new().fg(Color::Cyan),
    )));

    if app.mode == Mode::Filter {
        lines.push(filter_input_line(app, width));
    } else {
        lines.push(Line::from(Span::styled(
            fit_width(&footer_hints(app, width), width),
            Style::new().fg(Color::DarkGray),
        )));
    }

    for line in message_lines {
        lines.push(Line::from(Span::styled(
            line.clone(),
            Style::new().fg(Color::Yellow),
        )));
    }

    f.render_widget(Paragraph::new(lines), area);
}

/// 絞り込み入力の表示窓。
///
/// カーソルが常に見えるように、必要ならカーソル前後の文字を省略する。
/// 返り値は (カーソル前, カーソル, カーソル後)。
fn filter_window(text: &str, cursor: usize, max: usize) -> (String, String, String) {
    let mut cursor = cursor.min(text.len());
    while cursor > 0 && !text.is_char_boundary(cursor) {
        cursor -= 1;
    }
    if max == 0 {
        return (String::new(), String::new(), String::new());
    }
    if text.width() < max {
        return (
            text[..cursor].to_string(),
            "|".to_string(),
            text[cursor..].to_string(),
        );
    }
    let budget = max.saturating_sub(1);
    let mut start = cursor;
    let mut w = 0usize;
    for (i, ch) in text[..cursor].char_indices().rev() {
        let cw = ch.width().unwrap_or(0);
        if w + cw > budget {
            break;
        }
        w += cw;
        start = i;
    }
    let before = &text[start..cursor];
    let mut after = String::new();
    let mut used = before.width();
    for ch in text[cursor..].chars() {
        let cw = ch.width().unwrap_or(0);
        if used + cw > budget {
            break;
        }
        after.push(ch);
        used += cw;
    }
    (before.to_string(), "|".to_string(), after)
}

/// 絞り込み入力中のフッタ行。入力欄とカーソルを常に表示する。
fn filter_input_line(app: &App, width: usize) -> Line<'static> {
    let labels = crate::l10n::tui::labels(app.locale);
    let prefix = labels.filter_prompt;
    let keys = labels.filter_keys;
    let prefix_w = prefix.width();
    let count = app
        .filter_match_count
        .map(|n| format!(" ({n})"))
        .unwrap_or_default();
    let count = if !count.is_empty() && width >= prefix_w + 8 + count.width() {
        count
    } else {
        String::new()
    };
    // 狭い画面ではキー案内を省略して入力欄を優先する。
    let show_keys = width >= prefix_w + 12 + count.width() + keys.width();
    let keys = if show_keys { keys } else { "" };
    let text_w = width.saturating_sub(prefix_w + count.width() + keys.width());
    let (before, cursor, after) = filter_window(&app.filter, app.filter_cursor, text_w);
    Line::from(vec![
        Span::styled(
            prefix,
            Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        ),
        Span::styled(sanitize_display(&before), Style::new().fg(Color::Cyan)),
        Span::styled(
            cursor,
            Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        ),
        Span::styled(sanitize_display(&after), Style::new().fg(Color::Cyan)),
        Span::styled(count, Style::new().fg(Color::DarkGray)),
        Span::styled(keys, Style::new().fg(Color::DarkGray)),
    ])
}

fn footer_hints(app: &App, width: usize) -> String {
    let labels = crate::l10n::tui::labels(app.locale);
    // モーダル表示中は通常画面のキーが効かない。各ダイアログが自前の
    // キー案内を出すため、背後のフッタには何も出さない。
    if matches!(
        app.mode,
        Mode::ConfirmDelete | Mode::ExportForm | Mode::ConfirmQuit
    ) {
        return String::new();
    }
    if app.deleting {
        return labels.footer_deleting.to_string();
    }
    if app.post_delete_rescan {
        return labels.footer_rescanning.to_string();
    }
    if app.scanning {
        return if app.paused {
            labels.footer_scanning_paused.to_string()
        } else {
            labels.footer_scanning.to_string()
        };
    }

    // エラー一覧では通常画面のキー (並び順・絞り込みなど) は効かないため、
    // 一覧で実際に使えるキーだけを案内する。
    if app.mode == Mode::Errors {
        let candidates = [
            format!("{} [Esc/q]{}", labels.move_list, labels.close_hint_short),
            format!("[Esc/q]{}", labels.close_hint_short),
            format!("[q]{}", labels.close_hint_short),
            "[q]".to_string(),
        ];
        return fit_hint(&candidates, width);
    }

    let sort_field = crate::l10n::tui::sort_field_label(app.locale, app.sort_field);
    let sort_dir = match app.sort_dir {
        SortDir::Asc => labels.sort_asc,
        SortDir::Desc => labels.sort_desc,
    };
    let unit = crate::l10n::tui::size_display_label(
        app.locale,
        app.size_format.is_auto(),
        &app.size_format.display_label(),
    );
    let system = app.size_format.system_label();
    let delete = if app.allow_delete {
        format!("[d]{} ", labels.delete_hint)
    } else {
        String::new()
    };
    let delete_compact = if app.allow_delete {
        format!("[d]{} ", labels.delete_compact)
    } else {
        String::new()
    };
    let quit = if app.mode == Mode::Normal && !app.filter.is_empty() {
        labels.clear_hint
    } else {
        labels.quit_hint
    };
    // 幅に応じて情報量の多い順に候補を並べ、最初に収まったものを採用する。
    // 固定のしきい値だと削除キーの有無などで境界付近にはみ出すため。
    let candidates = [
        format!(
            "{} [s]{}:{} [S]{} [u]{}:{} [U]{} [/]{} [E]{} [e]{} {delete}[?]{} [q]{}",
            labels.move_wide,
            labels.sort_hint,
            sort_field,
            sort_dir,
            labels.unit_hint,
            unit,
            system,
            labels.filter_hint,
            labels.errors_hint,
            labels.save_hint,
            labels.help_hint,
            quit,
        ),
        format!(
            "{} [s]{} [S]{} [u]{} [U]{} [/]{} {delete}[?]{} [q]{}",
            labels.move_compact,
            sort_field,
            sort_dir,
            labels.unit_hint,
            system,
            labels.filter_hint,
            labels.help_hint,
            quit,
        ),
        format!(
            "{} [s]{} [S]{} [U]{} [/]{} {delete_compact}[?]{} [q]{}",
            labels.move_compact,
            labels.sort_hint,
            sort_dir,
            system,
            labels.filter_hint,
            labels.help_hint,
            quit,
        ),
        format!(
            "{} [s]{} [S]{} [/]{} {delete_compact}[?]{} [q]{}",
            labels.move_compact,
            labels.sort_hint,
            sort_dir,
            labels.filter_hint,
            labels.help_hint,
            quit,
        ),
        format!(
            "{} [/]{} {delete_compact}[?]{} [q]{}",
            labels.move_compact, labels.filter_hint, labels.help_hint, quit,
        ),
        format!("{} [q]{}", labels.move_compact, quit),
        format!("[/]{} [q]{}", labels.filter_hint, quit),
        format!("[q]{}", quit),
    ];
    fit_hint(&candidates, width)
}

/// 候補のうち、端末幅に収まる最も情報量の多いものを返す。
fn fit_hint(candidates: &[String], width: usize) -> String {
    let mut chosen = candidates.last().map(String::as_str).unwrap_or_default();
    for candidate in candidates {
        if candidate.width() <= width {
            chosen = candidate;
            break;
        }
    }
    chosen.to_string()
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
            " {}: {}{} ({}{})  [Esc/q] {} ",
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
    let sel_idx = app.err_sel.min(out.errors.len() - 1);
    let max_detail_h = if inner_h >= 8 {
        4
    } else if inner_h >= 6 {
        3
    } else if inner_h >= 4 {
        2
    } else {
        0
    };
    let mut detail = out
        .errors
        .get(sel_idx)
        .map(|e| {
            wrap_message(
                &format!(
                    "{}: {}",
                    sanitize_display(&e.path),
                    sanitize_display(&crate::l10n::scan_error_message(app.locale, &e.kind))
                ),
                inner_w,
            )
        })
        .unwrap_or_default();
    if detail.len() > max_detail_h {
        detail.truncate(max_detail_h);
        if let Some(last) = detail.last_mut() {
            *last = fit_width(&format!("{last} ..."), inner_w);
        }
    }
    let detail_count = detail.len();
    let list_h = inner_h.saturating_sub(detail_count + usize::from(detail_count > 0));
    let start = sel_idx.saturating_sub(list_h / 2).min(
        out.errors
            .len()
            .saturating_sub(list_h.min(out.errors.len())),
    );
    let end = (start + list_h).min(out.errors.len());
    let mut lines = Vec::new();
    for (i, e) in out.errors[start..end].iter().enumerate() {
        let sel = start + i == sel_idx;
        let style = if sel { selected_base() } else { Style::new() };
        let index_style = if sel {
            style.fg(SELECTED_DIM)
        } else {
            style.fg(Color::DarkGray)
        };
        let text = format!(
            "{}: {}",
            short_path_display(&sanitize_display(&e.path), inner_w / 2),
            sanitize_display(&crate::l10n::scan_error_message(app.locale, &e.kind))
        );
        lines.push(Line::from(vec![
            Span::styled(format!("{:>5} ", start + i + 1), index_style),
            Span::styled(fit_width(&text, inner_w.saturating_sub(6)), style),
        ]));
    }
    if detail_count > 0 {
        lines.push(Line::from(Span::styled(
            "-".repeat(inner_w),
            Style::new().fg(Color::DarkGray),
        )));
        for line in detail {
            lines.push(Line::from(Span::styled(line, Style::new())));
        }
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
    let width = area.width.saturating_sub(4) as usize;
    let mut lines: Vec<Line<'static>> = Vec::new();
    for text in app.help_lines() {
        for piece in wrap_help_line(text, width) {
            lines.push(Line::from(piece));
        }
    }

    let inner_h = area.height.saturating_sub(2) as usize;
    let max_scroll = lines.len().saturating_sub(inner_h);
    app.help_max_scroll = max_scroll.min(u16::MAX as usize) as u16;
    let scroll = (app.help_scroll as usize).min(max_scroll);
    app.help_scroll = scroll as u16;

    let title = crate::l10n::tui::labels(app.locale).help_title;
    f.render_widget(
        Paragraph::new(lines)
            .block(Block::new().borders(Borders::ALL).title(title))
            .scroll((scroll as u16, 0)),
        area,
    );
}

fn draw_confirm_quit(f: &mut Frame, app: &App, area: Rect) {
    let labels = crate::l10n::tui::labels(app.locale);
    let width = 62u16.min(area.width);
    let inner_w = width.saturating_sub(2) as usize;
    let body = labels.confirm_quit_body;
    let keys = labels.confirm_quit_keys;
    let mut lines: Vec<Line<'static>> = Vec::new();
    if body.width() <= inner_w && keys.width() <= inner_w {
        lines.push(Line::from(body));
        lines.push(Line::from(""));
        lines.push(Line::from(keys));
    } else {
        for piece in wrap_message(body, inner_w) {
            lines.push(Line::from(piece));
        }
        lines.push(Line::from(""));
        for piece in wrap_display(keys, inner_w) {
            lines.push(Line::from(piece));
        }
    }
    let height = (lines.len() as u16 + 2).min(area.height);
    let rect = centered(area, width, height);
    f.render_widget(Clear, rect);
    f.render_widget(
        Paragraph::new(lines).block(
            Block::new()
                .borders(Borders::ALL)
                .title(labels.confirm_title),
        ),
        rect,
    );
}

/// 削除確認ダイアログ。
///
/// 全ロケール共通の仕様:
///
/// - パス以外の行 (安全注意・ブロック理由・エラー) は文章メッセージとして
///   文の区切りで改行し、1 文が表示幅を超える場合だけ表示幅で折り返す
///   (`...` で切らない)。
/// - 高さは内容に応じて伸縮し、端末高さを超える分は中央をスクロールする
///   (`Up/Down` / `PgUp` / `PgDn` / `Home` / `End`)。スクロール中はタイトルに
///   位置を表示する。
/// - 上端に対象パス、下端に確認プロンプト / キー案内とエラーを固定する。
///   極小端末ではパス固定を先に外し、プロンプトと Esc 案内を最後まで残す。
fn draw_confirm_delete(f: &mut Frame, app: &mut App, area: Rect) {
    let labels = crate::l10n::tui::labels(app.locale);
    let Some(target) = app.delete_target.as_ref() else {
        let rect = centered(area, 76, 5);
        f.render_widget(Clear, rect);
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

    // 描画に使う値を先に取り出す (スクロール状態の更新と借用を分けるため)。
    let kind_node = target.kind;
    let recursive = target.recursive.as_ref();
    let kind = match kind_node {
        NodeKind::Dir if recursive.is_some() => labels.dir_recursive_kind,
        NodeKind::Dir => labels.dir_kind,
        NodeKind::File => labels.file_kind,
        NodeKind::Other => labels.link_kind,
        NodeKind::Blocked => labels.blocked_kind,
    };
    let path_raw = sanitize_display(&target.path.display().to_string());
    let input = target.input.clone();
    let error = target.error.clone();
    let blocked_reason = target.blocked_reason;
    let server_enforced = target.server_enforced;
    let bytes = target.bytes;
    let files = target.files;
    let dirs = target.dirs;
    let truncated = target.truncated;
    let hidden = target.hidden;

    // 幅は現行の 76 桁 (端末幅でクランプ)。折り返しはクランプ後の内側幅で行う。
    let inner_w = 76u16.min(area.width).saturating_sub(2) as usize;
    let dim = Style::new().fg(Color::DarkGray);
    let value = Style::new().fg(Color::Cyan);
    let red = Style::new().fg(Color::Red);
    let yellow = Style::new().fg(Color::Yellow);

    let value_w = |label: &str| inner_w.saturating_sub(label.width());

    // 上端固定: 対象パス (末尾を残して省略)。
    let path = short_path_display(&path_raw, value_w(labels.target_label));
    let target_line = Line::from(vec![
        Span::styled(labels.target_label.to_string(), dim),
        Span::styled(fit_width(&path, value_w(labels.target_label)), value),
    ]);

    // 中央 (スクロール領域): 種類・サイズ・内容・安全注意。
    let mut body: Vec<Line<'static>> = Vec::new();
    body.push(Line::from(vec![
        Span::styled(labels.kind_label.to_string(), dim),
        Span::styled(fit_width(kind, value_w(labels.kind_label)), Style::new()),
    ]));
    body.push(Line::from(vec![
        Span::styled(labels.size_label.to_string(), dim),
        Span::styled(
            fit_width(
                &format!(
                    "{} ({})",
                    app.size_format.format(bytes),
                    app.metric_display_label()
                ),
                value_w(labels.size_label),
            ),
            Style::new(),
        ),
    ]));
    if kind_node == NodeKind::Dir {
        body.push(Line::from(vec![
            Span::styled(labels.contents_label.to_string(), dim),
            Span::styled(
                fit_width(
                    &crate::l10n::tui::delete_contents_value(
                        app.locale,
                        human_count(files),
                        human_count(dirs),
                    ),
                    value_w(labels.contents_label),
                ),
                Style::new(),
            ),
        ]));
    }
    body.push(Line::from(""));

    if recursive.is_some() {
        push_wrapped(&mut body, labels.recursive_mode, yellow, inner_w);
    }

    if hidden {
        push_wrapped(&mut body, labels.hidden_target_note, yellow, inner_w);
    }

    if server_enforced {
        push_wrapped(&mut body, labels.server_enforced_note, yellow, inner_w);
    }

    if let Some(reason) = blocked_reason {
        push_wrapped(
            &mut body,
            &format!(
                " {}",
                crate::l10n::delete_block_reason_message(app.locale, &reason)
            ),
            red.add_modifier(Modifier::BOLD),
            inner_w,
        );
        body.push(Line::from(""));
    } else {
        push_wrapped(
            &mut body,
            labels.irreversible,
            red.add_modifier(Modifier::BOLD),
            inner_w,
        );
        if let Some(info) = recursive {
            for &risk in &info.risks {
                let style = match risk {
                    RecursiveDeleteRisk::UnixMountCross
                    | RecursiveDeleteRisk::PartialDeletion
                    | RecursiveDeleteRisk::NoCancel => red,
                    _ => yellow,
                };
                push_wrapped(
                    &mut body,
                    &format!(
                        " {}",
                        crate::l10n::recursive_delete_risk_message(app.locale, risk)
                    ),
                    style,
                    inner_w,
                );
            }
        } else if kind_node == NodeKind::Dir {
            push_wrapped(&mut body, labels.dir_empty_only, red, inner_w);
            if truncated {
                push_wrapped(&mut body, labels.truncated_delete_warn, red, inner_w);
            }
        } else if kind_node == NodeKind::Other {
            push_wrapped(&mut body, labels.link_target_kept, Style::new(), inner_w);
        } else if kind_node == NodeKind::Blocked {
            push_wrapped(&mut body, labels.blocked_delete_note, yellow, inner_w);
        }
        if app.profile_label == "network" {
            push_wrapped(&mut body, labels.network_item, yellow, inner_w);
        }
        body.push(Line::from(""));
    }

    // 下端固定: 確認プロンプト / キー案内とエラー。
    let mut bottom: Vec<Line<'static>> = Vec::new();
    if blocked_reason.is_some() {
        bottom.push(Line::from(Span::styled(
            fit_width(labels.close_hint, inner_w),
            dim,
        )));
    } else if kind_node == NodeKind::Dir {
        bottom.push(Line::from(vec![
            Span::styled(
                if recursive.is_some() {
                    labels.confirm_delete.to_string()
                } else {
                    labels.confirm_yes.to_string()
                },
                Style::new(),
            ),
            Span::styled(
                format!("[ {input} ]"),
                selected_base().add_modifier(Modifier::BOLD),
            ),
        ]));
        bottom.push(Line::from(Span::styled(
            fit_width(labels.enter_delete_esc_cancel, inner_w),
            dim,
        )));
    } else {
        bottom.push(Line::from(Span::styled(
            fit_width(labels.y_delete_esc_cancel, inner_w),
            yellow,
        )));
    }
    if let Some(err) = &error {
        push_wrapped(&mut bottom, &format!(" ! {err}"), red, inner_w);
    }

    // 高さは内容に合わせる (端末高さでクランプ)。
    let body_count = body.len() as u16;
    let bottom_count = bottom.len() as u16;
    let needed = 1 + body_count + bottom_count + 2; // 上端 + 中央 + 下端 + 枠
    let height = needed.min(area.height);
    let rect = centered(area, 76u16.min(area.width), height);
    f.render_widget(Clear, rect);

    let inner = Rect {
        x: rect.x + 1,
        y: rect.y + 1,
        width: rect.width.saturating_sub(2),
        height: rect.height.saturating_sub(2),
    };
    let inner_h = inner.height as usize;

    // 極小端末では上端のパス固定を先に外し、プロンプト / キー案内を優先する。
    let mut show_top = true;
    let mut fixed = 1 + bottom_count as usize;
    if inner_h < fixed + 1 {
        show_top = false;
        fixed = bottom_count as usize;
    }
    let scroll_h = inner_h.saturating_sub(fixed);
    let scroll_max = (body_count as usize).saturating_sub(scroll_h);
    app.delete_scroll_max = scroll_max as u16;
    app.delete_scroll = (app.delete_scroll as usize).min(scroll_max) as u16;
    let scroll = app.delete_scroll as usize;

    let title_label = if recursive.is_some() {
        labels.recursive_delete_title
    } else {
        labels.delete_title
    };
    let title = if scroll_max > 0 {
        format!(
            " {} {}/{} [Up/Down] ",
            title_label.trim(),
            scroll + 1,
            scroll_max + 1
        )
    } else {
        title_label.to_string()
    };

    let top_h = u16::from(show_top);
    let bottom_area = Rect {
        x: inner.x,
        y: inner.y + inner_h as u16 - bottom_count.min(inner_h as u16),
        width: inner.width,
        height: bottom_count.min(inner_h as u16),
    };
    let scroll_area = Rect {
        x: inner.x,
        y: inner.y + top_h,
        width: inner.width,
        height: scroll_h as u16,
    };

    f.render_widget(Block::new().borders(Borders::ALL).title(title), rect);
    if show_top {
        f.render_widget(
            Paragraph::new(vec![target_line]),
            Rect {
                height: top_h,
                ..inner
            },
        );
    }
    f.render_widget(
        Paragraph::new(body).scroll((app.delete_scroll, 0)),
        scroll_area,
    );
    f.render_widget(Paragraph::new(bottom), bottom_area);
}
fn draw_export_form(f: &mut Frame, app: &App, area: Rect) {
    let width = 72u16.min(area.width);
    let inner_w = width.saturating_sub(2) as usize;
    let format = EXPORT_FORMATS[app.export_sel.min(EXPORT_FORMATS.len() - 1)];
    let focus = app.export_focus;
    let marker = |f: ExportFocus| if focus == f { ">" } else { " " };
    let field_style = |f: ExportFocus| {
        if focus == f {
            selected_base().add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        }
    };
    let dim = Style::new().fg(Color::DarkGray);
    let labels = crate::l10n::tui::labels(app.locale);

    let format_text = format!(
        "{}  .{}",
        crate::l10n::tui::export_format_label(
            app.locale,
            format.label(),
            export_machine_name(format),
        ),
        format.extension()
    );
    let top_enabled = format.uses_top();
    let top_text = if top_enabled {
        format!("[ {} ]", app.export_top)
    } else {
        "-".to_string()
    };
    let depth_enabled = format.uses_depth();
    let depth_text = if depth_enabled {
        format!("[ {} ]", app.export_depth)
    } else {
        "-".to_string()
    };
    let save_text = if focus == ExportFocus::Save {
        labels.export_save_active
    } else {
        labels.export_save_idle
    };

    let mut lines: Vec<Line<'static>> = Vec::new();
    if inner_w >= 56 {
        // 広い画面: 値を 28 桁に揃え、注記を同じ行に置く。
        lines.push(Line::from(vec![
            Span::styled(
                format!(" {} {}", marker(ExportFocus::Format), labels.format_label),
                Style::new(),
            ),
            Span::styled(
                pad_right(&format_text, 28),
                field_style(ExportFocus::Format),
            ),
        ]));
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
            Span::styled(save_text, field_style(ExportFocus::Save)),
        ]));
        lines.push(Line::from(""));
        push_export_path(&mut lines, app, labels, inner_w);
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            fit_width(labels.export_keys_1, inner_w),
            dim,
        )));
        lines.push(Line::from(Span::styled(
            fit_width(labels.export_keys_2, inner_w),
            dim,
        )));
    } else {
        // 狭い画面: 固定幅のパディングをやめ、ラベルと値を 1 行にまとめる。
        lines.push(export_field_line(
            marker(ExportFocus::Format),
            labels.format_label,
            &format_text,
            field_style(ExportFocus::Format),
            None,
            inner_w,
        ));
        lines.push(export_field_line(
            marker(ExportFocus::Top),
            labels.count_label,
            &top_text,
            if top_enabled {
                field_style(ExportFocus::Top)
            } else {
                dim
            },
            Some((labels.unlimited, dim)),
            inner_w,
        ));
        lines.push(export_field_line(
            marker(ExportFocus::Depth),
            labels.depth_label,
            &depth_text,
            if depth_enabled {
                field_style(ExportFocus::Depth)
            } else {
                dim
            },
            Some((labels.no_tree, dim)),
            inner_w,
        ));
        lines.push(export_field_line(
            marker(ExportFocus::Save),
            "",
            save_text,
            field_style(ExportFocus::Save),
            None,
            inner_w,
        ));
        push_export_path(&mut lines, app, labels, inner_w);
        if inner_w >= 28 {
            for text in [labels.export_keys_compact_1, labels.export_keys_compact_2] {
                for piece in wrap_display(text, inner_w) {
                    lines.push(Line::from(Span::styled(piece, dim)));
                }
            }
        } else {
            lines.push(Line::from(Span::styled(
                fit_width(labels.export_keys_min, inner_w),
                dim,
            )));
        }
    }
    match &app.export_error {
        Some(err) => {
            for piece in wrap_message(&format!(" ! {err}"), inner_w) {
                lines.push(Line::from(Span::styled(piece, Style::new().fg(Color::Red))));
            }
        }
        None => lines.push(Line::from("")),
    }

    let needed_h = lines.len() as u16 + 2;
    let height = if inner_w >= 56 {
        needed_h.max(13)
    } else {
        needed_h
    }
    .min(area.height);
    let rect = centered(area, width, height);
    f.render_widget(Clear, rect);
    f.render_widget(
        Paragraph::new(lines).block(
            Block::new()
                .borders(Borders::ALL)
                .title(labels.export_title),
        ),
        rect,
    );
}

/// 保存フォームの保存先パス行を追加する。
fn push_export_path(
    lines: &mut Vec<Line<'static>>,
    app: &App,
    labels: crate::l10n::tui::Labels,
    inner_w: usize,
) {
    let preview = app.export_preview_path().display().to_string();
    let path = short_path_display(&sanitize_display(&preview), inner_w.saturating_sub(9));
    lines.push(Line::from(Span::styled(
        fit_width(&format!("{}{path}", labels.save_dest), inner_w),
        Style::new().fg(Color::Cyan),
    )));
}

/// 狭い保存フォームの 1 行。`label` が空ならマーカーだけの行にする。
fn export_field_line(
    marker: &str,
    label: &str,
    value: &str,
    value_style: Style,
    note: Option<(&str, Style)>,
    inner_w: usize,
) -> Line<'static> {
    let prefix = if label.is_empty() {
        format!(" {marker} ")
    } else {
        format!(" {marker} {} ", label.trim_end())
    };
    let prefix = fit_width(&prefix, inner_w);
    let prefix_w = prefix.width();
    let value = fit_width(value, inner_w.saturating_sub(prefix_w));
    let value_w = value.width();
    let mut spans = vec![
        Span::styled(prefix, Style::new()),
        Span::styled(value, value_style),
    ];
    if let Some((note, style)) = note {
        if !note.is_empty() && prefix_w + value_w + note.width() <= inner_w {
            spans.push(Span::styled(note.to_string(), style));
        }
    }
    Line::from(spans)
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
    let tail = ellipsis(max);
    let limit = max - tail.width();
    let mut out = String::new();
    let mut w = 0usize;
    for c in s.chars() {
        let cw = c.width().unwrap_or(0);
        if w + cw > limit {
            break;
        }
        out.push(c);
        w += cw;
    }
    out.push_str(tail);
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

/// 表示幅でテキストを折り返す。
///
/// - ASCII の空白を優先して折り位置に使う (語はなるべく分割しない)。
/// - `max` を超える語 (CJK の連続や長い英単語) は文字境界で折る。
/// - 先頭の空白 (安全注意のインデント) は最初の行に保持する。
/// - 連続する空白と行末・行頭の空白は詰める。
fn wrap_display(s: &str, max: usize) -> Vec<String> {
    use unicode_width::UnicodeWidthChar;
    let width_of = |c: char| c.width().unwrap_or(0);
    if max == 0 {
        return vec![s.to_string()];
    }
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    let mut line_w = 0usize;
    if s.starts_with(' ') {
        line.push(' ');
        line_w = 1;
    }
    for word in s.split(' ').filter(|w| !w.is_empty()) {
        let word_w: usize = word.chars().map(width_of).sum();
        let sep = usize::from(!line.is_empty() && !line.ends_with(' '));
        if line_w + sep + word_w <= max {
            if sep == 1 {
                line.push(' ');
                line_w += 1;
            }
            line.push_str(word);
            line_w += word_w;
            continue;
        }
        // 現在の行を確定する。空白だけの行は捨てる。
        if !line.is_empty() && !line.trim().is_empty() {
            out.push(std::mem::take(&mut line));
        } else {
            line.clear();
        }
        line_w = 0;
        if word_w <= max {
            line.push_str(word);
            line_w = word_w;
        } else {
            for c in word.chars() {
                let cw = width_of(c);
                if line_w + cw > max {
                    out.push(std::mem::take(&mut line));
                    line_w = 0;
                }
                line.push(c);
                line_w += cw;
            }
        }
    }
    if !line.is_empty() || out.is_empty() {
        out.push(line);
    }
    out
}

/// 文章 (日本語 + 英語混在) を表示幅で折り返す。
///
/// - 全角文字 (幅 2 以上) は 1 文字ずつを改行可能な単位として、行を幅まで埋める。
/// - ASCII などの幅 1 の連続は語としてまとめ、語の途中ではなるべく折らない。
/// - 語が表示幅を超える場合は文字境界で折る。
fn wrap_prose(s: &str, max: usize) -> Vec<String> {
    if max == 0 {
        return vec![s.to_string()];
    }
    // (空白を前に伴うか, 文字列, 表示幅)
    let mut units: Vec<(bool, &str, usize)> = Vec::new();
    let mut word_start: Option<usize> = None;
    let mut word_width = 0usize;
    let mut word_space_before = false;
    let mut pending_space = false;
    for (idx, c) in s.char_indices() {
        let cw = c.width().unwrap_or(0);
        let end = idx + c.len_utf8();
        if c == ' ' {
            if let Some(start) = word_start.take() {
                units.push((word_space_before, &s[start..idx], word_width));
                word_width = 0;
            }
            pending_space = true;
        } else if cw >= 2 {
            if let Some(start) = word_start.take() {
                units.push((word_space_before, &s[start..idx], word_width));
                word_width = 0;
            }
            units.push((pending_space, &s[idx..end], cw));
            pending_space = false;
        } else {
            if word_start.is_none() {
                word_start = Some(idx);
                word_space_before = pending_space;
                pending_space = false;
            }
            word_width += cw;
        }
    }
    if let Some(start) = word_start {
        units.push((word_space_before, &s[start..], word_width));
    }
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    let mut line_w = 0usize;
    for (space_before, token, token_w) in units {
        let sep = usize::from(space_before && line_w > 0);
        if line_w + sep + token_w <= max {
            if sep == 1 {
                line.push(' ');
                line_w += 1;
            }
            line.push_str(token);
            line_w += token_w;
            continue;
        }
        if !line.is_empty() {
            out.push(std::mem::take(&mut line));
            line_w = 0;
        }
        if token_w <= max {
            line.push_str(token);
            line_w = token_w;
        } else {
            for c in token.chars() {
                let cw = c.width().unwrap_or(0);
                if line_w > 0 && line_w + cw > max {
                    out.push(std::mem::take(&mut line));
                    line_w = 0;
                }
                line.push(c);
                line_w += cw;
            }
        }
    }
    if !line.is_empty() || out.is_empty() {
        out.push(line);
    }
    out
}

/// 文章メッセージを表示幅で折り返す。
///
/// - `\n` は文・段落の論理的な区切りとして扱い、各区画は必ず新しい行から始める。
/// - 先頭の空白はインデントとして折り返し後の各行にも保持する。
/// - 1 区画が表示幅を超える場合は `wrap_prose` により語/文字境界で幅まで埋める。
/// - キー案内など、空白のレイアウトを保つ文字列には使わず `wrap_display` を使う。
fn wrap_message(s: &str, max: usize) -> Vec<String> {
    if max == 0 {
        return s.split('\n').map(str::to_string).collect();
    }
    let indent: String = s.chars().take_while(|&c| c == ' ').collect();
    let indent_w = indent.len();
    let mut out = Vec::new();
    for raw_segment in s.split('\n') {
        // 後続の文はインデントを持たない生の文面でも、全体のインデントを
        // 付け直す。文面側が同じインデントを持っている場合も二重にならないよう外す。
        let segment = raw_segment
            .strip_prefix(indent.as_str())
            .unwrap_or(raw_segment);
        if segment.is_empty() {
            out.push(String::new());
            continue;
        }
        let avail = max.saturating_sub(indent_w);
        let (prefix, wrap_w) = if avail == 0 {
            ("", max)
        } else {
            (indent.as_str(), avail)
        };
        for piece in wrap_prose(segment, wrap_w) {
            // 極端に狭い幅ではインデントを付けると幅を超えるため、
            // その行だけインデントを省略する。
            if prefix.is_empty() || piece.is_empty() || indent_w + piece.width() <= max {
                out.push(format!("{prefix}{piece}"));
            } else {
                out.push(piece);
            }
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// 単一スタイルの行を表示幅で折り返して追加する。
fn push_wrapped(lines: &mut Vec<Line<'static>>, text: &str, style: Style, width: usize) {
    for piece in wrap_message(text, width) {
        lines.push(Line::from(Span::styled(piece, style)));
    }
}

/// ヘルプ行の「説明の開始位置」を返す。
///
/// キー一覧は `キー + 2 スペース以上 + 説明` の形なので、最初の
/// 2 スペース以上の連続を区切りとして (バイト位置, 表示列) を返す。
fn help_description_start(text: &str) -> Option<(usize, usize)> {
    let indent_w = text.chars().take_while(|&c| c == ' ').count();
    let mut seen_content = false;
    let mut run = 0usize;
    let mut col = 0usize;
    for (idx, ch) in text.char_indices() {
        if ch == ' ' {
            if seen_content {
                run += 1;
            }
        } else {
            if seen_content && run >= 2 {
                if col > indent_w {
                    return Some((idx, col));
                }
                return None;
            }
            run = 0;
            seen_content = true;
        }
        col += ch.width().unwrap_or(0);
    }
    None
}

/// ヘルプ行を表示幅で折り返す。
///
/// キー一覧では説明の開始列に継続行を揃え、注記行では先頭のインデントを
/// 引き継ぐ。狭すぎてキー列を保てない場合はインデントだけを揃える。
fn wrap_help_line(text: &str, max: usize) -> Vec<String> {
    if max == 0 || text.width() <= max {
        return vec![text.to_string()];
    }
    let indent: String = text.chars().take_while(|&c| c == ' ').collect();
    let indent_w = indent.width();

    if let Some((idx, col)) = help_description_start(text) {
        let avail = max.saturating_sub(col);
        if avail >= 2 {
            let prefix = &text[..idx];
            let desc = text[idx..].trim_start();
            let parts = wrap_prose(desc, avail);
            let mut out = Vec::with_capacity(parts.len());
            for (i, part) in parts.into_iter().enumerate() {
                if i == 0 {
                    out.push(format!("{prefix}{part}"));
                } else {
                    out.push(format!("{}{part}", " ".repeat(col)));
                }
            }
            return out;
        }
    }

    let avail = max.saturating_sub(indent_w);
    if avail < 2 {
        return vec![fit_width(text, max)];
    }
    let body = text[indent.len()..].trim_start();
    wrap_prose(body, avail)
        .into_iter()
        .map(|part| format!("{indent}{part}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::DeleteTarget;
    use crate::metric::Metric;
    use crate::path::RootKind;
    use crate::scan::engine::{Control, Progress};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use std::ffi::OsStr;
    use std::sync::Arc;

    fn test_app() -> App {
        let mut app = App::new(
            std::path::PathBuf::from("/tmp"),
            RootKind::Local,
            "local".to_string(),
            Metric::Allocated,
            true,
            false,
            Arc::new(Progress::new()),
            Arc::new(Control::new()),
            2,
            "{}".to_string(),
            crate::locale::Locale::Ja,
        );
        // 描画テストをホストのボリューム有無に依存させない。
        app.volume = None;
        app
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
        assert_eq!(fit_width("abcdef", 4), "a...");
        assert_eq!(fit_width("abcdef", 3), "...");
        assert_eq!(fit_width("abcdef", 2), "..");
        assert_eq!(fit_width("abcdef", 1), ".");
        assert_eq!(fit_width("abcdef", 0), "");
        assert!(fit_width("あいうえお", 6).width() <= 6);
    }

    /// dskr が生成した TUI 文字列に CJK が混ざらないことを確認する
    /// (ユーザーのパスは対象外)。和文句読点 (U+3000〜303F) も含む。
    fn has_cjk(s: &str) -> bool {
        s.chars().any(|c| {
            matches!(
                c as u32,
                0x3000..=0x30FF | 0x31F0..=0x31FF | 0x4E00..=0x9FFF | 0xFF01..=0xFF60
            )
        })
    }

    /// テスト用の削除対象。
    fn delete_target(
        kind: crate::scan::node::NodeKind,
        truncated: bool,
        blocked: Option<crate::delete::DeleteBlockReason>,
    ) -> DeleteTarget {
        DeleteTarget {
            node: 1,
            path: std::path::PathBuf::from("/tmp/a.bin"),
            kind,
            expected: crate::scan::node::FileId::UNKNOWN,
            expected_link_like: false,
            parent_expected: None,
            bytes: 100,
            files: 2,
            dirs: 1,
            truncated,
            hidden: false,
            blocked_reason: blocked,
            server_enforced: false,
            recursive: None,
            input: String::new(),
            error: None,
        }
    }

    /// エラーを 1 件含む走査結果。
    fn sample_outcome_with_error() -> crate::scan::ScanOutcome {
        use crate::oserror::OsError;
        use crate::scan::engine::ScanErrorKind;
        let mut outcome = sample_outcome();
        outcome.errors.push(crate::scan::engine::ScanError {
            path: "/tmp/denied".into(),
            kind: ScanErrorKind::ReadDirFailed {
                source: OsError::new(Some(13), "permission denied"),
            },
        });
        outcome.error_count = 1;
        outcome
    }

    fn en_app() -> App {
        let mut app = App::new(
            std::path::PathBuf::from("/tmp"),
            RootKind::Local,
            "local".to_string(),
            Metric::Allocated,
            true,
            true,
            Arc::new(Progress::new()),
            Arc::new(Control::new()),
            2,
            "{}".to_string(),
            crate::locale::Locale::En,
        );
        // 描画テストをホストのボリューム有無に依存させない。
        app.volume = None;
        app
    }

    fn sample_outcome() -> crate::scan::ScanOutcome {
        use crate::scan::node::{Node, Tree};
        let mut tree = Tree::with_root(OsStr::new("/tmp"), 0);
        let dir = tree
            .push_child_capped(0, OsStr::new("sub"), Node::dir(0, 1, 0), 100)
            .unwrap();
        tree.push_child_capped(
            dir,
            OsStr::new("a.bin"),
            Node::file(dir, 2, 100, 100, 1_704_067_200),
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
    /// レンダリングし、en では CJK が出ないこと、空表示でないことを確認する。
    #[test]
    fn tui_en_renders_without_cjk_across_sizes() {
        let sizes = [(40u16, 10u16), (80, 24), (120, 40)];
        type Setup = (&'static str, fn(&mut App));
        let modes: &[Setup] = &[
            ("normal", |app| {
                app.finish(sample_outcome());
            }),
            ("normal_with_errors", |app| {
                app.finish(sample_outcome_with_error());
            }),
            ("scanning", |app| app.scanning = true),
            ("paused", |app| {
                app.scanning = true;
                app.paused = true;
            }),
            ("cancel_requested", |app| {
                app.scanning = true;
                app.cancel_requested = true;
            }),
            ("help", |app| {
                app.finish(sample_outcome());
                app.mode = Mode::Help;
            }),
            ("confirm_quit", |app| {
                app.scanning = true;
                app.mode = Mode::ConfirmQuit;
            }),
            ("confirm_delete_file", |app| {
                app.finish(sample_outcome());
                app.delete_target = Some(delete_target(
                    crate::scan::node::NodeKind::File,
                    false,
                    None,
                ));
                app.mode = Mode::ConfirmDelete;
            }),
            ("confirm_delete_dir_truncated", |app| {
                app.finish(sample_outcome());
                app.delete_target =
                    Some(delete_target(crate::scan::node::NodeKind::Dir, true, None));
                app.mode = Mode::ConfirmDelete;
            }),
            ("confirm_delete_link", |app| {
                app.finish(sample_outcome());
                app.delete_target = Some(delete_target(
                    crate::scan::node::NodeKind::Other,
                    false,
                    None,
                ));
                app.mode = Mode::ConfirmDelete;
            }),
            ("confirm_delete_blocked", |app| {
                app.delete_target = Some(delete_target(
                    crate::scan::node::NodeKind::File,
                    false,
                    Some(crate::delete::DeleteBlockReason::NetworkRoot),
                ));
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
            ("errors_with_items", |app| {
                app.finish(sample_outcome_with_error());
                app.mode = Mode::Errors;
            }),
        ];

        for (name, setup) in modes {
            for (w, h) in sizes {
                let mut app = en_app();
                setup(&mut app);
                let text = render(&mut app, w, h);
                assert!(!text.trim().is_empty(), "en の {name} が空です ({w}x{h})");
                assert!(
                    !has_cjk(&text),
                    "en の {name} に CJK が混ざりました ({w}x{h}): {text}"
                );
            }
        }
    }

    /// 走査中などの長いメッセージが切れずに折り返されること。
    #[test]
    fn scanning_message_wraps_instead_of_truncating() {
        let mut app = test_app();
        app.scanning = true;
        let text = render(&mut app, 40, 12);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("走査中"), "{text}");
        assert!(compact.contains("q:終了"), "{text}");
    }

    #[test]
    fn help_wrap_preserves_key_columns_and_width() {
        let key = "  s              Sort order (size > name > files > mtime)";
        let pieces = wrap_help_line(key, 40);
        assert!(pieces.len() > 1, "{pieces:?}");
        assert!(pieces.iter().all(|p| p.width() <= 40), "{pieces:?}");
        assert!(pieces[0].starts_with("  s"), "{pieces:?}");
        assert!(pieces[1].starts_with(&" ".repeat(17)), "{pieces:?}");
        assert!(pieces.concat().contains("mtime"), "{pieces:?}");
    }

    #[test]
    fn help_wrap_notes_keep_indent_and_fit() {
        let note = "  これは長い注記で、狭い画面では折り返して表示されます";
        let pieces = wrap_help_line(note, 20);
        assert!(pieces.len() > 1, "{pieces:?}");
        assert!(pieces.iter().all(|p| p.width() <= 20), "{pieces:?}");
        assert!(pieces.iter().all(|p| p.starts_with("  ")), "{pieces:?}");
    }

    #[test]
    fn help_wrap_very_narrow_does_not_exceed_width() {
        let key = "  s              Sort order (size > name > files > mtime)";
        let pieces = wrap_help_line(key, 10);
        assert!(pieces.len() > 1, "{pieces:?}");
        assert!(pieces.iter().all(|p| p.width() <= 10), "{pieces:?}");
    }

    /// 折り返しが文字を失わず、各行が幅に収まること。
    #[test]
    fn wrap_display_preserves_content_and_respects_width() {
        let texts = [
            " この操作は取り消せません。",
            " Only empty folders are deleted. Contents are not deleted.",
            " If there are items not shown, the folder may not be deletable even when empty.",
            "abc",
        ];
        for text in texts {
            for max in [1usize, 2, 5, 8, 20, 38, 74] {
                let lines = wrap_display(text, max);
                assert!(!lines.is_empty(), "{text:?} max={max}");
                for line in &lines {
                    // 幅 1 では全角 1 文字が 1 行を超えるため、
                    // 「1 文字だけの行」のみ例外的に許す。
                    assert!(
                        line.width() <= max || line.chars().count() == 1,
                        "行が幅を超えました: {line:?} (max={max})"
                    );
                }
                let joined: String = lines.concat().chars().filter(|c| *c != ' ').collect();
                let original: String = text.chars().filter(|c| *c != ' ').collect();
                assert_eq!(
                    joined, original,
                    "折り返しで文字が失われました: {text:?} max={max}"
                );
            }
        }
        // max を超える語は文字境界で折れる。
        let lines = wrap_display("abcdefghij", 4);
        assert!(lines.iter().all(|l| l.width() <= 4));
        assert_eq!(lines.concat(), "abcdefghij");
        // 先頭のインデントは保持される。
        assert_eq!(wrap_display(" x", 10), vec![" x"]);
    }

    #[test]
    fn wrap_message_breaks_at_explicit_sentence_boundaries() {
        let ja = " 空のフォルダのみ削除できます。\n中身は削除しません。";
        assert_eq!(
            wrap_message(ja, 74),
            vec![" 空のフォルダのみ削除できます。", " 中身は削除しません。"]
        );
        let en = " Only empty folders are deleted.\nContents are not deleted.";
        assert_eq!(
            wrap_message(en, 74),
            vec![
                " Only empty folders are deleted.",
                " Contents are not deleted."
            ]
        );
        // 文の区切り以外の `.` や `...`、パスは改行に使わない。
        let path_text = " path /tmp/a.bin: e.g. bad...";
        assert_eq!(wrap_message(path_text, 74), vec![path_text]);
    }

    /// 日本語と英語が混在する文は、空白で早く折らず表示幅まで埋める。
    #[test]
    fn wrap_message_fills_mixed_japanese_lines_to_display_width() {
        let text =
            " 現在の Windows 実装では reparse point のリンクだけが削除され、ターゲットは残ります。";
        let lines = wrap_message(text, 74);
        assert!(lines.len() >= 2, "{lines:?}");
        for line in &lines {
            assert!(line.starts_with(' '), "{line:?}");
            assert!(line.width() <= 74, "{line:?}");
        }
        assert!(
            !lines[0].trim_end().ends_with("reparse point"),
            "空白で早く折れている: {lines:?}"
        );
        assert!(lines[0].contains("のリンク"), "{lines:?}");
        assert!(
            lines[0].width() > 60,
            "1 行目が表示幅まで使われていない: {lines:?}"
        );
        let joined: String = lines.concat().chars().filter(|c| *c != ' ').collect();
        let original: String = text.chars().filter(|c| *c != ' ').collect();
        assert_eq!(joined, original);
    }

    #[test]
    fn wrap_message_wraps_long_sentences_and_keeps_indent() {
        let text = " 一文目です。\n二文目は長い文章で、表示幅を超える場合に折り返されます。";
        let lines = wrap_message(text, 20);
        assert!(lines.len() > 2, "{lines:?}");
        assert_eq!(lines[0], " 一文目です。");
        for line in &lines {
            assert!(line.starts_with(' '), "インデントが消えた: {line:?}");
            assert!(
                line.width() <= 20 || line.trim_start().chars().count() == 1,
                "幅を超えた: {line:?}"
            );
        }
        assert!(lines.iter().any(|l| l.starts_with(" 二文目")), "{lines:?}");
        let joined: String = lines.concat().chars().filter(|c| *c != ' ').collect();
        let original: String = text.chars().filter(|c| *c != ' ' && *c != '\n').collect();
        assert_eq!(joined, original);
    }

    #[test]
    fn wrap_message_preserves_content_at_tiny_widths() {
        let texts = [
            " この操作は取り消せません。",
            " 一文目です。\n二文目です。",
            "abcdef ghij",
        ];
        for text in texts {
            for max in [1usize, 2, 3, 5, 8] {
                let lines = wrap_message(text, max);
                assert!(!lines.is_empty());
                for line in &lines {
                    assert!(
                        line.width() <= max || line.chars().count() == 1,
                        "{text:?} max={max}: {line:?}"
                    );
                }
                let joined: String = lines.concat().chars().filter(|c| *c != ' ').collect();
                let original: String = text.chars().filter(|c| *c != ' ' && *c != '\n').collect();
                assert_eq!(joined, original, "{text:?} max={max}");
            }
        }
    }

    /// 極小端末 (40x10) でも、スクロールすれば安全注意を最後まで読め、
    /// 確認プロンプトとキー案内は常に見えること。
    #[test]
    fn delete_dialog_scrolls_and_keeps_prompt_visible() {
        let mut app = en_app();
        app.delete_target = Some(delete_target(crate::scan::node::NodeKind::Dir, true, None));
        app.mode = Mode::ConfirmDelete;
        let (w, h) = (40u16, 10u16);

        let text = render(&mut app, w, h);
        assert!(
            app.delete_scroll_max > 0,
            "40x10 ではスクロールが必要: {text}"
        );
        assert!(text.contains("[Up/Down]"), "位置表示がある: {text}");

        let scroll_max = app.delete_scroll_max;
        for s in 0..=scroll_max {
            app.delete_scroll = s;
            let text = render(&mut app, w, h);
            // プロンプトと Esc 案内はどのスクロール位置でも見える。
            assert!(text.contains("Type yes"), "{s}: {text}");
            assert!(text.contains("[Esc]"), "{s}: {text}");
            assert!(
                text.contains(&format!("{}/{}", s + 1, scroll_max + 1)),
                "位置表示が不正: {s}: {text}"
            );
        }

        // 最後までスクロールすると安全注意の末尾まで見える。
        app.delete_scroll = scroll_max;
        let text = render(&mut app, w, h);
        assert!(text.contains("empty."), "末尾まで読めない: {text}");
    }

    /// 通常サイズではスクロールが不要で、安全注意が全文見えること。
    #[test]
    fn delete_dialog_needs_no_scroll_on_normal_size() {
        let warn_tail = [
            (crate::locale::Locale::Ja, "あります。"),
            (crate::locale::Locale::En, "empty."),
        ];
        for (locale, tail) in warn_tail {
            let mut app = en_app();
            app.locale = locale;
            app.delete_target = Some(delete_target(crate::scan::node::NodeKind::Dir, true, None));
            app.mode = Mode::ConfirmDelete;
            let text = render(&mut app, 80, 24);
            assert_eq!(app.delete_scroll_max, 0, "{locale:?}: {text}");
            assert!(!text.contains("[Up/Down]"), "{locale:?}: {text}");
            // TestBackend は全角文字の隣に空白セルを置くため、
            // 空白を詰めて比較する。
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            assert!(compact.contains(tail), "{locale:?}: {text}");
        }
    }

    /// スクロールキーで位置が動き、上限で止まること。
    #[test]
    fn delete_dialog_scroll_keys_clamp() {
        use crossterm::event::KeyCode;
        let mut app = en_app();
        app.delete_target = Some(delete_target(crate::scan::node::NodeKind::Dir, true, None));
        app.mode = Mode::ConfirmDelete;
        render(&mut app, 40, 10);
        let max = app.delete_scroll_max;
        assert!(max > 0);

        for _ in 0..100 {
            app.on_key(crossterm::event::KeyEvent::new(
                KeyCode::Down,
                crossterm::event::KeyModifiers::NONE,
            ));
        }
        assert_eq!(app.delete_scroll, max);

        for _ in 0..100 {
            app.on_key(crossterm::event::KeyEvent::new(
                KeyCode::Up,
                crossterm::event::KeyModifiers::NONE,
            ));
        }
        assert_eq!(app.delete_scroll, 0);

        app.on_key(crossterm::event::KeyEvent::new(
            KeyCode::End,
            crossterm::event::KeyModifiers::NONE,
        ));
        assert_eq!(app.delete_scroll, max);
        app.on_key(crossterm::event::KeyEvent::new(
            KeyCode::Home,
            crossterm::event::KeyModifiers::NONE,
        ));
        assert_eq!(app.delete_scroll, 0);
    }

    /// ブロック理由は極小端末でも切れずに読めること。
    #[test]
    fn delete_dialog_blocked_reason_fully_visible() {
        let tails = [
            (crate::locale::Locale::Ja, "削除できません"),
            (crate::locale::Locale::En, "cannotbedeleted"),
        ];
        for (locale, tail) in tails {
            let mut app = en_app();
            app.locale = locale;
            app.delete_target = Some(delete_target(
                crate::scan::node::NodeKind::File,
                false,
                Some(crate::delete::DeleteBlockReason::NetworkRoot),
            ));
            app.mode = Mode::ConfirmDelete;
            // どのスクロール位置を連結しても理由の末尾まで読めること。
            // TestBackend は全角文字の隣に空白セルを置くため、
            // 空白を詰めて比較する。
            render(&mut app, 40, 10);
            let mut all = String::new();
            for s in 0..=app.delete_scroll_max {
                app.delete_scroll = s;
                all.push_str(&render(&mut app, 40, 10));
            }
            let compact: String = all.chars().filter(|c| !c.is_whitespace()).collect();
            assert!(compact.contains(tail), "{locale:?}: {all}");
        }
    }

    /// エラーがあるときのヘッダにエラー行が出ること (en)。
    #[test]
    fn header_shows_error_brief_in_english() {
        let mut app = en_app();
        app.finish(sample_outcome_with_error());
        let text = render(&mut app, 100, 30);
        assert!(text.contains("Errors 1 (E: list)"), "{text}");
    }

    #[test]
    fn header_shows_shared_once_without_duplicate_note() {
        let mut outcome = sample_outcome();
        outcome.tree.shared_once = Some(vec![700, 700, 700]);
        outcome.tree.shared_blocks = crate::scan::shared::SharedBlockSummary {
            applied: true,
            published: true,
            shared_blocks_once: Some(700),
            exact: true,
            baseline: false,
            statuses: vec![crate::scan::shared::SharedBlockStatus::Exact],
        };
        let mut app = test_app();
        app.metric = Metric::SharedOnce;
        app.finish(outcome);

        let text = render(&mut app, 140, 30);
        let header = text
            .lines()
            .map(|line| {
                line.chars()
                    .filter(|c| !c.is_whitespace())
                    .collect::<String>()
            })
            .find(|line| line.contains("共有ブロック(1回計上)"))
            .unwrap_or_else(|| panic!("{text}"));
        // 指標名のほかに注記を重ねて出さない。
        assert_eq!(header.matches("共有ブロック").count(), 1, "{header}");
    }

    #[test]
    fn header_shows_volume_filesystem_and_free_space() {
        let mut app = test_app();
        app.finish(sample_outcome());
        app.volume = Some(crate::scan::platform::VolumeInfo {
            filesystem: Some("ReFS".into()),
            total_bytes: Some(100 * 1024 * 1024),
            available_bytes: Some(25 * 1024 * 1024),
        });

        // 狭い端末でも独立した行として表示される。
        let text = render(&mut app, 80, 30);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("ReFS"), "{text}");
        assert!(compact.contains("空き容量"), "{text}");
        assert!(compact.contains("合計容量"), "{text}");
    }

    #[test]
    fn header_marks_non_exact_shared_once_metric() {
        let mut outcome = sample_outcome();
        outcome.tree.shared_once = Some(vec![700, 700, 700]);
        outcome.tree.shared_blocks = crate::scan::shared::SharedBlockSummary {
            applied: true,
            published: true,
            shared_blocks_once: Some(700),
            exact: false,
            baseline: true,
            statuses: vec![crate::scan::shared::SharedBlockStatus::ResourceLimitExceeded],
        };
        let mut app = test_app();
        app.metric = Metric::SharedOnce;
        app.finish(outcome);

        let text = render(&mut app, 140, 30);
        let header = text
            .lines()
            .map(|line| {
                line.chars()
                    .filter(|c| !c.is_whitespace())
                    .collect::<String>()
            })
            .find(|line| line.contains("共有ブロック(1回計上)"))
            .unwrap_or_else(|| panic!("{text}"));
        // exact でない場合は、値が重複しても `!` 付きの注記を残す。
        assert!(header.matches("共有ブロック").count() >= 2, "{header}");
        assert!(header.contains('!'), "{header}");
    }

    #[test]
    fn errors_screen_shows_selected_error_in_full() {
        let mut out = sample_outcome_with_error();
        out.errors[0].path = format!("/tmp/{}TAIL", "a".repeat(120));
        let mut app = en_app();
        app.finish(out);
        app.mode = Mode::Errors;

        let text = render(&mut app, 100, 30);
        assert!(text.contains("TAIL"), "{text}");
        assert!(text.contains("permission denied"), "{text}");
        assert!(text.contains("[Esc/q]"), "{text}");

        let text = render(&mut app, 40, 12);
        assert!(text.contains("TAIL"), "{text}");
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
            parent_expected: None,
            bytes: 100,
            files: 0,
            dirs: 0,
            truncated: false,
            hidden: false,
            blocked_reason: None,
            server_enforced: false,
            recursive: None,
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
    fn bar_uses_background_colored_spaces() {
        let quarter = bar_spans(25.0, 20, false);
        assert_eq!(quarter[0].content.as_ref(), " ".repeat(5).as_str());
        assert_eq!(quarter[1].content.as_ref(), " ".repeat(15).as_str());
        assert_eq!(quarter[0].style.bg, Some(BAR_FILLED_BG));
        assert_eq!(quarter[1].style.bg, Some(BAR_EMPTY_BG));
        assert!(quarter.iter().all(|s| s.content.chars().all(|c| c == ' ')));

        let full = bar_spans(100.0, 20, false);
        assert_eq!(full[0].content.as_ref(), " ".repeat(20).as_str());
        assert!(full[1].content.is_empty());

        let empty = bar_spans(0.0, 20, false);
        assert!(empty[0].content.is_empty());
        assert_eq!(empty[1].content.as_ref(), " ".repeat(20).as_str());

        let selected = bar_spans(50.0, 20, true);
        assert_eq!(selected[1].style.bg, Some(SELECTED_BAR_EMPTY_BG));

        let zero = bar_spans(50.0, 0, false);
        assert!(zero[0].content.is_empty() && zero[1].content.is_empty());
    }

    /// 端末フォントのグリフ幅とアプリの計算が食い違いやすい文字か。
    ///
    /// East Asian Ambiguous (CJK フォントで全角になり得る) と、
    /// 日本語フォントで全角になりやすいブロック要素を検出する。
    fn is_ambiguous_glyph(ch: char) -> bool {
        let narrow = ch.width().unwrap_or(0);
        let cjk = ch.width_cjk().unwrap_or(0);
        (cjk > narrow) || (0x2580..=0x259F).contains(&(ch as u32))
    }

    /// TUI に幅が曖昧な文字を出さないことを確認する。
    ///
    /// ratatui の Block が使う罫線 (U+2500..=U+257F) は、端末が1セルとして
    /// 扱う前提なので許可する (QTerminal は自前描画する)。
    /// フッタの移動キーに使う矢印 (U+2190..=U+21FF) も許可する。フッタには
    /// 罫線がないため、端末フォントで全角になっても右罫線を壊さない。
    fn assert_no_ambiguous_glyphs(text: &str, context: &str) {
        for ch in text.chars() {
            let cp = ch as u32;
            if (0x2500..=0x257F).contains(&cp) || (0x2190..=0x21FF).contains(&cp) {
                continue;
            }
            assert!(
                !is_ambiguous_glyph(ch),
                "{context}: 幅が曖昧な文字 U+{cp:04X} {ch:?} が TUI に出ています"
            );
        }
    }

    #[test]
    fn ambiguous_glyph_guard_detects_known_symbols() {
        for ch in ['░', '█', '…', '↑', '±', '—', '─'] {
            assert!(is_ambiguous_glyph(ch), "{ch:?} を検出できません");
        }
        assert!(!is_ambiguous_glyph('A'));
        assert!(!is_ambiguous_glyph('あ'));
    }

    /// 通常・走査中・ヘルプ・削除確認・エクスポート・エラー一覧を ja/en で描画し、
    /// 端末フォント依存で幅が崩れる文字が出ないことを確認する。
    #[test]
    fn selected_row_uses_high_contrast_colors() {
        let mut app = test_app();
        app.finish(sample_outcome());
        let backend = TestBackend::new(120, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| draw(f, &mut app)).unwrap();
        let buf = terminal.backend().buffer();

        let size = buf[(1, 5)].style();
        assert_eq!(size.bg, Some(SELECTED_BG));
        assert_eq!(size.fg, Some(SELECTED_FG));

        let pct = buf[(15, 5)].style();
        assert_eq!(pct.bg, Some(SELECTED_BG));
        assert_eq!(pct.fg, Some(SELECTED_DIM));
    }

    #[test]
    fn tui_uses_no_width_ambiguous_glyphs() {
        type Setup = (&'static str, fn(&mut App));
        let setups: &[Setup] = &[
            ("normal", |app| app.finish(sample_outcome())),
            ("filter", |app| {
                app.finish(sample_outcome());
                app.mode = Mode::Filter;
            }),
            ("scanning", |app| app.scanning = true),
            ("help", |app| {
                app.finish(sample_outcome());
                app.mode = Mode::Help;
            }),
            ("delete", |app| {
                app.allow_delete = true;
                app.finish(sample_outcome());
                app.delete_target = Some(delete_target(NodeKind::Dir, true, None));
                app.mode = Mode::ConfirmDelete;
            }),
            ("export", |app| {
                app.finish(sample_outcome());
                app.mode = Mode::ExportForm;
            }),
            ("errors", |app| {
                app.finish(sample_outcome_with_error());
                app.mode = Mode::Errors;
            }),
        ];

        for locale in [crate::locale::Locale::En, crate::locale::Locale::Ja] {
            for (name, setup) in setups {
                for (w, h) in [(40u16, 12u16), (80, 24), (120, 40)] {
                    let mut app = test_app();
                    app.locale = locale;
                    setup(&mut app);
                    let text = render(&mut app, w, h);
                    assert_no_ambiguous_glyphs(&text, &format!("{locale:?}/{name}/{w}x{h}"));
                }
            }
        }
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
        let options = crate::l10n::tui::HelpOptions {
            allow_delete: true,
            allow_recursive_delete: false,
            delete_blocked: false,
            metric_toggle_enabled: true,
            shared_once_enabled: false,
        };
        assert!(
            crate::l10n::tui::help_lines(crate::locale::Locale::Ja, options)
                .iter()
                .any(|l| l.contains("削除"))
        );
    }

    #[test]
    fn help_matches_delete_and_metric_state() {
        let mut app = en_app();
        app.scanning = false;
        app.mode = Mode::Help;
        app.allow_delete = false;
        app.metric = Metric::Logical;
        app.alloc_collected = false;

        let text = render(&mut app, 100, 40);
        assert!(text.contains("--allow-delete"), "{text}");
        assert!(!text.contains("Delete selection"), "{text}");
        assert!(!text.contains("Total kind"), "{text}");
        assert!(text.contains("Allocated size is unavailable"), "{text}");

        app.allow_delete = true;
        app.metric = Metric::Allocated;
        app.alloc_collected = true;
        let text = render(&mut app, 100, 40);
        assert!(text.contains("Delete selection"), "{text}");
        assert!(text.contains("Total kind"), "{text}");
        assert!(text.contains("--allow-recursive-delete"), "{text}");
        assert!(!text.contains("type delete"), "{text}");

        app.allow_recursive_delete = true;
        let text = render(&mut app, 100, 40);
        assert!(text.contains("type delete"), "{text}");
        assert!(text.contains("OS-standard recursive deletion"), "{text}");

        app.delete_blocked_reason = Some(crate::delete::DeleteBlockReason::NetworkRoot);
        let text = render(&mut app, 100, 40);
        assert!(
            text.contains("Deletion is unavailable for this root"),
            "{text}"
        );
        assert!(!text.contains("Files: y"), "{text}");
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
            parent_expected: None,
            bytes: 1024,
            files: 3,
            dirs: 1,
            truncated: true,
            hidden: false,
            blocked_reason: None,
            server_enforced: false,
            recursive: None,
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
    fn delete_dialog_puts_each_sentence_on_its_own_line() {
        for (locale, pairs) in [
            (
                crate::locale::Locale::Ja,
                [
                    ("空のフォルダのみ削除できます。", "中身は削除しません。"),
                    (
                        "ネットワーク共有では読み取り専用属性を確認できない場合があります。",
                        "サーバーの権限に従います。",
                    ),
                ],
            ),
            (
                crate::locale::Locale::En,
                [
                    (
                        "Only empty folders are deleted.",
                        "Contents are not deleted.",
                    ),
                    (
                        "On network shares, read-only attributes may not be observable.",
                        "Server permissions apply.",
                    ),
                ],
            ),
        ] {
            let mut app = en_app();
            app.locale = locale;
            app.allow_delete = true;
            app.mode = Mode::ConfirmDelete;
            let mut target = delete_target(NodeKind::Dir, true, None);
            target.server_enforced = true;
            app.delete_target = Some(target);
            let text = render(&mut app, 80, 24);
            let squash =
                |value: &str| -> String { value.chars().filter(|c| !c.is_whitespace()).collect() };
            let rows: Vec<String> = text.lines().map(&squash).collect();
            for (first, second) in pairs {
                let first = squash(first);
                let second = squash(second);
                let first_row = rows
                    .iter()
                    .position(|row| row.contains(&first))
                    .unwrap_or_else(|| panic!("{first:?} が見つかりません: {text}"));
                let second_row = rows
                    .iter()
                    .position(|row| row.contains(&second))
                    .unwrap_or_else(|| panic!("{second:?} が見つかりません: {text}"));
                assert_ne!(first_row, second_row, "{first:?} / {second:?}\n{text}");
                assert!(!rows[first_row].contains(&second), "{text}");
                assert!(!rows[second_row].contains(&first), "{text}");
            }
        }
    }

    #[test]
    fn delete_dialog_error_breaks_sentences() {
        let mut app = test_app();
        app.allow_delete = true;
        app.mode = Mode::ConfirmDelete;
        let mut target = delete_target(NodeKind::File, false, None);
        target.error = Some("削除は保留中です。\n再走査してください: /tmp/a.bin".to_string());
        app.delete_target = Some(target);
        let text = render(&mut app, 80, 24);
        let squash =
            |value: &str| -> String { value.chars().filter(|c| !c.is_whitespace()).collect() };
        let rows: Vec<String> = text.lines().map(&squash).collect();
        let first = squash("削除は保留中です。");
        let second = squash("再走査してください: /tmp/a.bin");
        let first_row = rows
            .iter()
            .position(|row| row.contains(&first))
            .unwrap_or_else(|| panic!("{first:?} が見つかりません: {text}"));
        let second_row = rows
            .iter()
            .position(|row| row.contains(&second))
            .unwrap_or_else(|| panic!("{second:?} が見つかりません: {text}"));
        assert_ne!(first_row, second_row, "{text}");
        assert!(!rows[first_row].contains(&second), "{text}");
    }

    #[test]
    fn recursive_delete_dialog_shows_risks_and_delete_prompt() {
        let mut app = test_app();
        app.allow_delete = true;
        app.allow_recursive_delete = true;
        app.scanning = false;
        app.mode = Mode::ConfirmDelete;
        let mut target = delete_target(NodeKind::Dir, false, None);
        target.path = std::path::PathBuf::from("/tmp/victim");
        target.input = "delete".to_string();
        target.recursive = Some(crate::recursive_delete::RecursiveDeleteInfo {
            risks: vec![
                RecursiveDeleteRisk::UnixMountCross,
                RecursiveDeleteRisk::PartialDeletion,
                RecursiveDeleteRisk::NoCancel,
            ],
        });
        app.delete_target = Some(target);

        let text = render(&mut app, 100, 40);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("再帰削除"), "{text}");
        assert!(compact.contains("delete"), "{text}");
        assert!(compact.contains("マウント"), "{text}");
        assert!(compact.contains("一部削除"), "{text}");
        assert!(compact.contains("中止"), "{text}");
        assert!(!compact.contains("yesと入力"), "{text}");
    }

    #[test]
    fn delete_dialog_marks_hidden_target() {
        for (locale, needle) in [
            (crate::locale::Locale::Ja, "隠しファイル"),
            (crate::locale::Locale::En, "Hiddenfile,folder"),
        ] {
            let mut app = if locale == crate::locale::Locale::En {
                en_app()
            } else {
                test_app()
            };
            app.allow_delete = true;
            app.scanning = false;
            app.mode = Mode::ConfirmDelete;
            let mut target = delete_target(NodeKind::File, false, None);
            target.hidden = true;
            app.delete_target = Some(target);

            let text = render(&mut app, 100, 30);
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            assert!(compact.contains(needle), "{text}");
        }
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
            parent_expected: None,
            bytes: 1024,
            files: 0,
            dirs: 0,
            truncated: false,
            hidden: false,
            blocked_reason: Some(crate::delete::DeleteBlockReason::NetworkRoot),
            server_enforced: false,
            recursive: None,
            input: String::new(),
            error: None,
        });

        let text = render(&mut app, 100, 30);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("ネットワーク上"), "{text}");
        assert!(compact.contains("削除できません"), "{text}");
        assert!(compact.contains("[Esc]閉じる"), "{text}");
        assert!(!compact.contains("[y]削除"), "{text}");
        assert!(!compact.contains("取り消せません"), "{text}");
    }

    #[test]
    fn delete_dialog_warns_server_enforced_network_delete() {
        for (locale, needle) in [
            (
                crate::locale::Locale::Ja,
                "読み取り専用属性を確認できない場合があります",
            ),
            (
                crate::locale::Locale::En,
                "read-onlyattributesmaynotbeobservable",
            ),
        ] {
            let mut app = if locale == crate::locale::Locale::En {
                en_app()
            } else {
                test_app()
            };
            app.allow_delete = true;
            app.scanning = false;
            app.mode = Mode::ConfirmDelete;
            let mut target = delete_target(NodeKind::File, false, None);
            target.server_enforced = true;
            app.delete_target = Some(target);

            let text = render(&mut app, 100, 30);
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            assert!(compact.contains(needle), "{text}");
            assert!(
                compact.contains("[y]削除") || compact.contains("[y]Delete"),
                "{text}"
            );
        }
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
    fn auto_rescan_shows_non_cancellable_hint() {
        let mut app = test_app();
        app.scanning = true;
        app.post_delete_rescan = true;

        let text = render(&mut app, 120, 20);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();

        assert!(compact.contains("再スキャン中"), "{compact}");
        assert!(compact.contains("中止できません"), "{compact}");
        assert!(!compact.contains("Space:一時停止"), "{compact}");
        assert!(!compact.contains("q:中止"), "{compact}");
    }

    #[test]
    fn footer_uses_compact_movement_and_current_settings() {
        let mut app = en_app();
        app.scanning = false;
        app.message = Some("x".repeat(300));
        let text = render(&mut app, 120, 24);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("[j/k]↑↓"), "{text}");
        assert!(compact.contains("[h/l]←→"), "{text}");
        assert!(compact.contains("[S]Desc"), "{text}");
        assert!(compact.contains("[U]IEC"), "{text}");
        assert!(!text.contains("⌫"), "{text}");

        app.sort_dir = SortDir::Asc;
        app.size_format.toggle_system();
        let text = render(&mut app, 120, 24);
        assert!(text.contains("[S]Asc"), "{text}");
        assert!(text.contains("[U]SI"), "{text}");

        app.sort_dir = SortDir::Desc;
        app.size_format.toggle_system();
        let text = render(&mut app, 80, 24);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("[j/k]↑↓"), "{text}");
        assert!(compact.contains("[h/l]←→"), "{text}");
        assert!(compact.contains("[S]Desc"), "{text}");
        assert!(compact.contains("[U]IEC"), "{text}");

        let mut app = test_app();
        app.scanning = false;
        let text = render(&mut app, 120, 24);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("[j/k]↑↓"), "{text}");
        assert!(compact.contains("[h/l]←→"), "{text}");
        assert!(compact.contains("[S]降順"), "{text}");
        assert!(compact.contains("[U]IEC"), "{text}");
    }

    #[test]
    fn footer_adapts_to_width_without_truncation() {
        for locale in [crate::locale::Locale::Ja, crate::locale::Locale::En] {
            for allow_delete in [false, true] {
                for w in [
                    20usize, 24, 30, 40, 60, 72, 79, 80, 90, 100, 109, 110, 120, 160,
                ] {
                    let mut app = test_app();
                    app.locale = locale;
                    app.scanning = false;
                    app.allow_delete = allow_delete;
                    let hint = footer_hints(&app, w);
                    assert!(
                        hint.width() <= w,
                        "{locale:?}/delete={allow_delete}/{w}: {hint}"
                    );
                    assert!(hint.contains("[q]"), "{locale:?}/{w}: {hint}");
                    assert!(!hint.contains("..."), "{locale:?}/{w}: {hint}");
                }
            }
        }
    }

    #[test]
    fn footer_drops_optional_hints_before_overflowing() {
        let mut app = en_app();
        app.scanning = false;
        app.allow_delete = true;

        let wide = footer_hints(&app, 120);
        assert!(wide.contains("[d]Delete"), "{wide}");
        assert!(wide.contains("[U]IEC"), "{wide}");

        let narrow = footer_hints(&app, 80);
        assert!(narrow.width() <= 80, "{narrow}");
        assert!(narrow.contains("[d]Del"), "{narrow}");
        assert!(!narrow.contains("[u]Unit"), "{narrow}");
    }

    #[test]
    fn footer_filter_clear_hint_only_in_normal_mode() {
        let mut app = test_app();
        app.scanning = false;
        app.finish(sample_outcome());
        app.filter = "sub".into();
        app.rebuild();
        assert!(footer_hints(&app, 100).contains("[q]解除"));

        app.mode = Mode::ConfirmQuit;
        assert!(!footer_hints(&app, 100).contains("[q]解除"));
        assert!(footer_hints(&app, 100).is_empty());
    }

    #[test]
    fn footer_in_error_list_shows_only_list_keys() {
        let mut app = test_app();
        app.scanning = false;
        app.finish(sample_outcome_with_error());
        app.mode = Mode::Errors;
        app.filter = "sub".into();
        app.rebuild();

        let hint = footer_hints(&app, 100);
        assert!(!hint.contains("解除"), "{hint}");
        assert!(!hint.contains("並び順"), "{hint}");
        assert!(!hint.contains("[h/l]"), "{hint}");
        assert!(hint.contains("[j/k]"), "{hint}");
        assert!(hint.contains("[Esc/q]"), "{hint}");
        assert!(hint.contains("閉じる"), "{hint}");
    }

    #[test]
    fn footer_message_wraps_and_caps_lines() {
        let mut app = en_app();
        app.message = Some(format!("{}TAIL", "x".repeat(120)));
        let lines = footer_message_lines(&app, 40, FOOTER_MESSAGE_MAX_LINES);
        assert!(lines.len() > 1, "{lines:?}");
        assert!(lines.last().unwrap().contains("TAIL"), "{lines:?}");

        app.message = Some(format!("{}TAIL", "x".repeat(1000)));
        let lines = footer_message_lines(&app, 40, 4);
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert!(!lines.iter().any(|l| l.contains("TAIL")), "{lines:?}");
        assert!(lines.last().unwrap().ends_with("..."), "{lines:?}");
    }

    #[test]
    fn footer_message_preserves_sentence_breaks_and_sanitizes_controls() {
        let mut app = en_app();
        app.message = Some("First sentence.\nSecond sentence\u{1b}[31m".to_string());
        let lines = footer_message_lines(&app, 80, FOOTER_MESSAGE_MAX_LINES);
        assert_eq!(lines, vec![" First sentence.", " Second sentence?[31m"]);
    }

    #[test]
    fn long_footer_message_keeps_body_visible() {
        let mut app = en_app();
        app.finish(sample_outcome());
        app.message = Some(format!("{}TAIL", "x".repeat(120)));

        let text = render(&mut app, 40, 12);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("TAIL"), "{text}");
        assert!(compact.contains("sub"), "{text}");
    }

    #[test]
    fn filter_mode_shows_prompt_before_input() {
        for (locale, prompt) in [
            (crate::locale::Locale::Ja, "絞り込み:|"),
            (crate::locale::Locale::En, "Filter:|"),
        ] {
            for (w, h) in [(40u16, 12u16), (80, 24)] {
                let mut app = test_app();
                app.locale = locale;
                app.scanning = false;
                app.on_key(crossterm::event::KeyEvent::new(
                    crossterm::event::KeyCode::Char('/'),
                    crossterm::event::KeyModifiers::NONE,
                ));
                assert_eq!(app.mode, Mode::Filter);
                let text = render(&mut app, w, h);
                let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
                assert!(compact.contains(prompt), "{locale:?}/{w}x{h}: {text}");
            }
        }
    }

    #[test]
    fn filter_mode_shows_typed_text_and_keys() {
        let mut app = test_app();
        app.scanning = false;
        app.mode = Mode::Filter;
        app.filter = "abc".into();
        app.filter_cursor = 3;
        let text = render(&mut app, 80, 24);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("絞り込み:abc|"), "{text}");
        assert!(compact.contains("[Enter]適用"), "{text}");
        assert!(compact.contains("[Esc]解除"), "{text}");
        assert!(compact.contains("[BS]削除"), "{text}");
    }

    #[test]
    fn filter_mode_shows_match_count() {
        let mut app = test_app();
        app.scanning = false;
        app.finish(sample_outcome());
        app.on_key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('/'),
            crossterm::event::KeyModifiers::NONE,
        ));
        for c in "sub".chars() {
            app.on_key(crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(c),
                crossterm::event::KeyModifiers::NONE,
            ));
        }
        let text = render(&mut app, 80, 24);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("絞り込み:sub|(1)"), "{text}");
    }

    #[test]
    fn applied_filter_title_shows_clear_hint() {
        let mut app = test_app();
        app.scanning = false;
        app.finish(sample_outcome());
        app.filter = "sub".into();
        app.filter_cursor = 3;
        app.rebuild();
        for (w, h) in [(40u16, 12u16), (80, 24), (100, 30)] {
            let text = render(&mut app, w, h);
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            assert!(compact.contains("[Esc/q]解除"), "{w}x{h}: {text}");
        }
        for (w, h) in [(80u16, 24u16), (100, 30)] {
            let text = render(&mut app, w, h);
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            assert!(compact.contains("[q]解除"), "{w}x{h}: {text}");
        }
        for (w, h) in [(80u16, 24u16), (100, 30)] {
            let text = render(&mut app, w, h);
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            assert!(
                compact.contains("[絞込:sub(1/1)]:[Esc/q]解除"),
                "{w}x{h}: {text}"
            );
        }

        let mut app = en_app();
        app.scanning = false;
        app.finish(sample_outcome());
        app.filter = "sub".into();
        app.rebuild();
        let text = render(&mut app, 100, 30);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("[Filter:sub(1/1)]:[Esc/q]Clear"), "{text}");
        assert!(compact.contains("[q]Clear"), "{text}");

        app.filter = "x".repeat(100);
        app.rebuild();
        let text = render(&mut app, 80, 24);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("[Esc/q]Clear"), "{text}");
    }

    #[test]
    fn filter_mode_shows_cursor_in_the_middle() {
        let mut app = test_app();
        app.scanning = false;
        app.mode = Mode::Filter;
        app.filter = "abc".into();
        app.filter_cursor = 1;
        let text = render(&mut app, 80, 24);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(compact.contains("絞り込み:a|bc"), "{text}");
    }

    #[test]
    fn filter_window_keeps_cursor_visible() {
        let (before, cursor, after) = filter_window("abc", 1, 10);
        assert_eq!(
            (before.as_str(), cursor.as_str(), after.as_str()),
            ("a", "|", "bc")
        );

        let (before, cursor, after) = filter_window("abcdefghij", 10, 6);
        assert_eq!(
            (before.as_str(), cursor.as_str(), after.as_str()),
            ("fghij", "|", "")
        );
        assert!(before.width() + 1 + after.width() <= 6);

        let (before, cursor, after) = filter_window("abcdefghij", 0, 6);
        assert!(before.is_empty());
        assert_eq!(cursor, "|");
        assert_eq!(after, "abcde");
        assert!(before.width() + 1 + after.width() <= 6);

        let (before, cursor, after) = filter_window("あいうえお", "あ".len(), 5);
        assert_eq!(
            (before.as_str(), cursor.as_str(), after.as_str()),
            ("あ", "|", "い")
        );
        assert!(before.width() + 1 + after.width() <= 5);

        assert_eq!(
            filter_window("", 0, 5),
            (String::new(), "|".to_string(), String::new())
        );
        assert_eq!(
            filter_window("abc", 1, 0),
            (String::new(), String::new(), String::new())
        );
    }

    #[test]
    fn count_column_is_aligned_regardless_of_name_width() {
        use crate::scan::node::{Node, Tree};
        let mut tree = Tree::with_root(OsStr::new("root"), 0);
        let short = tree
            .push_child_capped(0, OsStr::new("a"), Node::dir(0, 1, 0), 100)
            .unwrap();
        tree.push_child_capped(short, OsStr::new("x"), Node::file(short, 2, 10, 10, 0), 100)
            .unwrap();
        let long = tree
            .push_child_capped(
                0,
                OsStr::new("a-very-long-directory-name"),
                Node::dir(0, 1, 0),
                100,
            )
            .unwrap();
        tree.push_child_capped(long, OsStr::new("y"), Node::file(long, 2, 20, 20, 0), 100)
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

        let mut tree = Tree::with_root(OsStr::new("/tmp"), 0);
        let big = tree
            .push_child_capped(0, OsStr::new("big"), Node::dir(0, 1, 0), 100)
            .unwrap();
        tree.push_child_capped(big, OsStr::new("x"), Node::file(big, 2, 300, 300, 0), 100)
            .unwrap();
        let small = tree
            .push_child_capped(0, OsStr::new("small"), Node::dir(0, 1, 0), 100)
            .unwrap();
        tree.push_child_capped(small, OsStr::new("y"), Node::file(small, 2, 10, 10, 0), 100)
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
        assert!(compact.contains("サイズv"));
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

        let mut tree = Tree::with_root(OsStr::new("/tmp"), 1_704_067_200);
        tree.push_child_capped(
            0,
            OsStr::new("a.txt"),
            Node::file(0, 1, 10, 10, 1_704_067_200),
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

        let mut tree = Tree::with_root(OsStr::new("/tmp"), 0);
        tree.push_child_capped(0, OsStr::new("a"), Node::file(0, 1, 1, 1, 0), 100)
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
        assert!(compact.contains('-'), "{text}");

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
    fn export_form_wraps_error_message() {
        let mut app = test_app();
        app.finish(sample_outcome());
        app.mode = Mode::ExportForm;
        app.export_error =
            Some("出力に失敗しました: 保存先を確認してから、もう一度実行してください".to_string());
        let text = render(&mut app, 60, 24);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        // 折り返しで行をまたぐため、文全体ではなく行内に収まる両端の断片で
        // 末尾まで描画されていることを確認する。
        assert!(compact.contains("出力に失敗しました"), "{text}");
        assert!(compact.contains("保存先を確認"), "{text}");
        assert!(
            compact.contains("ください"),
            "エラーが末尾で省略されました: {text}"
        );
    }

    #[test]
    fn export_form_fits_narrow_widths() {
        let mut app = test_app();
        app.finish(sample_outcome());
        app.mode = Mode::ExportForm;

        for (w, h) in [(72u16, 24u16), (60, 24), (40, 12), (30, 12), (24, 12)] {
            let text = render(&mut app, w, h);
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            for needle in ["形式", "件数", "深さ", "保存先", "Tab", "Enter", "Esc"] {
                assert!(compact.contains(needle), "{w}x{h}: {needle}\n{text}");
            }
        }
    }

    #[test]
    fn confirm_quit_fits_narrow_widths() {
        let mut app = test_app();
        app.mode = Mode::ConfirmQuit;

        for (w, h) in [(62u16, 10u16), (40, 10), (30, 8), (24, 8), (20, 8)] {
            let text = render(&mut app, w, h);
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            for needle in ["中止", "[y]", "[n/Esc]", "キャンセル"] {
                assert!(compact.contains(needle), "{w}x{h}: {needle}\n{text}");
            }
            // 狭い幅では本文が折り返されるため、全文は 1 行に収まる幅で確認する。
            if w >= 30 {
                assert!(compact.contains("終了しますか"), "{w}x{h}\n{text}");
            }
        }
    }

    #[test]
    fn export_selection_covers_all_formats() {
        let exts: Vec<&str> = EXPORT_FORMATS.iter().map(|f| f.extension()).collect();
        assert_eq!(exts, vec!["json", "md", "html", "csv", "txt", "txt", "txt"]);
    }
}
