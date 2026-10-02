use ratatui::prelude::*;

use crate::{
    app::DisplayMode,
    tui::{host_details::HostDetails, host_overview::HostOverviewList},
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
        self.screen_area = frame.area();
        let (hosts_area, details_area) = Self::main_areas(self.screen_area, self.display_mode);

        frame.render_widget(
            HostOverviewList::new(
                &self.hosts,
                self.focused_host,
                self.host_scroll,
                self.display_mode,
            ),
            hosts_area,
        );

        if let Some(host) = self.hosts.get(self.focused_host) {
            frame.render_widget(HostDetails::new(host), details_area);
        }
    }
}
