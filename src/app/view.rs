use ratatui::{prelude::*, widgets::Paragraph};

use crate::{
    app::DisplayMode,
    tui::{
        host_details::HostDetails,
        host_overview::HostOverviewList,
        shortcuts::{HOST_NAVIGATION, process_shortcuts, shortcut, shortcut_rows},
        top_processes::TopProcesses,
    },
};

use super::App;

impl App {
    pub(super) fn main_areas(area: Rect, display_mode: DisplayMode) -> (Rect, Rect) {
        let constraints = match display_mode {
            DisplayMode::Standard => [Constraint::Percentage(40), Constraint::Percentage(60)],
            DisplayMode::Compact => [Constraint::Length(22), Constraint::Min(0)],
        };
        let main_layout = Layout::horizontal(constraints).split(area);
        (main_layout[0], main_layout[1])
    }

    pub(super) fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let (_, details_column) = Self::main_areas(area, self.display_mode);
        let mut shortcuts = Vec::new();
        if self.hosts.get(self.focused_host).is_some() {
            shortcuts.extend(HOST_NAVIGATION.map(|(key, action)| shortcut(key, action)));
            if TopProcesses::shortcut_title(details_column.width).is_none() {
                shortcuts.push(process_shortcuts());
            }
        }
        shortcuts.push(shortcut(
            "m",
            match self.display_mode {
                DisplayMode::Standard => "Compact",
                DisplayMode::Compact => "Standard",
            },
        ));
        shortcuts.push(shortcut("q", "Quit"));
        let footer = shortcut_rows(shortcuts, area.width);
        let sections =
            Layout::vertical([Constraint::Min(1), Constraint::Length(footer.len() as u16)])
                .split(area);

        self.screen_area = sections[0];
        self.ensure_focused_host_visible();
        let (hosts_area, details_area) = Self::main_areas(self.screen_area, self.display_mode);
        frame.render_widget(self.host_list(), hosts_area);

        if let Some(host) = self.hosts.get(self.focused_host) {
            frame.render_widget(HostDetails::new(host, self.focused_stat), details_area);
        }
        frame.render_widget(Paragraph::new(footer), sections[1]);
    }

    fn host_list(&self) -> HostOverviewList<'_> {
        HostOverviewList::new(
            &self.hosts,
            self.focused_host,
            self.host_scroll,
            self.display_mode,
        )
    }
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::app::HostState;

    #[test]
    fn renders_each_shortcut_in_place_or_in_the_footer() {
        for (width, mode, inline_processes) in [
            (200, DisplayMode::Standard, true),
            (80, DisplayMode::Compact, true),
            (50, DisplayMode::Standard, true),
            (40, DisplayMode::Standard, false),
        ] {
            let height = 28;
            let mut app = App {
                hosts: vec![HostState {
                    name: "host".to_owned(),
                    ..Default::default()
                }],
                display_mode: mode,
                ..Default::default()
            };
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| app.draw(frame)).unwrap();
            let buffer = terminal.backend().buffer();

            let row = |y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            };
            let content = (0..app.screen_area.bottom())
                .map(row)
                .collect::<Vec<_>>()
                .join("\n");
            let footer = (app.screen_area.bottom()..height)
                .map(row)
                .collect::<Vec<_>>()
                .join("\n");
            let (_, details_area) = App::main_areas(app.screen_area, mode);
            let (_, process_area) = HostDetails::areas(details_area);
            let process_top = row(process_area.top());
            let process_bottom = row(process_area.bottom() - 1);

            assert!(process_top.contains("Top Processes"));
            assert!(!process_bottom.contains("Top Processes"));
            for key in ["[1]", "[2]", "[3]", "[4]"] {
                assert!(content.contains(key));
            }
            for key in ["[Tab]", "[Shift+Tab]", "[Enter]"] {
                assert!(!content.contains(key));
                assert!(footer.contains(key));
            }
            for key in ["[↑]", "[↓]", "[j]", "[k]"] {
                assert!(!process_top.contains(key));
                assert_eq!(process_bottom.contains(key), inline_processes);
                assert_eq!(content.contains(key), inline_processes);
                assert_eq!(footer.contains(key), !inline_processes);
            }
            assert!(footer.contains("[m]"));
            assert!(footer.contains("[q]"));
        }
    }
}
