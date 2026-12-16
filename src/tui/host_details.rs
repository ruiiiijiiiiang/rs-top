use ratatui::prelude::*;

use crate::{
    app::{DetailStat, HostState},
    tui::{
        divergent_graph::DivergentGraph, metric_graph::MetricGraph, shortcuts::key_hint,
        top_processes::TopProcesses,
    },
    util::{RateGraphData, format_load_avg, format_mem_title, format_rate},
};

pub struct HostDetails<'a> {
    host: &'a HostState,
    focused_stat: DetailStat,
}

impl<'a> HostDetails<'a> {
    pub fn new(host: &'a HostState, focused_stat: DetailStat) -> Self {
        Self { host, focused_stat }
    }

    pub fn areas(area: Rect) -> (Rect, Rect) {
        let chunks =
            Layout::vertical([Constraint::Percentage(45), Constraint::Percentage(55)]).split(area);
        (chunks[0], chunks[1])
    }

    pub fn stat_at(area: Rect, focused_stat: DetailStat, position: Position) -> Option<DetailStat> {
        Self::graph_layout(Self::areas(area).0, focused_stat)
            .skip(1)
            .find_map(|(stat, area)| area.contains(position).then_some(stat))
    }

    fn graph_layout(
        top_area: Rect,
        focused_stat: DetailStat,
    ) -> impl Iterator<Item = (DetailStat, Rect)> {
        let columns = Layout::horizontal([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(top_area);
        let side_areas = Layout::vertical([Constraint::Ratio(1, 3); 3]).split(columns[1]);
        let side_stats = [
            DetailStat::Cpu,
            DetailStat::Ram,
            DetailStat::NetworkIo,
            DetailStat::DiskIo,
        ]
        .into_iter()
        .filter(move |&stat| stat != focused_stat);

        std::iter::once((focused_stat, columns[0])).chain(side_stats.zip([
            side_areas[0],
            side_areas[1],
            side_areas[2],
        ]))
    }

    fn render_stat(&self, stat: DetailStat, area: Rect, buf: &mut Buffer) {
        match stat {
            DetailStat::Cpu => {
                let data: Vec<_> = self
                    .host
                    .cpu_usage
                    .iter()
                    .enumerate()
                    .map(|(i, &usage)| (i as f64, usage))
                    .collect();
                let load_avg = self
                    .host
                    .stats
                    .as_ref()
                    .map(|stats| format!(" ({})", format_load_avg(stats.load_avg)))
                    .unwrap_or_default();
                let title = graph_title("1", "CPU", format!("CPU Usage{load_avg}"), area);
                MetricGraph::new(title, &data).render(area, buf);
            }
            DetailStat::Ram => {
                let title = format_mem_title(
                    self.host.mem_used.last().copied().unwrap_or(0),
                    self.host.mem_total,
                );
                let data: Vec<_> = self
                    .host
                    .mem_used
                    .iter()
                    .enumerate()
                    .map(|(i, &used)| {
                        let percent = if self.host.mem_total > 0 {
                            100.0 * used as f64 / self.host.mem_total as f64
                        } else {
                            0.0
                        };
                        (i as f64, percent)
                    })
                    .collect();
                MetricGraph::new(graph_title("2", "RAM", title, area), &data).render(area, buf);
            }
            DetailStat::NetworkIo => {
                let rx = &self.host.net_rx_rate;
                let tx = &self.host.net_tx_rate;
                let data = RateGraphData::new(rx.iter().copied(), tx.iter().copied());
                let title = format!(
                    "Net I/O RX: {} TX: {}",
                    format_rate(rx.last().copied().unwrap_or(0.0)),
                    format_rate(tx.last().copied().unwrap_or(0.0)),
                );
                render_rate_graph(graph_title("3", "Net I/O", title, area), &data, area, buf);
            }
            DetailStat::DiskIo => {
                let history = &self.host.disk_io_history;
                let data = RateGraphData::new(
                    history.iter().map(|rates| rates.read_bytes_per_sec),
                    history.iter().map(|rates| rates.write_bytes_per_sec),
                );
                let title = self.host.disk_io_rates.map_or_else(
                    || "Disk I/O Read: — Write: —".to_owned(),
                    |rates| {
                        format!(
                            "Disk I/O Read: {} Write: {}",
                            format_rate(rates.read_bytes_per_sec),
                            format_rate(rates.write_bytes_per_sec),
                        )
                    },
                );
                render_rate_graph(graph_title("4", "Disk I/O", title, area), &data, area, buf);
            }
        }
    }
}

fn graph_title(key: &str, label: &'static str, description: String, area: Rect) -> Line<'static> {
    let mut title = Line::from(vec![
        Span::raw(" "),
        key_hint(key),
        Span::raw(" "),
        Span::raw(description),
        Span::raw(" "),
    ]);
    if title.width() > usize::from(area.width.saturating_sub(2)) {
        title.spans[3] = Span::raw(label);
    }
    title
}

fn render_rate_graph(title: Line<'static>, data: &RateGraphData, area: Rect, buf: &mut Buffer) {
    DivergentGraph::new(title, &data.top, &data.bottom, Color::Green, Color::Yellow)
        .with_y_labels(data.y_labels())
        .render(area, buf);
}

impl<'a> Widget for HostDetails<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let (top_area, process_area) = Self::areas(area);

        for (stat, area) in Self::graph_layout(top_area, self.focused_stat) {
            self.render_stat(stat, area, buf);
        }

        let processes = self
            .host
            .stats
            .as_ref()
            .map(|stats| stats.processes.as_slice())
            .unwrap_or(&[]);
        TopProcesses::new(processes, self.host.process_scroll).render(process_area, buf);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::host_stats::DiskIoRates;

    #[test]
    fn focused_stat_renders_on_the_left_and_other_stats_stack_on_the_right() {
        let area = Rect::new(0, 0, 100, 33);
        let top = HostDetails::areas(area).0;
        let stats = [
            (DetailStat::Cpu, "[1] CPU"),
            (DetailStat::Ram, "[2] RAM"),
            (DetailStat::NetworkIo, "[3] Net I/O"),
            (DetailStat::DiskIo, "[4] Disk I/O"),
        ];
        let host = HostState::default();

        for (focused, title) in stats {
            let mut buffer = Buffer::empty(area);
            HostDetails::new(&host, focused).render(area, &mut buffer);
            let left_title: String = (0..40).map(|x| buffer[(x, 0)].symbol()).collect();
            assert!(left_title.contains(title));

            let right_titles: Vec<_> = (0..top.height)
                .filter_map(|y| {
                    let line: String = (40..100).map(|x| buffer[(x, y)].symbol()).collect();
                    stats
                        .iter()
                        .find_map(|&(_, title)| line.contains(title).then_some(title))
                })
                .collect();
            let expected: Vec<_> = stats
                .iter()
                .filter_map(|&(stat, title)| (stat != focused).then_some(title))
                .collect();
            assert_eq!(right_titles, expected);
        }
    }

    #[test]
    fn disk_io_graph_plots_both_directions_and_shows_latest_rates() {
        let rates = DiskIoRates {
            read_bytes_per_sec: 2000.0,
            write_bytes_per_sec: 3000.0,
        };
        let host = HostState {
            disk_io_rates: Some(rates),
            disk_io_history: vec![rates; 101],
            ..Default::default()
        };
        let area = Rect::new(0, 0, 120, 40);
        let mut buffer = Buffer::empty(area);
        HostDetails::new(&host, DetailStat::DiskIo).render(area, &mut buffer);
        let title: String = (0..48).map(|x| buffer[(x, 0)].symbol()).collect();
        assert!(title.contains("[4] Disk I/O Read: 2.0 K/s Write: 3.0 K/s"));
        let colors = (1..HostDetails::areas(area).0.height - 1)
            .flat_map(|y| (1..47).map(move |x| (x, y)))
            .map(|position| buffer[position].fg)
            .collect::<Vec<_>>();
        assert!(colors.contains(&Color::Green));
        assert!(colors.contains(&Color::Yellow));
    }
}
