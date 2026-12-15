use ratatui::prelude::*;

pub const HOST_NAVIGATION: [(&str, &str); 3] =
    [("Tab", "Next"), ("Shift+Tab", "Previous"), ("Enter", "SSH")];

pub fn key_hint(key: &str) -> Span<'static> {
    Span::styled(format!("[{key}]"), Style::default().fg(Color::Cyan).bold())
}

pub fn shortcut(key: &str, action: &'static str) -> Line<'static> {
    Line::from(vec![key_hint(key), Span::raw(" "), Span::raw(action)])
}

pub fn process_shortcuts() -> Line<'static> {
    Line::from(vec![
        key_hint("↑"),
        Span::raw(" "),
        key_hint("↓"),
        Span::raw(" "),
        key_hint("k"),
        Span::raw(" "),
        key_hint("j"),
        Span::raw(" Scroll"),
    ])
}

pub fn shortcut_rows(
    groups: impl IntoIterator<Item = Line<'static>>,
    width: u16,
) -> Vec<Line<'static>> {
    let mut rows = Vec::new();
    let mut row = Line::default();
    for group in groups {
        if !row.spans.is_empty() && row.width() + 2 + group.width() > usize::from(width) {
            rows.push(std::mem::take(&mut row));
        }
        if !row.spans.is_empty() {
            row.spans.push(Span::raw("  "));
        }
        row.spans.extend(group.spans);
    }
    if !row.spans.is_empty() {
        rows.push(row);
    }
    rows
}
