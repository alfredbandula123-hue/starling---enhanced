//! Starling's Stats overlay: frames with the 1% low, CPU and GPU
//! time, the process's memory and the GPU's, chunks, meshing and draws, temperatures and
//! throttling, the render distance and the graphics backend, in a panel at the top left. The
//! same numbers are `sunrise-ctl perf`'s reply.
use crate::{
    system_stats::{SystemSample, thermal_name},
    ui_theme::{Face, Ui, color},
};
use serde_json::{Value, json};
use std::collections::VecDeque;

const HISTORY: usize = 160;
/// Frames the 1% low is taken over (about 20 s at 60 fps).
const LOW_WINDOW: usize = 1200;

/// Recent frames in numbers (the Stats overlay, `sunrise-ctl perf`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameSummary {
    /// Frames per second of the latest drawn frame.
    pub current_fps: f32,
    /// Average frames per second over the recent `HISTORY` frames.
    pub fps: f32,
    pub frame_ms: f32,
    pub worst_ms: f32,
    /// The average frame time of the slowest 1% of the last `LOW_WINDOW` frames, as frames
    /// per second (FrameStats' `low_1pct_fps`).
    pub low_1pct_fps: f32,
    /// Frame-time consistency, 0..100%: 100% when every recent frame took the same time and
    /// lower as the frame time varies. One standard deviation from the mean over the recent
    /// `HISTORY` frames.
    pub stability: f32,
    pub cpu_ms: f32,
    pub gpu_ms: f32,
}

/// The frames the summary is taken from. Sunrise's own overlay (sunrise-perf-overlay) keeps its
/// frames to itself, so the Stats overlay keeps these.
#[derive(Default)]
pub struct Frames {
    /// Frame, CPU and GPU milliseconds of recent frames, oldest first.
    frames: VecDeque<(f32, f32, f32)>,
    /// Frame milliseconds over a longer window, for the 1% low.
    window: VecDeque<f32>,
    /// The last summary, remade every few frames so a panel that draws every frame does
    /// not sort the 1200-frame window each time.
    cached: Option<FrameSummary>,
    since_cached: u8,
    /// Reused across summaries so the sort does not allocate each time.
    scratch: Vec<f32>,
}

impl Frames {
    pub fn record(&mut self, frame_ms: f32, cpu_ms: f32, gpu_ms: Option<f32>) {
        let gpu = gpu_ms.unwrap_or_else(|| self.frames.back().map_or(0.0, |f| f.2));
        if self.frames.len() == HISTORY {
            self.frames.pop_front();
        }
        self.frames.push_back((frame_ms, cpu_ms, gpu));
        if self.window.len() == LOW_WINDOW {
            self.window.pop_front();
        }
        self.window.push_back(frame_ms);
        self.since_cached = self.since_cached.wrapping_add(1);
        if self.cached.is_none() || self.since_cached >= 8 {
            self.refresh();
        }
    }
    fn refresh(&mut self) {
        let Some(&(last_frame, ..)) = self.frames.back() else {
            self.cached = None;
            return;
        };
        let n = self.frames.len() as f32;
        let (mut sum_frame, mut sum_cpu, mut sum_gpu, mut worst) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for &(frame, cpu, gpu) in &self.frames {
            sum_frame += frame;
            sum_cpu += cpu;
            sum_gpu += gpu;
            worst = worst.max(frame);
        }
        let frame_ms = sum_frame / n;
        let variance = self
            .frames
            .iter()
            .map(|f| {
                let d = f.0 - frame_ms;
                d * d
            })
            .sum::<f32>()
            / n;
        let mean = frame_ms.max(0.001);
        let stability = (1.0 - variance.sqrt() / mean).clamp(0.0, 1.0) * 100.0;
        self.scratch.clear();
        self.scratch.extend(self.window.iter().copied());
        self.scratch.sort_by(f32::total_cmp);
        let slowest = self.scratch.len().div_ceil(100).max(1);
        let slow = self.scratch[self.scratch.len() - slowest..]
            .iter()
            .sum::<f32>()
            / slowest as f32;
        self.cached = Some(FrameSummary {
            current_fps: 1000.0 / last_frame.max(0.001),
            fps: 1000.0 / mean,
            frame_ms,
            worst_ms: worst,
            low_1pct_fps: 1000.0 / slow.max(0.001),
            stability,
            cpu_ms: sum_cpu / n,
            gpu_ms: sum_gpu / n,
        });
        self.since_cached = 0;
    }
    pub fn summary(&self) -> Option<FrameSummary> {
        self.cached
    }
}

/// The game's side of the numbers, gathered each frame (game/perf.rs).
#[derive(Clone, Debug, Default)]
pub struct StatsView {
    pub frames: Option<FrameSummary>,
    pub system: SystemSample,
    /// Device memory the backend's allocator holds (Vulkan): allocated and reserved.
    pub gpu_allocated: Option<u64>,
    pub gpu_reserved: Option<u64>,
    pub chunks: usize,
    pub meshed_sections: u64,
    /// Columns waiting for a worker, and sections being meshed.
    pub streaming_queue: usize,
    pub meshing: usize,
    pub pending_uploads: usize,
    pub draw_calls: usize,
    pub drawn_sections: usize,
    pub render_distance: i32,
    pub backend: String,
    pub gpu: String,
    /// The active Performance Center profile, already translated.
    pub profile: String,
}

const GOOD: u32 = color::hex(0x7ed69a, 255);
const FAIR: u32 = color::hex(0xf0c860, 255);
const BAD: u32 = color::hex(0xf06a5a, 255);

fn mb(bytes: Option<u64>) -> String {
    bytes.map_or_else(|| "-".into(), |b| format!("{}", b / (1024 * 1024)))
}

fn celsius(c: Option<f32>) -> String {
    c.map_or_else(|| "-".into(), |c| format!("{c:.0}°C"))
}

impl StatsView {
    /// The panel's lines and their colours.
    pub fn lines(&self) -> Vec<(String, u32)> {
        let s = &self.system;
        let mut lines = Vec::new();
        match self.frames {
            Some(f) => {
                let tint = if f.fps >= 55.0 {
                    GOOD
                } else if f.fps >= 30.0 {
                    FAIR
                } else {
                    BAD
                };
                lines.push((
                    format!(
                        "{:.0} fps now   {:.0} fps avg   1% low {:.0} fps",
                        f.current_fps, f.fps, f.low_1pct_fps
                    ),
                    tint,
                ));
                lines.push((
                    format!(
                        "frame {:.1} ms   stable {:.0}%   worst {:.1} ms",
                        f.frame_ms, f.stability, f.worst_ms
                    ),
                    color::text(),
                ));
                lines.push((
                    format!("cpu {:.1} ms   gpu {:.1} ms", f.cpu_ms, f.gpu_ms),
                    color::text(),
                ));
            }
            None => lines.push(("no frames yet".into(), color::MUTED)),
        }
        lines.push((
            format!(
                "RAM rss {} MB   pss {} MB   heap {} MB",
                mb(s.rss_bytes),
                mb(s.pss_bytes),
                mb(s.heap_bytes)
            ),
            color::text(),
        ));
        lines.push((
            format!(
                "GPU memory {} MB in use, {} MB reserved",
                mb(self.gpu_allocated),
                mb(self.gpu_reserved)
            ),
            color::text(),
        ));
        lines.push((
            format!(
                "chunks {}   meshed {}   queue {}   meshing {}   uploads {}",
                self.chunks,
                self.meshed_sections,
                self.streaming_queue,
                self.meshing,
                self.pending_uploads
            ),
            color::text(),
        ));
        lines.push((
            format!(
                "draw calls {} ({} sections)",
                self.draw_calls, self.drawn_sections
            ),
            color::text(),
        ));
        let clock = s
            .cpu_mhz
            .map_or_else(String::new, |[cur, max]| format!("   cpu {cur}/{max} MHz"));
        lines.push((
            format!(
                "temp cpu {}  gpu {}  battery {}{clock}",
                celsius(s.cpu_celsius),
                celsius(s.gpu_celsius),
                celsius(s.battery_celsius)
            ),
            color::text(),
        ));
        let thermal = match s.thermal_status {
            Some(status) => {
                let headroom = s
                    .thermal_headroom
                    .map_or_else(String::new, |h| format!("   headroom {h:.2}"));
                let tint = match status {
                    0 => GOOD,
                    1 | 2 => FAIR,
                    _ => BAD,
                };
                (format!("thermal {}{headroom}", thermal_name(status)), tint)
            }
            None => ("thermal -".into(), color::MUTED),
        };
        lines.push(thermal);
        if !self.profile.is_empty() {
            lines.push((format!("profile {}", self.profile), color::text()));
        }
        lines.push((
            format!(
                "render distance {}   {} · {}",
                self.render_distance, self.backend, self.gpu
            ),
            color::MUTED,
        ));
        lines
    }

    /// The panel at the top left, under the other overlays.
    pub fn draw(&self, ui: &mut Ui) {
        let lines = self.lines();
        let (size, step, pad) = (10.0, 13.0, 6.0);
        let width = lines
            .iter()
            .map(|(l, _)| ui.measure(Face::Regular, size, l))
            .fold(0.0, f32::max)
            + 2.0 * pad;
        let height = lines.len() as f32 * step + 2.0 * pad - 3.0;
        ui.rounded(
            6.0,
            6.0,
            width,
            height,
            6.0,
            color::with_alpha(color::bg(), 0.72),
        );
        for (i, (line, tint)) in lines.iter().enumerate() {
            ui.text(
                Face::Regular,
                size,
                6.0 + pad,
                6.0 + pad + i as f32 * step,
                *tint,
                line,
            );
        }
    }

    /// `sunrise-ctl perf`.
    pub fn json(&self) -> Value {
        let s = &self.system;
        json!({
            "fps_now": self.frames.map(|f| f.current_fps),
            "fps": self.frames.map(|f| f.fps),
            "frame_ms": self.frames.map(|f| f.frame_ms),
            "worst_ms": self.frames.map(|f| f.worst_ms),
            "low_1pct_fps": self.frames.map(|f| f.low_1pct_fps),
            "stability": self.frames.map(|f| f.stability),
            "cpu_ms": self.frames.map(|f| f.cpu_ms),
            "gpu_ms": self.frames.map(|f| f.gpu_ms),
            "profile": self.profile,
            "memory": {
                "rss_bytes": s.rss_bytes,
                "pss_bytes": s.pss_bytes,
                "heap_bytes": s.heap_bytes,
                "gpu_allocated_bytes": self.gpu_allocated,
                "gpu_reserved_bytes": self.gpu_reserved,
            },
            "world": {
                "chunks": self.chunks,
                "meshed_sections": self.meshed_sections,
                "streaming_queue": self.streaming_queue,
                "meshing": self.meshing,
                "pending_uploads": self.pending_uploads,
                "draw_calls": self.draw_calls,
                "drawn_sections": self.drawn_sections,
                "render_distance": self.render_distance,
            },
            "thermal": {
                "status": s.thermal_status.map(thermal_name),
                "headroom": s.thermal_headroom,
                "cpu_celsius": s.cpu_celsius,
                "gpu_celsius": s.gpu_celsius,
                "battery_celsius": s.battery_celsius,
                "cpu_mhz": s.cpu_mhz,
            },
            "backend": self.backend,
            "gpu": self.gpu,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_numbers_read_as_dashes_and_known_ones_in_units() {
        let mut view = StatsView {
            render_distance: 8,
            backend: "Vulkan".into(),
            gpu: "Adreno (TM) 740".into(),
            ..Default::default()
        };
        let lines = view.lines();
        assert_eq!(lines[0].0, "no frames yet");
        assert!(
            lines
                .iter()
                .any(|(l, _)| l == "RAM rss - MB   pss - MB   heap - MB")
        );
        assert!(lines.iter().any(|(l, _)| l == "thermal -"));
        view.profile = "Balanced".into();
        view.frames = Some(FrameSummary {
            current_fps: 61.0,
            fps: 59.6,
            frame_ms: 16.8,
            worst_ms: 40.2,
            low_1pct_fps: 31.0,
            stability: 88.0,
            cpu_ms: 4.9,
            gpu_ms: 11.7,
        });
        view.system = SystemSample {
            rss_bytes: Some(828 * 1024 * 1024),
            thermal_status: Some(2),
            thermal_headroom: Some(0.81),
            cpu_celsius: Some(54.4),
            cpu_mhz: Some([864, 3187]),
            ..Default::default()
        };
        let lines = view.lines();
        assert_eq!(
            lines[0],
            ("61 fps now   60 fps avg   1% low 31 fps".into(), GOOD)
        );
        assert_eq!(
            lines[1],
            ("frame 16.8 ms   stable 88%   worst 40.2 ms".into(), color::text())
        );
        assert!(lines.iter().any(|(l, _)| l == "profile Balanced"));
        assert!(lines.iter().any(|(l, _)| l.starts_with("RAM rss 828 MB")));
        assert!(
            lines
                .iter()
                .any(|(l, _)| l == "temp cpu 54°C  gpu -  battery -   cpu 864/3187 MHz")
        );
        assert!(lines.contains(&("thermal moderate   headroom 0.81".into(), FAIR)));
        let json = view.json();
        assert_eq!(json["thermal"]["status"], "moderate");
        assert_eq!(json["world"]["render_distance"], 8);
        assert_eq!(json["stability"], 88.0);
        assert_eq!(json["fps_now"], 61.0);
        assert_eq!(json["profile"], "Balanced");
    }

    #[test]
    fn frames_cache_updates_and_measures_stability_without_reallocating() {
        let mut frames = Frames::default();
        assert!(frames.summary().is_none());
        for _ in 0..120 {
            frames.record(16.0, 4.0, Some(8.0));
        }
        let steady = frames.summary().unwrap();
        assert!((steady.fps - 62.5).abs() < 0.01);
        assert!((steady.stability - 100.0).abs() < 0.01);
        // A single slow frame lowers stability and the latest frame's speed, and the summary
        // refreshes at the first record (8 is the batch size).
        frames.record(64.0, 4.0, Some(8.0));
        let mixed = frames.summary().unwrap();
        assert!(mixed.stability < 100.0);
        assert!(mixed.current_fps < 20.0);
        assert!(mixed.fps > 60.0);
        // The sort buffer is reused, not dropped and rebuilt every summary.
        let cap = frames.scratch.capacity();
        for _ in 0..200 {
            frames.record(16.0, 4.0, None);
        }
        assert!(frames.scratch.capacity() >= cap);
    }
}
