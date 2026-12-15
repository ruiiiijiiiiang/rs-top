use ratatui::style::palette::tailwind::{self, Palette};

pub const PALETTES: [Palette; 10] = [
    tailwind::CYAN,
    tailwind::TEAL,
    tailwind::EMERALD,
    tailwind::GREEN,
    tailwind::LIME,
    tailwind::YELLOW,
    tailwind::AMBER,
    tailwind::ORANGE,
    tailwind::ROSE,
    tailwind::RED,
];

pub fn get_palette(percentage: f64) -> &'static Palette {
    let num_segments = PALETTES.len();
    let segment_index = (percentage / 100.0 * num_segments as f64)
        .floor()
        .min(num_segments as f64 - 1.0) as usize;

    &PALETTES[segment_index]
}

pub struct RateGraphData {
    pub top: Vec<(f64, f64)>,
    pub bottom: Vec<(f64, f64)>,
    max_scale: f64,
}

impl RateGraphData {
    pub fn new(top: impl Iterator<Item = f64>, bottom: impl Iterator<Item = f64>) -> Self {
        let top: Vec<_> = top.enumerate().map(|(i, rate)| (i as f64, rate)).collect();
        let bottom: Vec<_> = bottom
            .enumerate()
            .map(|(i, rate)| (i as f64, rate))
            .collect();
        let max_rate = top
            .iter()
            .chain(&bottom)
            .map(|&(_, rate)| rate)
            .fold(0.0_f64, f64::max);
        let max_scale = if max_rate > 0.0 {
            10.0_f64.powf(max_rate.log10().floor() + 1.0)
        } else {
            1.0
        };
        Self {
            top,
            bottom,
            max_scale,
        }
    }

    pub fn y_labels(&self) -> Vec<String> {
        let (max_val, max_unit) = format_bytes(self.max_scale);
        let max_label = if max_val.fract() == 0.0 {
            format!("{:.0}{}", max_val, max_unit)
        } else {
            format!("{:.1}{}", max_val, max_unit)
        };
        vec![max_label.clone(), "0".to_string(), max_label]
    }
}

pub fn format_bytes(bytes: f64) -> (f64, &'static str) {
    if bytes >= 1000.0 * 1000.0 * 1000.0 {
        (bytes / (1000.0 * 1000.0 * 1000.0), "G")
    } else if bytes >= 1000.0 * 1000.0 {
        (bytes / (1000.0 * 1000.0), "M")
    } else if bytes >= 1000.0 {
        (bytes / 1000.0, "K")
    } else {
        (bytes, "B")
    }
}

pub fn format_mem_title(used: u64, total: u64) -> String {
    let used_gb = used as f64 / (1000.0 * 1000.0);
    let total_gb = total as f64 / (1000.0 * 1000.0);
    format!("RAM {:.1}G/{:.1}G", used_gb, total_gb)
}

pub fn format_load_avg(load: (f64, f64, f64)) -> String {
    format!("{:.2} {:.2} {:.2}", load.0, load.1, load.2)
}

pub fn format_rate(rate: f64) -> String {
    let (val, unit) = format_bytes(rate);
    format!("{:.1} {}/s", val, unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_bytes_uses_expected_units() {
        assert_eq!(format_bytes(999.0), (999.0, "B"));
        assert_eq!(format_bytes(1_000.0), (1.0, "K"));
        assert_eq!(format_bytes(1_000_000.0), (1.0, "M"));
        assert_eq!(format_bytes(1_000_000_000.0), (1.0, "G"));
    }

    #[test]
    fn rate_graph_data_builds_series_and_labels() {
        let data = RateGraphData::new([512.0, 1_500.0].into_iter(), [100.0, 2_500.0].into_iter());

        assert_eq!(data.top, vec![(0.0, 512.0), (1.0, 1_500.0)]);
        assert_eq!(data.bottom, vec![(0.0, 100.0), (1.0, 2_500.0)]);
        assert_eq!(data.y_labels(), vec!["10K", "0", "10K"]);
    }

    #[test]
    fn rate_graph_data_defaults_to_one_when_empty() {
        let data = RateGraphData::new(std::iter::empty(), std::iter::empty());

        assert_eq!(data.y_labels(), vec!["1B", "0", "1B"]);
    }

    #[test]
    fn formatting_helpers_are_stable() {
        assert_eq!(format_mem_title(2_500_000, 8_000_000), "RAM 2.5G/8.0G");
        assert_eq!(format_load_avg((0.25, 1.0, 12.345)), "0.25 1.00 12.35");
        assert_eq!(format_rate(1_500_000.0), "1.5 M/s");
    }
}
