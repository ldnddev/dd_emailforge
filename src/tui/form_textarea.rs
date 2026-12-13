//! FormEdit textarea layout helpers.
use ratatui::Frame;
use ratatui::style::{Color, Style};
use ratatui::widgets::Paragraph;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use super::Rect;
use super::editform;

pub(super) const TEXTAREA_MAX_DISPLAY_ROWS: u16 = 12;

pub(super) fn focused_field_virtual_rows(state: &editform::EditFormState) -> (u16, u16) {
    let mut y: u16 = 0;
    for (idx, field) in state.form.fields.iter().enumerate() {
        if !state.field_visible(field) {
            continue;
        }
        let content_rows: u16 = match &field.kind {
            editform::FieldKind::Textarea { rows, .. } => textarea_display_rows(
                state.get(field.id),
                (*rows).max(1),
                None,
                TEXTAREA_MAX_DISPLAY_ROWS,
            ),
            editform::FieldKind::SubForm { .. } => {
                let items_len = state.sub_state.get(field.id).map(|v| v.len()).unwrap_or(0);
                (1 + items_len.max(1)) as u16
            }
            _ => 1,
        };
        let box_height = content_rows.saturating_add(2);
        let entry_height = 1u16.saturating_add(box_height).saturating_add(1);
        if idx == state.focused_field {
            return (y, y.saturating_add(1).saturating_add(box_height));
        }
        y = y.saturating_add(entry_height);
    }
    (0, 0)
}

pub(super) fn textarea_display_rows(
    value: &str,
    base_rows: u16,
    wrap_width: Option<u16>,
    max_rows: u16,
) -> u16 {
    let content_rows = textarea_visual_line_count(value, wrap_width).min(u16::MAX as usize) as u16;
    base_rows.max(content_rows.max(1)).min(max_rows.max(1))
}

pub(super) fn textarea_max_rows_for_window(content_height: u16) -> u16 {
    content_height
        .saturating_sub(3)
        .max(1)
        .min(TEXTAREA_MAX_DISPLAY_ROWS)
}

pub(super) fn textarea_visual_line_count(value: &str, wrap_width: Option<u16>) -> usize {
    visual_lines(value, wrap_width).len().max(1)
}

/// One on-screen row after wrapping at `wrap_width` columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct VisualLine {
    pub start: usize,
    pub len: usize,
}

pub(super) fn visual_lines(value: &str, wrap_width: Option<u16>) -> Vec<VisualLine> {
    let width = wrap_width.map(|w| w.max(1) as usize);
    if value.is_empty() {
        return vec![VisualLine { start: 0, len: 0 }];
    }
    let mut lines = Vec::new();
    let mut row_start = 0;
    let mut row_cols = 0usize;
    for (byte, cluster) in value.grapheme_indices(true) {
        if cluster == "\n" {
            lines.push(VisualLine {
                start: row_start,
                len: byte - row_start,
            });
            row_start = byte + cluster.len();
            row_cols = 0;
            continue;
        }
        let cols = grapheme_cols(cluster);
        if let Some(limit) = width {
            if row_cols > 0 && row_cols + cols > limit {
                lines.push(VisualLine {
                    start: row_start,
                    len: byte - row_start,
                });
                row_start = byte;
                row_cols = 0;
            }
        }
        row_cols += cols;
    }
    lines.push(VisualLine {
        start: row_start,
        len: value.len() - row_start,
    });
    if lines.is_empty() {
        lines.push(VisualLine { start: 0, len: 0 });
    }
    lines
}

fn grapheme_cols(cluster: &str) -> usize {
    if cluster == "\n" {
        0
    } else {
        UnicodeWidthStr::width(cluster)
    }
}

/// Byte offset of the grapheme that contains `cursor`, or `value.len()`.
pub(super) fn snap(value: &str, cursor: usize) -> usize {
    if cursor >= value.len() {
        return value.len();
    }
    for (index, cluster) in value.grapheme_indices(true) {
        if cursor < index + cluster.len() {
            return index;
        }
    }
    value.len()
}

pub(super) fn text_end(value: &str) -> usize {
    value.len()
}

pub(super) fn move_left(value: &str, cursor: usize) -> usize {
    let cursor = snap(value, cursor);
    let mut previous = 0;
    for (index, _) in value.grapheme_indices(true) {
        if index >= cursor {
            break;
        }
        previous = index;
    }
    previous
}

pub(super) fn move_right(value: &str, cursor: usize) -> usize {
    let cursor = snap(value, cursor);
    value
        .grapheme_indices(true)
        .map(|(index, _)| index)
        .find(|index| *index > cursor)
        .unwrap_or(value.len())
}

fn visual_row_for_cursor(lines: &[VisualLine], cursor_pos: usize) -> usize {
    lines
        .iter()
        .rposition(|line| line.start <= cursor_pos)
        .unwrap_or(0)
}

/// Wrap width and whether a scrollbar column is reserved for `rect`.
pub(super) fn textarea_wrap_for_rect(value: &str, rect: Rect) -> (u16, bool) {
    let visible = rect.height.max(1) as usize;
    let full = rect.width.max(1);
    let needs_scroll = visual_lines(value, Some(full)).len() > visible && rect.width > 1;
    if needs_scroll {
        (full.saturating_sub(1).max(1), true)
    } else {
        (full, false)
    }
}

pub(super) fn render_textarea_display_window(
    value: &str,
    cursor_pos: usize,
    focused: bool,
    visible_rows: usize,
    wrap_width: Option<u16>,
) -> (String, usize, usize) {
    let visible_rows = visible_rows.max(1);
    let lines = visual_lines(value, wrap_width);
    let cursor_row = visual_row_for_cursor(&lines, cursor_pos).min(lines.len().saturating_sub(1));
    let start = if focused {
        cursor_row.saturating_sub(visible_rows.saturating_sub(1))
    } else {
        0
    };
    let end = (start + visible_rows).min(lines.len());
    let mut display = Vec::with_capacity(visible_rows);
    for line in lines.iter().take(end).skip(start) {
        let from = line.start.min(value.len());
        let to = line.start.saturating_add(line.len).min(value.len());
        display.push(value[from..to].to_string());
    }
    while display.len() < visible_rows {
        display.push(String::new());
    }
    (display.join("\n"), start, lines.len())
}

pub(super) fn render_textarea_scrollbar(
    frame: &mut Frame,
    area: Rect,
    first_visible_row: usize,
    visible_rows: usize,
    total_rows: usize,
    scrollbar_color: Color,
    background: Color,
) {
    if area.height == 0 || total_rows <= visible_rows {
        return;
    }
    for y in 0..area.height {
        frame.render_widget(
            Paragraph::new(" ").style(Style::default().bg(background)),
            Rect {
                x: area.x,
                y: area.y + y,
                width: 1,
                height: 1,
            },
        );
    }
    let track_height = area.height as usize;
    let thumb_height = ((visible_rows.max(1) * track_height) / total_rows.max(1))
        .max(1)
        .min(track_height);
    let max_scroll = total_rows.saturating_sub(visible_rows.max(1));
    let travel = track_height.saturating_sub(thumb_height);
    let thumb_top = if max_scroll == 0 {
        0
    } else {
        (first_visible_row.min(max_scroll) * travel) / max_scroll
    };
    for y in thumb_top..thumb_top + thumb_height {
        frame.render_widget(
            Paragraph::new("█").style(Style::default().fg(scrollbar_color).bg(background)),
            Rect {
                x: area.x,
                y: area.y + y as u16,
                width: 1,
                height: 1,
            },
        );
    }
}

pub(super) fn textarea_cursor_row(
    value: &str,
    cursor_pos: usize,
    wrap_width: Option<u16>,
) -> usize {
    let lines = visual_lines(value, wrap_width);
    visual_row_for_cursor(&lines, cursor_pos).min(lines.len().saturating_sub(1))
}

pub(super) fn textarea_cursor_col(
    value: &str,
    cursor_pos: usize,
    wrap_width: Option<u16>,
) -> usize {
    let lines = visual_lines(value, wrap_width);
    let row = visual_row_for_cursor(&lines, cursor_pos).min(lines.len().saturating_sub(1));
    cells_until(value, lines[row], cursor_pos)
}

pub(super) fn textarea_move_cursor_vertical(
    value: &str,
    cursor_pos: usize,
    row_delta: isize,
    wrap_width: Option<u16>,
) -> usize {
    let lines = visual_lines(value, wrap_width);
    let row = visual_row_for_cursor(&lines, cursor_pos).min(lines.len().saturating_sub(1));
    let col = cells_until(value, lines[row], cursor_pos);
    let target_row = row
        .saturating_add_signed(row_delta)
        .min(lines.len().saturating_sub(1));
    byte_at_cell(value, lines[target_row], col)
}

pub(super) fn textarea_home(value: &str, cursor_pos: usize, wrap_width: Option<u16>) -> usize {
    let lines = visual_lines(value, wrap_width);
    let row = visual_row_for_cursor(&lines, cursor_pos);
    lines[row].start
}

pub(super) fn textarea_end(value: &str, cursor_pos: usize, wrap_width: Option<u16>) -> usize {
    let lines = visual_lines(value, wrap_width);
    let row = visual_row_for_cursor(&lines, cursor_pos);
    let line = lines[row];
    if line.len == 0 {
        return line.start;
    }
    let soft = row + 1 < lines.len() && lines[row + 1].start == line.start + line.len;
    if !soft {
        return line.start + line.len;
    }
    let text = &value[line.start..line.start + line.len];
    let mut last = line.start;
    for (index, _) in text.grapheme_indices(true) {
        last = line.start + index;
    }
    last
}

/// Map a click in the visible text rect to a byte cursor on a grapheme boundary.
pub(super) fn textarea_cursor_from_click(
    value: &str,
    wrap_width: Option<u16>,
    first_visible_row: usize,
    local_x: u16,
    local_y: u16,
) -> usize {
    let lines = visual_lines(value, wrap_width);
    let row = first_visible_row
        .saturating_add(local_y as usize)
        .min(lines.len().saturating_sub(1));
    byte_at_cell(value, lines[row], local_x as usize)
}

fn cells_until(value: &str, line: VisualLine, cursor: usize) -> usize {
    let end = snap(value, cursor).clamp(line.start, line.start + line.len);
    grapheme_cols(&value[line.start..end])
}

fn byte_at_cell(value: &str, line: VisualLine, cell: usize) -> usize {
    let start = line.start.min(value.len());
    let end = line.start.saturating_add(line.len).min(value.len());
    let mut col = 0usize;
    for (index, cluster) in value[start..end].grapheme_indices(true) {
        let width = grapheme_cols(cluster);
        if width == 0 {
            continue;
        }
        if cell < col + width {
            return start + index;
        }
        col += width;
    }
    end
}

#[derive(Clone, Copy, Debug)]
pub(super) struct LineHit {
    pub rect: Rect,
    pub field_idx: usize,
    pub scroll_cells: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LineWindow {
    pub text: String,
    pub caret_col: usize,
    pub scroll_cells: usize,
}

/// Visible slice of a single-line field. The caret column stays inside `width`.
pub(super) fn single_line_window(value: &str, cursor: usize, width: usize) -> LineWindow {
    if width == 0 {
        return LineWindow {
            text: String::new(),
            caret_col: 0,
            scroll_cells: 0,
        };
    }
    let cursor = snap(value, cursor);
    let mut parts = Vec::new();
    let mut cells = 0usize;
    for (index, cluster) in value.grapheme_indices(true) {
        let cols = grapheme_cols(cluster);
        parts.push((index, cells, cols));
        cells += cols;
    }
    let caret_cells = parts
        .iter()
        .find(|(index, _, _)| *index == cursor)
        .map(|(_, before, _)| *before)
        .unwrap_or(cells);
    let target = caret_cells.saturating_sub(width.saturating_sub(1));
    let mut scroll = 0usize;
    for (_, before, _) in &parts {
        if *before <= target {
            scroll = *before;
        } else {
            break;
        }
    }
    let mut text = String::new();
    for (index, before, _) in &parts {
        if *before < scroll || *before >= scroll + width {
            continue;
        }
        if let Some(cluster) = value[*index..].graphemes(true).next() {
            text.push_str(cluster);
        }
    }
    LineWindow {
        text,
        caret_col: caret_cells - scroll,
        scroll_cells: scroll,
    }
}

pub(super) fn single_line_cursor_from_click(
    value: &str,
    scroll_cells: usize,
    local_x: u16,
) -> usize {
    byte_at_cell(
        value,
        VisualLine {
            start: 0,
            len: value.len(),
        },
        scroll_cells + local_x as usize,
    )
}

/// Grapheme under the caret, or a space when the caret is past the end.
pub(super) fn caret_paint(value: &str, cursor: usize) -> (String, usize) {
    let cursor = snap(value, cursor);
    let cluster = if cursor >= value.len() {
        " "
    } else {
        value[cursor..]
            .graphemes(true)
            .next()
            .filter(|cluster| *cluster != "\n" && !cluster.is_empty())
            .unwrap_or(" ")
    };
    let width = grapheme_cols(cluster).max(1);
    (cluster.to_string(), width)
}

#[derive(Clone, Copy, Debug)]
pub(super) struct TextareaHit {
    pub rect: Rect,
    pub field_idx: usize,
    pub first_visible_row: usize,
    pub wrap_width: u16,
}

pub(super) fn auto_scroll_for_focus(state: &editform::EditFormState, current_scroll: u16) -> u16 {
    const ESTIMATED_VISIBLE: u16 = 16;
    let (top, bottom) = focused_field_virtual_rows(state);
    if top < current_scroll {
        top
    } else if bottom > current_scroll.saturating_add(ESTIMATED_VISIBLE) {
        bottom.saturating_sub(ESTIMATED_VISIBLE)
    } else {
        current_scroll
    }
}

pub(super) fn insert_char(value: &str, cursor_pos: usize, ch: char) -> (String, usize) {
    let pos = snap(value, cursor_pos);
    let mut out = String::with_capacity(value.len() + ch.len_utf8());
    out.push_str(&value[..pos]);
    out.push(ch);
    out.push_str(&value[pos..]);
    (out, pos + ch.len_utf8())
}

pub(super) fn insert_str(value: &str, cursor_pos: usize, insert: &str) -> (String, usize) {
    let pos = snap(value, cursor_pos);
    let mut out = String::with_capacity(value.len() + insert.len());
    out.push_str(&value[..pos]);
    out.push_str(insert);
    out.push_str(&value[pos..]);
    (out, pos + insert.len())
}

pub(super) fn sanitize_paste(text: &str, keep_newlines: bool) -> String {
    let t = text.replace('\r', "");
    if keep_newlines {
        t
    } else {
        t.lines().next().unwrap_or("").to_string()
    }
}

pub(super) fn delete_char_before(value: &str, cursor_pos: usize) -> (String, usize) {
    let cursor = snap(value, cursor_pos);
    if cursor == 0 {
        return (value.to_string(), 0);
    }
    let previous = move_left(value, cursor);
    let mut out = String::with_capacity(value.len());
    out.push_str(&value[..previous]);
    out.push_str(&value[cursor..]);
    (out, previous)
}

pub(super) fn delete_char_after(value: &str, cursor_pos: usize) -> (String, usize) {
    let cursor = snap(value, cursor_pos);
    let next = move_right(value, cursor);
    if next == cursor {
        return (value.to_string(), cursor);
    }
    let mut out = String::with_capacity(value.len());
    out.push_str(&value[..cursor]);
    out.push_str(&value[next..]);
    (out, cursor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_str_and_sanitize_paste() {
        let (s, pos) = insert_str("ab", 1, "XY");
        assert_eq!(s, "aXYb");
        assert_eq!(pos, 3);
        assert_eq!(sanitize_paste("one\ntwo", false), "one");
        assert_eq!(sanitize_paste("one\r\ntwo", true), "one\ntwo");
    }

    #[test]
    fn wrap_splits_long_line() {
        let lines = visual_lines("abcdefghij", Some(4));
        assert_eq!(
            lines,
            vec![
                VisualLine { start: 0, len: 4 },
                VisualLine { start: 4, len: 4 },
                VisualLine { start: 8, len: 2 },
            ]
        );
        assert_eq!(visual_lines("abcd", Some(4)).len(), 1);
        assert_eq!(visual_lines("ab\ncd", Some(4)).len(), 2);
        assert_eq!(visual_lines("ab\n", None).len(), 2);
    }

    #[test]
    fn home_end_logical_line() {
        let v = "hello\nworld";
        assert_eq!(textarea_home(v, 8, None), 6);
        assert_eq!(textarea_end(v, 8, None), 11);
        assert_eq!(textarea_home(v, 2, None), 0);
        assert_eq!(textarea_end(v, 2, None), 5);
    }

    #[test]
    fn home_end_wrapped_line() {
        let v = "abcdefghij";
        assert_eq!(textarea_home(v, 5, Some(4)), 4);
        assert_eq!(textarea_end(v, 5, Some(4)), 7);
        assert_eq!(textarea_home(v, 9, Some(4)), 8);
        assert_eq!(textarea_end(v, 9, Some(4)), 10);
    }

    #[test]
    fn click_sets_cursor() {
        let v = "abcdefghij";
        assert_eq!(textarea_cursor_from_click(v, Some(4), 0, 2, 0), 2);
        assert_eq!(textarea_cursor_from_click(v, Some(4), 0, 1, 1), 5);
        assert_eq!(textarea_cursor_from_click(v, Some(4), 0, 9, 2), 10);
    }

    #[test]
    fn vertical_move_follows_wrap() {
        let v = "abcdefghij";
        assert_eq!(textarea_move_cursor_vertical(v, 1, 1, Some(4)), 5);
        assert_eq!(textarea_move_cursor_vertical(v, 5, -1, Some(4)), 1);
        assert_eq!(textarea_move_cursor_vertical("a\nb\nc", 0, 1, None), 2);
    }

    #[test]
    fn display_window_wraps() {
        let (display, first, total) =
            render_textarea_display_window("abcdefghij", 0, true, 2, Some(4));
        assert_eq!(total, 3);
        assert_eq!(first, 0);
        assert_eq!(display, "abcd\nefgh");
    }

    #[test]
    fn wide_letters_wrap_and_click_by_cells() {
        let value = "東京東京";
        let lines = visual_lines(value, Some(4));
        assert_eq!(lines.len(), 2);
        assert_eq!(
            &value[lines[0].start..lines[0].start + lines[0].len],
            "東京"
        );
        assert_eq!(textarea_cursor_col(value, "東".len(), None), 2);
        assert_eq!(textarea_cursor_from_click(value, None, 0, 1, 0), 0);
        assert_eq!(textarea_cursor_from_click(value, None, 0, 2, 0), "東".len());
    }

    #[test]
    fn backspace_removes_one_grapheme() {
        let emoji = "👩🏽‍💻";
        let value = format!("東京{emoji}e\u{0301}");
        assert_eq!(value.graphemes(true).count(), 4);
        let (without_accent, cursor) = delete_char_before(&value, value.len());
        assert_eq!(without_accent, format!("東京{emoji}"));
        assert_eq!(cursor, without_accent.len());
        let before_emoji = move_left(&without_accent, without_accent.len());
        assert_eq!(&without_accent[before_emoji..], emoji);
        let (without_emoji, _) = delete_char_before(&without_accent, without_accent.len());
        assert_eq!(without_emoji, "東京");
    }

    #[test]
    fn long_line_scrolls_the_caret_into_view() {
        let url = format!("https://example.com/{}?utm=END99", "a".repeat(180));
        assert!(url.len() >= 200);
        let window = single_line_window(&url, url.len(), 40);
        assert!(window.caret_col < 40);
        assert!(window.text.ends_with("END99"));
        assert!(!window.text.contains("https://"));
        assert_eq!(
            single_line_window(&url, 0, 40).text.starts_with("https://"),
            true
        );
    }
}
