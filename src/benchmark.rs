use std::{fs, path::Path};

#[derive(Debug, Clone, Default)]
pub struct BenchmarkSummary {
    pub samples: usize,
    pub average_fps: f64,
    pub one_percent_low: f64,
    pub median_frame_ms: f64,
    pub p95_frame_ms: f64,
    pub source_column: String,
}

pub fn load_csv(path: &Path) -> Result<BenchmarkSummary, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("Не удалось прочитать CSV: {e}"))?;
    parse_csv(&text)
}

pub fn parse_csv(text: &str) -> Result<BenchmarkSummary, String> {
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let header = lines.next().ok_or("CSV пустой")?;
    let columns = split_csv_line(header);
    let normalized: Vec<String> = columns.iter().map(|s| s.trim().trim_start_matches('\u{feff}').to_ascii_lowercase()).collect();
    let names = ["msbetweenpresents", "frametime", "frametime_ms", "frametime (ms)"];
    let index = names.iter().find_map(|name| normalized.iter().position(|column| column == name))
        .ok_or("Не найдена колонка MsBetweenPresents или FrameTime.")?;
    let mut frames = Vec::new();
    for line in lines {
        let fields = split_csv_line(line);
        if let Some(value) = fields.get(index).and_then(|v| v.trim().parse::<f64>().ok()) {
            if value.is_finite() && value > 0.0 && value < 10000.0 { frames.push(value); }
        }
    }
    if frames.len() < 30 { return Err(format!("Недостаточно данных: {} кадров; требуется минимум 30.", frames.len())); }
    frames.sort_by(|a, b| a.total_cmp(b));
    let count = frames.len();
    let mean = frames.iter().sum::<f64>() / count as f64;
    let slow_count = ((count as f64 * 0.01).ceil() as usize).max(1);
    let slow_mean = frames[count - slow_count..].iter().sum::<f64>() / slow_count as f64;
    let percentile = |p: f64| frames[((count - 1) as f64 * p).round() as usize];
    Ok(BenchmarkSummary {
        samples: count, average_fps: 1000.0 / mean, one_percent_low: 1000.0 / slow_mean,
        median_frame_ms: percentile(0.50), p95_frame_ms: percentile(0.95),
        source_column: columns[index].clone(),
    })
}

fn split_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' if quoted && chars.peek() == Some(&'"') => { field.push('"'); chars.next(); }
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(std::mem::take(&mut field)),
            _ => field.push(ch),
        }
    }
    fields.push(field);
    fields
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_presentmon_frame_times() {
        let mut csv = String::from("Application,MsBetweenPresents\n");
        for _ in 0..100 { csv.push_str("game.exe,10\n"); }
        let result = parse_csv(&csv).unwrap();
        assert_eq!(result.samples, 100);
        assert!((result.average_fps - 100.0).abs() < 0.01);
        assert!((result.one_percent_low - 100.0).abs() < 0.01);
    }
    #[test]
    fn rejects_missing_frame_time_column() {
        assert!(parse_csv("Application,ProcessID\ngame.exe,1\n").is_err());
    }
}
