use ratatui::{
    crossterm::event::{Event, KeyCode, KeyEventKind, MouseButton, MouseEvent, MouseEventKind},
    layout::Position,
};

use super::{App, AppAction, ConnectionStatus, DetailStat, DisplayMode, INTERVAL, MAX_HISTORY};
use crate::tui::{host_details::HostDetails, host_overview::HostOverviewList};

impl App {
    pub(super) fn update(&mut self, action: AppAction) {
        match action {
            AppAction::Input(event) => self.handle_input(event),
            AppAction::Connected(name, session) => {
                if let Some(host) = self.hosts.iter_mut().find(|h| h.name == name) {
                    host.connection_status = ConnectionStatus::Connected;
                    host.session = Some(session);
                }
            }
            AppAction::ConnectionFailed(name, _err) => {
                if let Some(host) = self.hosts.iter_mut().find(|h| h.name == name) {
                    host.connection_status = ConnectionStatus::Failed;
                }
            }
            AppAction::StatsFetched(name, mut stats) => {
                if let Some(host) = self.hosts.iter_mut().find(|h| h.name == name) {
                    if host.prev_cpu_total > 0 {
                        let total_diff = stats.cpu_total.saturating_sub(host.prev_cpu_total);
                        let idle_diff = stats.cpu_idle.saturating_sub(host.prev_cpu_idle);
                        if total_diff > 0 {
                            let usage = 100.0 * (1.0 - (idle_diff as f64 / total_diff as f64));
                            push_history(&mut host.cpu_usage, usage, MAX_HISTORY);
                        }
                    }
                    host.prev_cpu_total = stats.cpu_total;
                    host.prev_cpu_idle = stats.cpu_idle;

                    host.mem_total = stats.mem_total;
                    let used = stats.mem_total.saturating_sub(stats.mem_available);
                    push_history(&mut host.mem_used, used, MAX_HISTORY);

                    host.disk_total = stats.disk_total;
                    host.disk_used = stats.disk_used;

                    let disk_io = stats.disk_io.take();
                    let pair = disk_io.as_ref().zip(host.disk_io_sample.as_ref());
                    if !pair.is_some_and(|(sample, previous)| sample.is_out_of_order(previous)) {
                        host.disk_io_rates =
                            pair.and_then(|(sample, previous)| sample.rates_since(previous));
                        host.disk_io_sample = disk_io;
                        if let Some(rates) = host.disk_io_rates {
                            push_history(&mut host.disk_io_history, rates, MAX_HISTORY);
                        }
                    }

                    if host.prev_net_rx > 0 {
                        let rx_rate = (stats.net_rx.saturating_sub(host.prev_net_rx)) as f64
                            / INTERVAL as f64;
                        let tx_rate = (stats.net_tx.saturating_sub(host.prev_net_tx)) as f64
                            / INTERVAL as f64;
                        push_history(&mut host.net_rx_rate, rx_rate, MAX_HISTORY);
                        push_history(&mut host.net_tx_rate, tx_rate, MAX_HISTORY);
                    }
                    host.prev_net_rx = stats.net_rx;
                    host.prev_net_tx = stats.net_tx;

                    host.stats = Some(stats);
                }
            }
        }
    }

    fn handle_input(&mut self, event: Event) {
        if let Event::Mouse(mouse) = event {
            self.handle_mouse(mouse);
            return;
        }

        if let Event::Key(key) = event
            && key.kind == KeyEventKind::Press
        {
            match key.code {
                KeyCode::Char('q') => self.running = false,
                KeyCode::Enter => {
                    self.pending_ssh_host = self
                        .hosts
                        .get(self.focused_host)
                        .and_then(|host| host.config.clone());
                    self.running = false;
                }
                KeyCode::Tab => self.select_host(true),
                KeyCode::BackTab => self.select_host(false),
                KeyCode::Char('1') => self.focused_stat = DetailStat::Cpu,
                KeyCode::Char('2') => self.focused_stat = DetailStat::Ram,
                KeyCode::Char('3') => self.focused_stat = DetailStat::NetworkIo,
                KeyCode::Char('4') => self.focused_stat = DetailStat::DiskIo,
                KeyCode::Char('j') | KeyCode::Down => {
                    self.scroll_processes(true);
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    self.scroll_processes(false);
                }
                KeyCode::Char('m') => {
                    self.display_mode = match self.display_mode {
                        DisplayMode::Standard => DisplayMode::Compact,
                        DisplayMode::Compact => DisplayMode::Standard,
                    };
                    self.ensure_focused_host_visible();
                }
                _ => {}
            }
        }
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) {
        let position = Position::new(mouse.column, mouse.row);
        let (hosts_area, details_area) = Self::main_areas(self.screen_area, self.display_mode);

        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let list = HostOverviewList::new(
                    &self.hosts,
                    self.focused_host,
                    self.host_scroll,
                    self.display_mode,
                );
                if let Some(host_idx) = list.host_at(hosts_area, position) {
                    self.host_scroll = list.visible_start_for_area(hosts_area);
                    self.focused_host = host_idx;
                    self.ensure_focused_host_visible();
                } else if self.hosts.get(self.focused_host).is_some()
                    && let Some(stat) =
                        HostDetails::stat_at(details_area, self.focused_stat, position)
                {
                    self.focused_stat = stat;
                }
            }
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp
                if hosts_area.contains(position) =>
            {
                let forward = mouse.kind == MouseEventKind::ScrollDown;
                let has_adjacent_host = if forward {
                    self.focused_host + 1 < self.hosts.len()
                } else {
                    self.focused_host > 0
                };
                if has_adjacent_host {
                    self.select_host(forward);
                }
            }
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp
                if self.hosts.get(self.focused_host).is_some()
                    && HostDetails::areas(details_area).1.contains(position) =>
            {
                self.scroll_processes(mouse.kind == MouseEventKind::ScrollDown);
            }
            _ => {}
        }
    }

    fn select_host(&mut self, forward: bool) {
        if self.hosts.is_empty() {
            return;
        }

        self.focused_host = if forward {
            (self.focused_host + 1) % self.hosts.len()
        } else if self.focused_host == 0 {
            self.hosts.len() - 1
        } else {
            self.focused_host - 1
        };
        self.ensure_focused_host_visible();
    }

    pub(super) fn ensure_focused_host_visible(&mut self) {
        let (hosts_area, _) = Self::main_areas(self.screen_area, self.display_mode);
        let list = HostOverviewList::new(
            &self.hosts,
            self.focused_host,
            self.host_scroll,
            self.display_mode,
        );
        let visible_count = list.visible_count(hosts_area);
        let scroll = list.visible_start_for_area(hosts_area);
        self.host_scroll = if self.focused_host < scroll {
            self.focused_host
        } else if self.focused_host >= scroll + visible_count {
            self.focused_host + 1 - visible_count
        } else {
            scroll
        };
    }

    fn scroll_processes(&mut self, down: bool) {
        if let Some(host) = self.hosts.get_mut(self.focused_host) {
            if down {
                if let Some(stats) = &host.stats
                    && host.process_scroll < stats.processes.len().saturating_sub(1)
                {
                    host.process_scroll += 1;
                }
            } else {
                host.process_scroll = host.process_scroll.saturating_sub(1);
            }
        }
    }
}

fn push_history<T>(values: &mut Vec<T>, value: T, max_len: usize) {
    values.push(value);
    if values.len() > max_len {
        values.remove(0);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::{
        Event, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers, MouseButton,
        MouseEvent, MouseEventKind,
    };

    use super::*;
    use crate::{HostConfig, app::HostState, remote::host_stats::HostStats};

    fn make_host(address: &str) -> HostState {
        HostState {
            name: address.to_string(),
            config: Some(HostConfig {
                user: Some("alice".to_string()),
                port: Some(22),
                identity_file: Some("/tmp/id_ed25519".to_string()),
                address: address.to_string(),
            }),
            ..Default::default()
        }
    }

    fn key_event(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn mouse_event(kind: MouseEventKind, column: u16, row: u16) -> Event {
        Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    }

    #[test]
    fn tab_and_backtab_wrap_focused_host() {
        let mut app = App {
            running: true,
            hosts: vec![
                make_host("host-a"),
                make_host("host-b"),
                make_host("host-c"),
            ],
            ..Default::default()
        };

        app.update(AppAction::Input(key_event(KeyCode::Tab)));
        assert_eq!(app.focused_host, 1);

        app.update(AppAction::Input(key_event(KeyCode::Tab)));
        assert_eq!(app.focused_host, 2);

        app.update(AppAction::Input(key_event(KeyCode::Tab)));
        assert_eq!(app.focused_host, 0);

        app.update(AppAction::Input(key_event(KeyCode::BackTab)));
        assert_eq!(app.focused_host, 2);
    }

    #[test]
    fn enter_sets_pending_ssh_host_and_stops_app() {
        let mut app = App {
            running: true,
            hosts: vec![make_host("host-a"), make_host("host-b")],
            focused_host: 1,
            ..Default::default()
        };

        app.update(AppAction::Input(key_event(KeyCode::Enter)));

        assert!(!app.running);
        assert_eq!(
            app.pending_ssh_host
                .as_ref()
                .map(|host| host.address.as_str()),
            Some("host-b")
        );
    }

    #[test]
    fn key_release_events_are_ignored() {
        let mut app = App {
            running: true,
            hosts: vec![make_host("host-a"), make_host("host-b")],
            ..Default::default()
        };
        let release = Event::Key(KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Release,
            state: KeyEventState::NONE,
        });

        app.update(AppAction::Input(release));

        assert!(app.running);
        assert!(app.pending_ssh_host.is_none());
    }

    #[test]
    fn display_mode_toggles_with_m_key() {
        let mut app = App {
            display_mode: DisplayMode::Standard,
            ..Default::default()
        };

        app.update(AppAction::Input(key_event(KeyCode::Char('m'))));
        assert_eq!(app.display_mode, DisplayMode::Compact);

        app.update(AppAction::Input(key_event(KeyCode::Char('m'))));
        assert_eq!(app.display_mode, DisplayMode::Standard);
    }

    #[test]
    fn number_keys_focus_the_same_stat_across_host_switches() {
        let mut app = App {
            hosts: vec![make_host("host-a"), make_host("host-b")],
            screen_area: ratatui::layout::Rect::new(0, 0, 100, 24),
            ..Default::default()
        };

        assert_eq!(app.focused_stat, DetailStat::Cpu);
        for (key, stat) in [
            ('2', DetailStat::Ram),
            ('3', DetailStat::NetworkIo),
            ('4', DetailStat::DiskIo),
            ('1', DetailStat::Cpu),
        ] {
            app.update(AppAction::Input(key_event(KeyCode::Char(key))));
            assert_eq!(app.focused_stat, stat);

            let previous_host = app.focused_host;
            app.update(AppAction::Input(key_event(KeyCode::Tab)));
            assert_ne!(app.focused_host, previous_host);
            assert_eq!(app.focused_stat, stat);
        }
    }

    #[test]
    fn stats_fetched_updates_history_and_latest_stats() {
        let mut app = App {
            hosts: vec![HostState {
                name: "host-a".to_string(),
                prev_cpu_total: 100,
                prev_cpu_idle: 40,
                prev_net_rx: 1_000,
                prev_net_tx: 2_000,
                ..make_host("host-a")
            }],
            ..Default::default()
        };
        let stats = HostStats {
            mem_total: 4_000,
            mem_available: 1_000,
            cpu_total: 220,
            cpu_idle: 70,
            disk_total: 10_000,
            disk_used: 2_500,
            net_rx: 1_600,
            net_tx: 2_800,
            processes: vec!["header".to_string(), "proc".to_string()],
            ..Default::default()
        };

        app.update(AppAction::StatsFetched("host-a".to_string(), stats.clone()));

        let host = &app.hosts[0];
        assert_eq!(host.mem_total, 4_000);
        assert_eq!(host.mem_used, vec![3_000]);
        assert_eq!(host.disk_total, 10_000);
        assert_eq!(host.disk_used, 2_500);
        assert_eq!(host.net_rx_rate, vec![300.0]);
        assert_eq!(host.net_tx_rate, vec![400.0]);
        assert_eq!(host.prev_cpu_total, 220);
        assert_eq!(host.prev_cpu_idle, 70);
        assert_eq!(host.prev_net_rx, 1_600);
        assert_eq!(host.prev_net_tx, 2_800);
        assert_eq!(host.stats.as_ref().unwrap().processes, stats.processes);
        assert_eq!(host.cpu_usage.len(), 1);
        assert!((host.cpu_usage[0] - 75.0).abs() < f64::EPSILON);
    }

    #[test]
    fn process_scrolling_respects_process_list_bounds() {
        let mut app = App {
            hosts: vec![HostState {
                name: "host-a".to_string(),
                stats: Some(HostStats {
                    processes: vec![
                        "header".to_string(),
                        "proc-1".to_string(),
                        "proc-2".to_string(),
                    ],
                    ..Default::default()
                }),
                ..make_host("host-a")
            }],
            ..Default::default()
        };

        app.update(AppAction::Input(key_event(KeyCode::Down)));
        app.update(AppAction::Input(key_event(KeyCode::Char('j'))));
        app.update(AppAction::Input(key_event(KeyCode::Down)));
        assert_eq!(app.hosts[0].process_scroll, 2);

        app.update(AppAction::Input(key_event(KeyCode::Up)));
        app.update(AppAction::Input(key_event(KeyCode::Char('k'))));
        app.update(AppAction::Input(key_event(KeyCode::Up)));
        assert_eq!(app.hosts[0].process_scroll, 0);
    }

    #[test]
    fn clicking_host_overview_selects_visible_host_in_both_modes() {
        let mut app = App {
            hosts: (0..6).map(|i| make_host(&format!("host-{i}"))).collect(),
            focused_host: 2,
            host_scroll: 2,
            screen_area: ratatui::layout::Rect::new(0, 0, 100, 24),
            ..Default::default()
        };

        app.update(AppAction::Input(mouse_event(
            MouseEventKind::Down(MouseButton::Left),
            5,
            9,
        )));
        assert_eq!(app.focused_host, 3);

        app.update(AppAction::Input(mouse_event(
            MouseEventKind::Down(MouseButton::Left),
            39,
            0,
        )));
        assert_eq!(app.focused_host, 3); // Scrollbar is outside the host cards.

        app.display_mode = DisplayMode::Compact;
        app.screen_area = ratatui::layout::Rect::new(0, 0, 100, 9);
        app.update(AppAction::Input(mouse_event(
            MouseEventKind::Down(MouseButton::Left),
            5,
            0,
        )));
        assert_eq!(app.focused_host, 2);

        app.update(AppAction::Input(mouse_event(
            MouseEventKind::Down(MouseButton::Left),
            5,
            6,
        )));
        assert_eq!(app.focused_host, 4);
    }

    #[test]
    fn focusing_a_partial_card_scrolls_it_fully_into_view() {
        for (display_mode, card_height) in [(DisplayMode::Standard, 9), (DisplayMode::Compact, 3)] {
            let mut app = App {
                hosts: (0..4).map(|i| make_host(&format!("host-{i}"))).collect(),
                display_mode,
                screen_area: ratatui::layout::Rect::new(0, 0, 100, 2 * card_height + 1),
                ..Default::default()
            };

            app.update(AppAction::Input(mouse_event(
                MouseEventKind::Down(MouseButton::Left),
                5,
                2 * card_height,
            )));
            assert_eq!((app.focused_host, app.host_scroll), (2, 1));

            app.update(AppAction::Input(key_event(KeyCode::Tab)));
            assert_eq!((app.focused_host, app.host_scroll), (3, 2));
        }
    }

    #[test]
    fn clicking_side_graphs_focuses_the_current_stat_in_each_row() {
        for display_mode in [DisplayMode::Standard, DisplayMode::Compact] {
            let mut app = App {
                hosts: vec![make_host("host-a")],
                display_mode,
                screen_area: ratatui::layout::Rect::new(0, 0, 100, 40),
                ..Default::default()
            };

            for (column, row, expected) in [
                (80, 17, DetailStat::DiskIo),
                (55, 8, DetailStat::DiskIo),  // Focused graph
                (80, 18, DetailStat::DiskIo), // Process pane
                (80, 8, DetailStat::Ram),
                (80, 8, DetailStat::NetworkIo),
                (80, 0, DetailStat::Cpu),
            ] {
                app.update(AppAction::Input(mouse_event(
                    MouseEventKind::Down(MouseButton::Left),
                    column,
                    row,
                )));
                assert_eq!(app.focused_stat, expected, "click at ({column}, {row})");
            }
        }
    }

    #[test]
    fn clicking_after_keyboard_navigation_keeps_host_cards_in_place() {
        let mut app = App {
            hosts: (0..10).map(|i| make_host(&format!("host-{i}"))).collect(),
            screen_area: ratatui::layout::Rect::new(0, 0, 100, 27),
            ..Default::default()
        };

        for _ in 0..7 {
            app.update(AppAction::Input(key_event(KeyCode::Tab)));
        }
        assert_eq!(app.focused_host, 7);
        assert_eq!(app.host_scroll, 5);

        app.update(AppAction::Input(mouse_event(
            MouseEventKind::Down(MouseButton::Left),
            5,
            9,
        )));
        assert_eq!(app.focused_host, 6);
        assert_eq!(app.host_scroll, 5);
    }

    #[test]
    fn mouse_wheel_stops_at_the_first_and_last_host() {
        let mut app = App {
            hosts: (0..5).map(|i| make_host(&format!("host-{i}"))).collect(),
            screen_area: ratatui::layout::Rect::new(0, 0, 100, 27),
            ..Default::default()
        };

        app.update(AppAction::Input(mouse_event(
            MouseEventKind::ScrollDown,
            5,
            9,
        )));
        assert_eq!((app.focused_host, app.host_scroll), (1, 0));

        app.update(AppAction::Input(mouse_event(
            MouseEventKind::ScrollUp,
            5,
            9,
        )));
        assert_eq!((app.focused_host, app.host_scroll), (0, 0));

        app.update(AppAction::Input(mouse_event(
            MouseEventKind::ScrollUp,
            5,
            9,
        )));
        assert_eq!((app.focused_host, app.host_scroll), (0, 0));

        app.update(AppAction::Input(mouse_event(
            MouseEventKind::ScrollDown,
            50,
            5,
        )));
        assert_eq!((app.focused_host, app.host_scroll), (0, 0));

        app.display_mode = DisplayMode::Compact;
        app.screen_area = ratatui::layout::Rect::new(0, 0, 100, 9);
        for expected_host in [1, 2, 3, 4, 4] {
            app.update(AppAction::Input(mouse_event(
                MouseEventKind::ScrollDown,
                5,
                4,
            )));
            assert_eq!(app.focused_host, expected_host);
        }
        assert_eq!(app.host_scroll, 2);
    }

    #[test]
    fn mouse_wheel_scrolls_only_inside_process_pane_and_respects_bounds() {
        let mut app = App {
            hosts: vec![HostState {
                stats: Some(HostStats {
                    processes: vec!["header".into(), "proc-1".into(), "proc-2".into()],
                    ..Default::default()
                }),
                ..make_host("host-a")
            }],
            screen_area: ratatui::layout::Rect::new(0, 0, 100, 30),
            ..Default::default()
        };

        app.update(AppAction::Input(mouse_event(
            MouseEventKind::ScrollDown,
            50,
            5,
        )));
        assert_eq!(app.hosts[0].process_scroll, 0);

        for _ in 0..3 {
            app.update(AppAction::Input(mouse_event(
                MouseEventKind::ScrollDown,
                50,
                25,
            )));
        }
        assert_eq!(app.hosts[0].process_scroll, 2);

        for _ in 0..3 {
            app.update(AppAction::Input(mouse_event(
                MouseEventKind::ScrollUp,
                50,
                25,
            )));
        }
        assert_eq!(app.hosts[0].process_scroll, 0);
    }
}
