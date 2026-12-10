use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Default)]
pub struct LogAnalysis {
    pub switches_line: String,
    pub streamline_line: String,
    pub fps_samples: Vec<f32>,
    pub frame_ms_samples: Vec<f32>,
    pub fps_entries: Vec<(f32, f32, Option<u32>)>,
    pub over_50ms_samples: usize,
    pub longest_hitch_ms: f32,
    pub warm_manifest_entries: usize,
    pub blob_index_entries: usize,
    pub vram_last: String,
    pub library_last: String,
    pub no_room_count: usize,
    pub warn_lines: Vec<String>,
    pub error_lines: Vec<String>,
    pub last_lines: Vec<String>,
}

impl LogAnalysis {
    pub fn fps_avg(&self) -> f32 {
        if self.fps_samples.is_empty() {
            return 0.0;
        }
        self.fps_samples.iter().sum::<f32>() / self.fps_samples.len() as f32
    }

    pub fn fps_min(&self) -> f32 {
        self.fps_samples.iter().copied().reduce(f32::min).unwrap_or(0.0)
    }

    pub fn fps_max(&self) -> f32 {
        self.fps_samples.iter().copied().reduce(f32::max).unwrap_or(0.0)
    }

    /// Approximate 1% low FPS across gameplay samples (or all samples if draw info absent).
    pub fn fps_1pct_low(&self) -> Option<f32> {
        let mut gp: Vec<f32> = self
            .fps_entries
            .iter()
            .filter_map(|&(fps, _, draws)| {
                let ok = draws.map_or(true, |d| d >= 200);
                (ok && fps > 0.1 && fps <= 240.0).then_some(fps)
            })
            .collect();
        if gp.len() < 4 {
            return None;
        }
        gp.sort_by(|a, b| a.total_cmp(b));
        let idx = ((gp.len() as f32) * 0.01).floor() as usize;
        Some(gp[idx.min(gp.len() - 1)])
    }

    /// 95th percentile frame time in milliseconds.
    pub fn frame_ms_p95(&self) -> Option<f32> {
        if self.frame_ms_samples.len() < 4 {
            return None;
        }
        let mut ms = self.frame_ms_samples.clone();
        ms.sort_by(|a, b| a.total_cmp(b));
        let idx = ((ms.len() as f32) * 0.95).floor() as usize;
        Some(ms[idx.min(ms.len() - 1)])
    }

    /// Concise Russian diagnosis of the dominant session bottleneck.
    pub fn bottleneck_summary(&self) -> &'static str {
        if self.no_room_count >= 3 {
            "VRAM / стриминг текстур"
        } else if self.longest_hitch_ms >= 250.0 {
            "Пики компиляции шейдеров / I/O"
        } else if self.over_50ms_samples >= 8 {
            "CPU / подготовка кадров"
        } else {
            "Стабильно (без узких мест)"
        }
    }

    /// Returns `(avg_fps, sample_count)` excluding menu/loading screens (`draws/frame < 200` or `> 180` FPS).
    pub fn gameplay_fps_stats(&self) -> Option<(f32, usize)> {
        let has_draw_info = self.fps_entries.iter().any(|(_, _, d)| d.is_some());
        let gp: Vec<f32> = if has_draw_info {
            self.fps_entries
                .iter()
                .filter_map(|&(fps, _, draws)| {
                    let is_world = draws.is_some_and(|d| d >= 200);
                    (is_world && fps > 0.1 && fps <= 180.0).then_some(fps)
                })
                .collect()
        } else {
            self.fps_samples
                .iter()
                .copied()
                .filter(|&fps| fps > 0.1 && fps <= 180.0)
                .collect()
        };
        if gp.len() < 4 {
            return None;
        }
        let sum: f32 = gp.iter().sum();
        Some((sum / gp.len() as f32, gp.len()))
    }
}

pub fn list_logs(logs_dir: &Path) -> Vec<LogEntry> {
    let Ok(rd) = std::fs::read_dir(logs_dir) else {
        return Vec::new();
    };
    let mut entries: Vec<(std::time::SystemTime, LogEntry)> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.is_file() {
                return None;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".log") {
                return None;
            }
            let meta = e.metadata().ok()?;
            let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            Some((
                modified,
                LogEntry { path: p, name, size_bytes: meta.len() },
            ))
        })
        .collect();
    entries.sort_by_key(|e| std::cmp::Reverse(e.0));
    entries.into_iter().take(40).map(|(_, e)| e).collect()
}

pub fn analyze_log(path: &Path) -> Result<LogAnalysis, String> {
    let file = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let reader = BufReader::new(file);
    let mut out = LogAnalysis::default();
    let mut tail: std::collections::VecDeque<String> = std::collections::VecDeque::with_capacity(120);

    for line in reader.lines().map_while(Result::ok) {
        if out.switches_line.is_empty() && (line.contains("switches:") || line.contains("launch         ")) {
            out.switches_line = line.clone();
        }
        if line.contains("Streamline loaded") || line.contains("DLSS: NGX core") {
            out.streamline_line = line.clone();
        }
        if line.contains("ms/frame")
            && let Some((fps, ms, draws)) = parse_fps_ms_draws(&line)
        {
            out.fps_samples.push(fps);
            out.frame_ms_samples.push(ms);
            out.fps_entries.push((fps, ms, draws));
            if ms > 50.0 {
                out.over_50ms_samples += 1;
            }
        }
        if line.contains("times between presents")
            && let Some(pos) = line.find("longest ")
        {
            let rest = &line[pos + 8..];
            let num_str: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            if let Ok(val) = num_str.parse::<f32>() && val > out.longest_hitch_ms {
                out.longest_hitch_ms = val;
            }
        }
        if line.contains("pipeline warm manifest: loaded")
            && let Some(pos) = line.find("entries=")
        {
            let num: String = line[pos + 8..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = num.parse::<usize>() {
                out.warm_manifest_entries = n;
            }
        }
        if line.contains("pipeline blobs: disk index built")
            && let Some(pos) = line.find("entries=")
        {
            let num: String = line[pos + 8..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = num.parse::<usize>() {
                out.blob_index_entries = n;
            }
        }
        if line.contains("card ledger, frame") || line.contains("card memory, the system's count:") {
            out.vram_last = line.clone();
        }
        if line.contains("host pipeline library saved") || line.contains("pipeline warm manifest:") {
            out.library_last = line.clone();
        }
        if line.contains("no room, new textures wait") || line.contains("temporarily expanded pool budget") {
            out.no_room_count += 1;
        }
        if line.contains(" ERROR ") && out.error_lines.len() < 80 {
            out.error_lines.push(line.clone());
        } else if line.contains(" WARN ") && out.warn_lines.len() < 80 {
            out.warn_lines.push(line.clone());
        }
        if tail.len() == 120 {
            tail.pop_front();
        }
        tail.push_back(line);
    }
    out.last_lines = tail.into_iter().collect();
    Ok(out)
}

fn parse_fps_ms_draws(line: &str) -> Option<(f32, f32, Option<u32>)> {
    let ms_idx = line.find(" ms/frame")?;
    let prefix = &line[..ms_idx];
    let fps_idx = prefix.rfind(" fps, ").or_else(|| prefix.rfind(" fps "))?;
    let fps_token = prefix[..fps_idx].split_whitespace().last()?;
    let sep_len = if prefix[fps_idx..].starts_with(" fps, ") { 6 } else { 5 };
    let ms_token = prefix[fps_idx + sep_len..].trim();
    let draws = line.find(" draws/frame").and_then(|d_idx| {
        line[..d_idx].split_whitespace().last()?.parse::<u32>().ok()
    });
    Some((fps_token.parse().ok()?, ms_token.parse().ok()?, draws))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_fps_and_ms_from_darner_host_line() {
        let line = "2026-12-04T12:31:54Z  INFO darner_gpu::host: 678.9 fps, 1.5 ms/frame (0.3 preparing), 9042 draws/frame";
        assert_eq!(parse_fps_ms_draws(line), Some((678.9, 1.5, Some(9042))));
    }

    #[test]
    fn gameplay_fps_stats_ignores_menu_spikes_and_low_draw_frames() {
        let a = LogAnalysis {
            fps_samples: vec![60.0, 60.0, 31.8, 14.4, 14.3, 15.9, 16.1],
            fps_entries: vec![
                (60.0, 16.7, Some(1)),
                (60.0, 16.7, Some(9)),
                (31.8, 31.4, Some(2)),
                (14.4, 69.6, Some(9106)),
                (14.3, 69.9, Some(10412)),
                (15.9, 63.1, Some(9657)),
                (16.1, 61.9, Some(9313)),
            ],
            ..Default::default()
        };
        let (avg, count) = a.gameplay_fps_stats().unwrap();
        assert_eq!(count, 4);
        assert!((avg - 15.175).abs() < 0.01);
    }

    #[test]
    fn gameplay_fps_stats_fallback_without_draw_info() {
        let a = LogAnalysis {
            fps_samples: vec![1004.8, 789.4, 24.0, 19.0, 18.0, 21.0],
            ..Default::default()
        };
        let (avg, count) = a.gameplay_fps_stats().unwrap();
        assert_eq!(count, 4);
        assert!((avg - 20.5).abs() < 0.01);
    }
}
