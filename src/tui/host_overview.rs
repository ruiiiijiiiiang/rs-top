use ratatui::{
    prelude::*,
    style::palette::tailwind,
    widgets::{Block, BorderType, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState},
};

use crate::{
    app::{ConnectionStatus, DisplayMode, HostState},
    tui::metric_gauge::MetricGauge,
    util::{format_load_avg, format_rate, get_palette},
};

pub struct HostOverview<'a> {
    pub host: &'a HostState,
    pub focused: bool,
    pub display_mode: DisplayMode,
}

pub struct HostOverviewList<'a> {
    pub hosts: &'a [HostState],
    pub focused_host: usize,
    pub host_scroll: usize,
    pub display_mode: DisplayMode,
}

impl<'a> HostOverview<'a> {
    pub fn new(host: &'a HostState, focused: bool, display_mode: DisplayMode) -> Self {
        Self {
            host,
            focused,
            display_mode,
        }
    }

    fn title(&self) -> String {
        let host = self.host;
        let status = match host.connection_status {
            ConnectionStatus::Connecting => "Connecting",
            ConnectionStatus::Connected => "Connected",
            ConnectionStatus::Failed => "Failed",
        };
        match self.display_mode {
            DisplayMode::Standard => format!(" {} ({status}) ", host.name),
            DisplayMode::Compact => format!(" {} ", host.name),
        }
    }
}

impl<'a> HostOverviewList<'a> {
    pub fn new(
        hosts: &'a [HostState],
        focused_host: usize,
        host_scroll: usize,
        display_mode: DisplayMode,
    ) -> Self {
        Self {
            hosts,
            focused_host,
            host_scroll,
            display_mode,
        }
    }

    pub fn item_height(&self) -> u16 {
        match self.display_mode {
            DisplayMode::Standard => 9,
            DisplayMode::Compact => 3,
        }
    }

    // Scroll to show the focused card in full whenever the pane can fit one.
    pub fn visible_count(&self, area: Rect) -> usize {
        (area.height as usize / self.item_height() as usize).max(1)
    }

    pub fn max_scroll(&self, area: Rect) -> usize {
        self.hosts.len().saturating_sub(self.visible_count(area))
    }

    pub fn visible_start_for_area(&self, area: Rect) -> usize {
        self.host_scroll.min(self.max_scroll(area))
    }

    fn list_area(&self, area: Rect, visible_count: usize) -> Rect {
        if self.hosts.len() > visible_count {
            Layout::horizontal([Constraint::Min(0), Constraint::Length(1)]).split(area)[0]
        } else {
            area
        }
    }

    pub fn host_at(&self, area: Rect, position: Position) -> Option<usize> {
        let visible_count = self.visible_count(area);
        if !self.list_area(area, visible_count).contains(position) {
            return None;
        }

        let slot = (position.y - area.y) as usize / self.item_height() as usize;
        let host_idx = self.visible_start_for_area(area) + slot;
        self.hosts.get(host_idx).map(|_| host_idx)
    }
}

impl<'a> Widget for HostOverview<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let host = self.host;
        let color = match host.connection_status {
            ConnectionStatus::Connecting => tailwind::YELLOW,
            ConnectionStatus::Connected => tailwind::GREEN,
            ConnectionStatus::Failed => tailwind::RED,
        };

        let block = Block::bordered()
            .title(self.title())
            .border_type(BorderType::Rounded)
            .border_style(if self.focused {
                Style::default().fg(color.c800).on_white().bold().italic()
            } else {
                Style::default().fg(color.c500)
            });

        let inner_rect = block.inner(area);
        block.render(area, buf);

        match self.display_mode {
            DisplayMode::Standard => {
                let inner_layout = Layout::vertical([
                    Constraint::Length(1),
                    Constraint::Length(1),
                    Constraint::Length(1),
                    Constraint::Length(1),
                    Constraint::Length(1),
                    Constraint::Length(1),
                    Constraint::Length(1),
                ])
                .split(inner_rect);

                let host_info = if let Some(stats) = &host.stats {
                    format!(
                        "IP: {} | Uptime: {} | Load: {}",
                        stats.ip_address,
                        stats.uptime,
                        format_load_avg(stats.load_avg)
                    )
                } else {
                    "".to_string()
                };

                Paragraph::new(host_info).render(inner_layout[0], buf);

                let (read, write) = host.disk_io_rates.map_or_else(
                    || ("—".to_owned(), "—".to_owned()),
                    |rates| {
                        (
                            format_rate(rates.read_bytes_per_sec),
                            format_rate(rates.write_bytes_per_sec),
                        )
                    },
                );
                let disk_io = format!("Disk I/O  Read: {read} | Write: {write}");
                let disk_io = if disk_io.chars().count() <= usize::from(inner_layout[5].width) {
                    disk_io
                } else {
                    format!("Disk I/O R {read} W {write}")
                };
                Paragraph::new(disk_io).render(inner_layout[5], buf);

                if host.session.is_some() {
                    let cpu_usage = host.cpu_usage.last().copied().unwrap_or(0.0);
                    MetricGauge::new("CPU", cpu_usage).render(inner_layout[1], buf);

                    let mem_used = host.mem_used.last().copied().unwrap_or(0);
                    let mem_usage = if host.mem_total > 0 {
                        100.0 * (mem_used as f64 / host.mem_total as f64)
                    } else {
                        0.0
                    };
                    MetricGauge::new("RAM", mem_usage).render(inner_layout[2], buf);

                    let disk_usage = if host.disk_total > 0 {
                        100.0 * (host.disk_used as f64 / host.disk_total as f64)
                    } else {
                        0.0
                    };
                    MetricGauge::new("Disk", disk_usage).render(inner_layout[3], buf);

                    if let Some(stats) = &host.stats {
                        let rx_rate = host.net_rx_rate.last().copied().unwrap_or(0.0);
                        let tx_rate = host.net_tx_rate.last().copied().unwrap_or(0.0);

                        let net_load_info = format!(
                            "Net RX: {} | Net TX: {}",
                            format_rate(rx_rate),
                            format_rate(tx_rate),
                        );
                        Paragraph::new(net_load_info).render(inner_layout[4], buf);

                        let failed_count = stats.failed_units.len();
                        let failed_style = if failed_count == 0 {
                            Style::default().fg(Color::Reset)
                        } else {
                            Style::default().fg(Color::Red)
                        };

                        let failed_units_str = stats.failed_units.join(", ");
                        let mut failed_text =
                            format!("Failed Units ({}): {}", failed_count, failed_units_str);

                        let width = inner_layout[6].width as usize;
                        if failed_text.chars().count() > width && width > 3 {
                            failed_text = failed_text.chars().take(width - 3).collect();
                            failed_text.push_str("...");
                        }

                        Paragraph::new(Span::styled(failed_text, failed_style))
                            .render(inner_layout[6], buf);
                    }
                }
            }
            DisplayMode::Compact => {
                let cpu_usage = host.cpu_usage.last().copied().unwrap_or(0.0);
                let mem_used = host.mem_used.last().copied().unwrap_or(0);
                let mem_usage = if host.mem_total > 0 {
                    100.0 * (mem_used as f64 / host.mem_total as f64)
                } else {
                    0.0
                };
                let disk_usage = if host.disk_total > 0 {
                    100.0 * (host.disk_used as f64 / host.disk_total as f64)
                } else {
                    0.0
                };

                let cpu_color = get_palette(cpu_usage).c500;
                let mem_color = get_palette(mem_usage).c500;
                let disk_color = get_palette(disk_usage).c500;

                let stats_line = Line::from(vec![
                    Span::raw("C:"),
                    Span::styled(format!("{:.0}%", cpu_usage), Style::default().fg(cpu_color)),
                    Span::raw(" R:"),
                    Span::styled(format!("{:.0}%", mem_usage), Style::default().fg(mem_color)),
                    Span::raw(" D:"),
                    Span::styled(
                        format!("{:.0}%", disk_usage),
                        Style::default().fg(disk_color),
                    ),
                ]);
                Paragraph::new(stats_line).render(inner_rect, buf);
            }
        }
    }
}

impl<'a> Widget for HostOverviewList<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let item_height = self.item_height();
        let visible_count = self.visible_count(area);
        let scroll = self.visible_start_for_area(area);

        let has_scrollbar = self.hosts.len() > visible_count;
        let list_area = self.list_area(area, visible_count);

        if list_area.width > 0 {
            let card_offsets = (0..list_area.height).step_by(usize::from(item_height));
            for ((host_idx, host), offset) in
                self.hosts.iter().enumerate().skip(scroll).zip(card_offsets)
            {
                let height = item_height.min(list_area.height - offset);
                let card_area =
                    Rect::new(list_area.x, list_area.y + offset, list_area.width, height);
                let card =
                    HostOverview::new(host, host_idx == self.focused_host, self.display_mode);

                if height == item_height {
                    card.render(card_area, buf);
                } else {
                    let full_area = Rect::new(0, 0, card_area.width, item_height);
                    let mut full_card = Buffer::empty(full_area);
                    card.render(full_area, &mut full_card);
                    for y in 0..height {
                        for x in 0..card_area.width {
                            buf[(card_area.x + x, card_area.y + y)].clone_from(&full_card[(x, y)]);
                        }
                    }
                }
            }
        }

        if has_scrollbar {
            let scrollbar = Scrollbar::default()
                .orientation(ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("▲"))
                .end_symbol(Some("▼"));
            let mut scrollbar_state = ScrollbarState::new(self.hosts.len()).position(scroll);
            scrollbar.render(area, buf, &mut scrollbar_state);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::host_stats::DiskIoRates;

    #[test]
    fn item_height_matches_display_mode() {
        let hosts = vec![HostState::default()];

        let standard = HostOverviewList::new(&hosts, 0, 0, DisplayMode::Standard);
        let compact = HostOverviewList::new(&hosts, 0, 0, DisplayMode::Compact);

        assert_eq!(standard.item_height(), 9);
        assert_eq!(compact.item_height(), 3);
    }

    #[test]
    fn partial_card_matches_the_top_of_a_full_card() {
        let hosts = ["first", "second", "clipped"].map(|name| HostState {
            name: name.to_owned(),
            ..Default::default()
        });

        for (mode, partial_height) in [(DisplayMode::Standard, 4), (DisplayMode::Compact, 2)] {
            let list = HostOverviewList::new(&hosts, 0, 0, mode);
            let card_height = list.item_height();
            let area = Rect::new(2, 1, 33, card_height * 2 + partial_height);
            let clipped_top = area.y + card_height * 2;
            let clipped_position = Position::new(area.x, clipped_top);
            assert_eq!(list.host_at(area, clipped_position), Some(2));
            assert_eq!(
                list.host_at(area, Position::new(area.x, area.bottom())),
                None
            );
            assert_eq!(
                list.host_at(area, Position::new(area.right() - 1, clipped_top)),
                None
            );

            let mut buffer = Buffer::empty(Rect::new(0, 0, area.right(), area.bottom() + 1));
            list.render(area, &mut buffer);
            let full_area = Rect::new(0, 0, area.width - 1, card_height);
            let mut full_card = Buffer::empty(full_area);
            HostOverview::new(&hosts[2], false, mode).render(full_area, &mut full_card);

            for y in 0..partial_height {
                for x in 0..full_area.width {
                    assert_eq!(buffer[(area.x + x, clipped_top + y)], full_card[(x, y)]);
                }
            }
            assert_eq!(buffer[(area.x, area.bottom())].symbol(), " ");
        }
    }

    #[test]
    fn standard_card_shows_disk_io_with_or_without_a_sample() {
        let mut host = HostState::default();
        let area = Rect::new(0, 0, 32, 9);
        let mut buffer = Buffer::empty(area);
        HostOverview::new(&host, false, DisplayMode::Standard).render(area, &mut buffer);
        let row: String = (1..31).map(|x| buffer[(x, 6)].symbol()).collect();
        assert_eq!(row.trim_end(), "Disk I/O  Read: — | Write: —");

        host.disk_io_rates = Some(DiskIoRates {
            read_bytes_per_sec: 24_800_000.0,
            write_bytes_per_sec: 6_300_000.0,
        });
        let mut buffer = Buffer::empty(area);
        HostOverview::new(&host, false, DisplayMode::Standard).render(area, &mut buffer);
        let row: String = (1..31).map(|x| buffer[(x, 6)].symbol()).collect();
        assert_eq!(row.trim_end(), "Disk I/O R 24.8 M/s W 6.3 M/s");
    }
}
