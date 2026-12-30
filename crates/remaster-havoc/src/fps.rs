//! Ultra-lightweight framerate counter & optional 64-frame frametime graph HUD.
//!
//! Designed for near-zero runtime overhead:
//! - Fixed stack ring buffer (`64` samples, zero heap allocations per frame).
//! - O(1) running sum with periodic exact drift correction.
//! - Stack-only 1%-low (99th-percentile) frametime computation.
//! - 4 Hz throttled text formatting and cached `egui::Galley` reuse so font
//!   shaping runs at most 4 times per second instead of every frame.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Align2, Color32, CornerRadius, Galley, Id, LayerId, Order, Pos2, Rect, Stroke, StrokeKind, Vec2};

use crate::settings::DlssMode;
use crate::ui::theme::{body, semibold};

const WINDOW: usize = 64;
const REFRESH_INTERVAL: Duration = Duration::from_millis(250);
/// Vertical scale ceiling for the 64-frame frametime graph (30 FPS = full height).
const GRAPH_MAX_MS: f32 = 33.33;

/// Minimal-overhead rolling FPS & frametime tracker with cached glyph layout.
pub struct FpsCounter {
    samples: [f32; WINDOW],
    cursor: usize,
    count: usize,
    sum_s: f32,
    last_frame: Option<Instant>,
    last_refresh: Option<Instant>,
    cached_fps: f32,
    cached_ms: f32,
    cached_tag: &'static str,
    cached_mode_graph: bool,
    text_buf: String,
    low_buf: String,
    footer_buf: String,
    cached_gpu: String,
    cached_res: Option<(u32, u32)>,
    cached_galley: Option<Arc<Galley>>,
    cached_low_galley: Option<Arc<Galley>>,
    cached_footer_galley: Option<Arc<Galley>>,
    cached_hint_galley: Option<Arc<Galley>>,
    cached_ref_60_galley: Option<Arc<Galley>>,
    cached_ref_120_galley: Option<Arc<Galley>>,
    cached_pixels_per_point: f32,
    cached_color: Color32,
    cached_low_color: Color32,
}

impl Default for FpsCounter {
    fn default() -> Self {
        Self::new()
    }
}

impl FpsCounter {
    pub fn new() -> Self {
        Self {
            samples: [0.0; WINDOW],
            cursor: 0,
            count: 0,
            sum_s: 0.0,
            last_frame: None,
            last_refresh: None,
            cached_fps: 0.0,
            cached_ms: 0.0,
            cached_tag: "",
            cached_mode_graph: false,
            text_buf: String::with_capacity(40),
            low_buf: String::with_capacity(20),
            footer_buf: String::with_capacity(48),
            cached_gpu: String::new(),
            cached_res: None,
            cached_galley: None,
            cached_low_galley: None,
            cached_footer_galley: None,
            cached_hint_galley: None,
            cached_ref_60_galley: None,
            cached_ref_120_galley: None,
            cached_pixels_per_point: 0.0,
            cached_color: Color32::from_rgb(132, 240, 174),
            cached_low_color: Color32::from_rgb(164, 176, 200),
        }
    }

    /// Records the arrival of a new frame. Zero allocations, O(1) work.
    #[inline]
    pub fn tick(&mut self, now: Instant) {
        if let Some(prev) = self.last_frame {
            let dt = now.saturating_duration_since(prev).as_secs_f32().clamp(0.0001, 0.5);
            self.push_dt(dt);
        }
        self.last_frame = Some(now);
    }

    /// Pushes a raw frame delta in seconds (exposed for deterministic unit tests).
    #[inline]
    pub fn push_dt(&mut self, dt_s: f32) {
        let dt = dt_s.clamp(0.0001, 0.5);
        if self.count < WINDOW {
            self.samples[self.cursor] = dt;
            self.sum_s += dt;
            self.count += 1;
        } else {
            let old = self.samples[self.cursor];
            self.samples[self.cursor] = dt;
            self.sum_s += dt - old;
        }
        self.cursor = (self.cursor + 1) % WINDOW;
        // Exact resync once per full ring wrap prevents any floating-point drift.
        if self.cursor == 0 && self.count == WINDOW {
            self.sum_s = self.samples.iter().copied().sum();
        }
    }

    /// Current smoothed frames per second and frame time in milliseconds.
    #[inline]
    pub fn metrics(&self) -> (f32, f32) {
        if self.count == 0 || self.sum_s <= 1e-6 {
            return (0.0, 0.0);
        }
        let avg_s = self.sum_s / self.count as f32;
        (1.0 / avg_s, avg_s * 1000.0)
    }

    /// 1%-low (99th-percentile slowest) frametime in milliseconds computed from
    /// the rolling stack ring buffer with zero heap allocations.
    #[inline]
    pub fn one_percent_low_ms(&self) -> f32 {
        let n = self.count;
        if n == 0 {
            return 0.0;
        }
        let mut stack = [0.0f32; WINDOW];
        stack[..n].copy_from_slice(&self.samples[..n]);
        // Nearest-rank 99th-percentile index (equals the max for <= 100 samples).
        let idx = ((n * 99 + 99) / 100).saturating_sub(1).min(n - 1);
        let (_, &mut p99_s, _) = stack[..n].select_nth_unstable_by(idx, f32::total_cmp);
        p99_s * 1000.0
    }

    /// Draws the compact FPS pill on the foreground layer without allocating
    /// per-frame strings or re-shaping glyphs between 4 Hz refreshes.
    #[allow(dead_code)]
    pub fn draw(&mut self, ctx: &egui::Context, now: Instant, active_dlss: Option<DlssMode>) {
        self.draw_detailed(ctx, now, active_dlss, false, None, None);
    }

    /// Draws either the compact top-right FPS pill (`show_graph == false`) or an
    /// expanded performance card (`show_graph == true`) with 1%-low frametime,
    /// live 64-frame frametime sparkline, and GPU / render-resolution micro-line.
    pub fn draw_detailed(
        &mut self,
        ctx: &egui::Context,
        now: Instant,
        active_dlss: Option<DlssMode>,
        show_graph: bool,
        gpu_name: Option<&str>,
        render_res: Option<(u32, u32)>,
    ) {
        let tag = match active_dlss {
            Some(DlssMode::Dlaa) => " · DLAA",
            Some(DlssMode::Quality) => " · DLSS Q",
            Some(DlssMode::Balanced) => " · DLSS B",
            Some(DlssMode::Performance) => " · DLSS P",
            Some(DlssMode::UltraPerformance) => " · DLSS UP",
            Some(DlssMode::Off) | None => "",
        };

        let ppp = ctx.pixels_per_point();
        let ppp_changed = (self.cached_pixels_per_point - ppp).abs() > 0.001;
        let due = self.last_refresh.is_none_or(|t| now.saturating_duration_since(t) >= REFRESH_INTERVAL)
            || self.cached_tag != tag
            || self.cached_mode_graph != show_graph
            || self.cached_galley.is_none()
            || ppp_changed;

        let painter = ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("fps_hud")));

        if due {
            let (fps, ms) = self.metrics();
            let low_ms = if show_graph { self.one_percent_low_ms() } else { 0.0 };
            self.cached_fps = fps;
            self.cached_ms = ms;
            self.cached_tag = tag;
            self.cached_mode_graph = show_graph;
            self.last_refresh = Some(now);
            self.cached_pixels_per_point = ppp;
            if ppp_changed {
                self.cached_footer_galley = None;
                self.cached_hint_galley = None;
                self.cached_ref_60_galley = None;
                self.cached_ref_120_galley = None;
            }

            let color = if fps <= 0.5 || fps >= 55.0 {
                Color32::from_rgb(138, 242, 178)
            } else if fps >= 30.0 {
                Color32::from_rgb(250, 212, 118)
            } else {
                Color32::from_rgb(252, 126, 120)
            };
            self.cached_color = color;

            self.text_buf.clear();
            if !show_graph {
                if fps > 0.5 {
                    let _ = write!(self.text_buf, "{:3.0} FPS  {:.1} ms{}", fps, ms, tag);
                } else {
                    let _ = write!(self.text_buf, "-- FPS{}", tag);
                }
                self.cached_galley = Some(painter.layout_no_wrap(
                    self.text_buf.clone(),
                    semibold(13.5),
                    color,
                ));
            } else {
                if fps > 0.5 {
                    let _ = write!(self.text_buf, "{:3.0} FPS · {:.1} ms{}", fps, ms, tag);
                } else {
                    let _ = write!(self.text_buf, "-- FPS{}", tag);
                }
                self.cached_galley = Some(painter.layout_no_wrap(
                    self.text_buf.clone(),
                    semibold(12.0),
                    color,
                ));

                self.low_buf.clear();
                if low_ms > 0.05 {
                    let _ = write!(self.low_buf, "low {:.1} ms", low_ms);
                } else {
                    self.low_buf.push_str("low --");
                }
                let low_color = if low_ms <= 0.05 || low_ms <= 10.0 {
                    Color32::from_rgb(168, 178, 202)
                } else if low_ms <= 18.0 {
                    Color32::from_rgb(250, 208, 118)
                } else {
                    Color32::from_rgb(252, 124, 122)
                };
                self.cached_low_color = low_color;
                self.cached_low_galley = Some(painter.layout_no_wrap(
                    self.low_buf.clone(),
                    body(11.0),
                    low_color,
                ));

                if self.cached_hint_galley.is_none() || ppp_changed {
                    self.cached_hint_galley = Some(painter.layout_no_wrap(
                        "Shift+F3".to_owned(),
                        body(10.0),
                        Color32::from_rgb(122, 130, 152),
                    ));
                }
                if self.cached_ref_60_galley.is_none() || ppp_changed {
                    self.cached_ref_60_galley = Some(painter.layout_no_wrap(
                        "16.6".to_owned(),
                        body(8.5),
                        Color32::from_rgba_unmultiplied(250, 212, 118, 115),
                    ));
                }
                if self.cached_ref_120_galley.is_none() || ppp_changed {
                    self.cached_ref_120_galley = Some(painter.layout_no_wrap(
                        "8.3".to_owned(),
                        body(8.5),
                        Color32::from_rgba_unmultiplied(138, 242, 178, 105),
                    ));
                }
            }
        }

        if !show_graph {
            let Some(galley) = self.cached_galley.as_ref() else { return };
            let screen = ctx.content_rect();
            let pad = Vec2::new(9.0, 4.5);
            let box_size = galley.size() + pad * 2.0;
            let anchor = Align2::RIGHT_TOP.pos_in_rect(&screen.shrink(12.0));
            let rect = Rect::from_min_size(Pos2::new(anchor.x - box_size.x, anchor.y), box_size);

            painter.rect_filled(rect, CornerRadius::same(7), Color32::from_rgba_unmultiplied(10, 12, 20, 172));
            painter.rect_stroke(
                rect,
                CornerRadius::same(7),
                Stroke::new(1.0, self.cached_color.gamma_multiply(0.32)),
                StrokeKind::Inside,
            );
            painter.galley(rect.min + pad, Arc::clone(galley), self.cached_color);
            return;
        }

        let gpu_raw = gpu_name.unwrap_or("");
        if self.cached_footer_galley.is_none()
            || self.cached_gpu.as_str() != gpu_raw
            || self.cached_res != render_res
            || ppp_changed
        {
            self.cached_gpu.clear();
            self.cached_gpu.push_str(gpu_raw);
            self.cached_res = render_res;
            self.footer_buf.clear();
            let short_gpu = shorten_gpu_name(gpu_raw);
            if !short_gpu.is_empty() {
                append_truncated(&mut self.footer_buf, short_gpu, 18);
            }
            if let Some((w, h)) = render_res {
                if !self.footer_buf.is_empty() {
                    self.footer_buf.push_str(" · ");
                }
                let _ = write!(self.footer_buf, "{}×{}", w, h);
            }
            if self.footer_buf.is_empty() {
                self.footer_buf.push_str("64-frame frametime");
            }
            self.cached_footer_galley = Some(painter.layout_no_wrap(
                self.footer_buf.clone(),
                body(10.5),
                Color32::from_rgb(168, 176, 198),
            ));
        }

        let (Some(top_galley), Some(low_galley), Some(footer_galley), Some(hint_galley)) = (
            self.cached_galley.as_ref(),
            self.cached_low_galley.as_ref(),
            self.cached_footer_galley.as_ref(),
            self.cached_hint_galley.as_ref(),
        ) else {
            return;
        };

        let pad_x = 10.0;
        let pad_y = 7.0;
        let gap_y = 5.0;
        let graph_h = 42.0;

        let top_h = top_galley.size().y.max(low_galley.size().y);
        let bottom_h = footer_galley.size().y.max(hint_galley.size().y);
        let top_row_w = top_galley.size().x + 10.0 + low_galley.size().x;
        let bottom_row_w = footer_galley.size().x + 10.0 + hint_galley.size().x;
        let card_w = 236.0f32
            .max(top_row_w + pad_x * 2.0)
            .max(bottom_row_w + pad_x * 2.0);
        let card_h = pad_y * 2.0 + top_h + gap_y + graph_h + gap_y + bottom_h;

        let screen = ctx.content_rect();
        let anchor = Align2::RIGHT_TOP.pos_in_rect(&screen.shrink(12.0));
        let rect = Rect::from_min_size(Pos2::new(anchor.x - card_w, anchor.y), Vec2::new(card_w, card_h));

        painter.rect_filled(rect, CornerRadius::same(9), Color32::from_rgba_unmultiplied(10, 12, 20, 196));
        painter.rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.0, self.cached_color.gamma_multiply(0.36)),
            StrokeKind::Inside,
        );

        // Top line: FPS · ms (+ DLSS badge) on left, 1% low on right.
        let top_y = rect.top() + pad_y;
        painter.galley(
            Pos2::new(rect.left() + pad_x, top_y + (top_h - top_galley.size().y) * 0.5),
            Arc::clone(top_galley),
            self.cached_color,
        );
        painter.galley(
            Pos2::new(rect.right() - pad_x - low_galley.size().x, top_y + (top_h - low_galley.size().y) * 0.5),
            Arc::clone(low_galley),
            self.cached_low_color,
        );

        // Middle: 64-frame frametime bar + polyline sparkline.
        let graph_rect = Rect::from_min_size(
            Pos2::new(rect.left() + pad_x, top_y + top_h + gap_y),
            Vec2::new(card_w - pad_x * 2.0, graph_h),
        );
        painter.rect_filled(graph_rect, CornerRadius::same(5), Color32::from_rgba_unmultiplied(6, 8, 15, 178));
        painter.rect_stroke(
            graph_rect,
            CornerRadius::same(5),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 20)),
            StrokeKind::Inside,
        );

        let plot = graph_rect.shrink2(Vec2::new(3.0, 2.5));
        let y_for_ms = |ms: f32| -> f32 {
            let frac = (ms / GRAPH_MAX_MS).clamp(0.0, 1.0);
            plot.bottom() - frac * plot.height()
        };

        // Subtle horizontal reference lines at 8.3 ms (120 FPS) and 16.6 ms (60 FPS).
        let y_120 = y_for_ms(8.333);
        let y_60 = y_for_ms(16.667);
        painter.line_segment(
            [Pos2::new(plot.left(), y_120), Pos2::new(plot.right(), y_120)],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(138, 242, 178, 44)),
        );
        painter.line_segment(
            [Pos2::new(plot.left(), y_60), Pos2::new(plot.right(), y_60)],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(250, 212, 118, 52)),
        );

        if self.count > 0 {
            let step_x = plot.width() / WINDOW as f32;
            let bar_w = (step_x - 0.6).max(1.2);
            let oldest_idx = if self.count < WINDOW { 0 } else { self.cursor };
            let start_slot = WINDOW - self.count;
            let mut prev_pt: Option<Pos2> = None;

            for i in 0..self.count {
                let sample_ms = self.samples[(oldest_idx + i) % WINDOW] * 1000.0;
                let col = frametime_color(sample_ms);
                let slot = start_slot + i;
                let x_left = plot.left() + slot as f32 * step_x;
                let x_center = x_left + step_x * 0.5;
                let y_top = y_for_ms(sample_ms);

                let bar = Rect::from_min_max(
                    Pos2::new(x_left, y_top),
                    Pos2::new((x_left + bar_w).min(plot.right()), plot.bottom()),
                );
                painter.rect_filled(
                    bar,
                    CornerRadius::same(0),
                    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 96),
                );

                let pt = Pos2::new(x_center, y_top);
                if let Some(prev) = prev_pt {
                    painter.line_segment([prev, pt], Stroke::new(1.4, col));
                }
                prev_pt = Some(pt);
            }
        }

        if let Some(g60) = self.cached_ref_60_galley.as_ref() {
            painter.galley(
                Pos2::new(plot.right() - g60.size().x - 1.0, (y_60 - g60.size().y).max(plot.top())),
                Arc::clone(g60),
                Color32::from_rgba_unmultiplied(250, 212, 118, 115),
            );
        }
        if let Some(g120) = self.cached_ref_120_galley.as_ref() {
            painter.galley(
                Pos2::new(plot.right() - g120.size().x - 1.0, (y_120 - g120.size().y).max(plot.top())),
                Arc::clone(g120),
                Color32::from_rgba_unmultiplied(138, 242, 178, 105),
            );
        }

        // Bottom micro-line: truncated GPU name + render resolution + Shift+F3 hint.
        let bottom_y = graph_rect.bottom() + gap_y;
        painter.galley(
            Pos2::new(rect.left() + pad_x, bottom_y + (bottom_h - footer_galley.size().y) * 0.5),
            Arc::clone(footer_galley),
            Color32::from_rgb(168, 176, 198),
        );
        painter.galley(
            Pos2::new(rect.right() - pad_x - hint_galley.size().x, bottom_y + (bottom_h - hint_galley.size().y) * 0.5),
            Arc::clone(hint_galley),
            Color32::from_rgb(122, 130, 152),
        );
    }
}

#[inline]
fn frametime_color(ms: f32) -> Color32 {
    if ms <= 10.0 {
        Color32::from_rgb(106, 232, 162)
    } else if ms <= 18.0 {
        Color32::from_rgb(250, 206, 108)
    } else {
        Color32::from_rgb(248, 108, 114)
    }
}

fn shorten_gpu_name(raw: &str) -> &str {
    let trimmed = raw.trim();
    for prefix in ["NVIDIA GeForce ", "AMD Radeon(TM) ", "AMD Radeon ", "Intel(R) "] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            if !rest.is_empty() {
                return rest;
            }
        }
    }
    trimmed
}

fn append_truncated(dst: &mut String, text: &str, max_chars: usize) {
    if text.chars().count() <= max_chars {
        dst.push_str(text);
        return;
    }
    for ch in text.chars().take(max_chars.saturating_sub(1)) {
        dst.push(ch);
    }
    dst.push('…');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_computes_exact_average_without_drift() {
        let mut c = FpsCounter::new();
        assert_eq!(c.metrics(), (0.0, 0.0));
        for _ in 0..200 {
            c.push_dt(1.0 / 120.0);
        }
        let (fps, ms) = c.metrics();
        assert!((fps - 120.0).abs() < 0.05, "expected ~120 fps, got {fps}");
        assert!((ms - (1000.0 / 120.0)).abs() < 0.02, "expected ~8.33 ms, got {ms}");

        // Transition smoothly to 60 FPS after a full window of 60 FPS frames.
        for _ in 0..WINDOW {
            c.push_dt(1.0 / 60.0);
        }
        let (fps2, ms2) = c.metrics();
        assert!((fps2 - 60.0).abs() < 0.05, "expected ~60 fps, got {fps2}");
        assert!((ms2 - (1000.0 / 60.0)).abs() < 0.02, "expected ~16.67 ms, got {ms2}");
    }

    #[test]
    fn one_percent_low_captures_spikes_and_recovers_after_window() {
        let mut c = FpsCounter::new();
        assert_eq!(c.one_percent_low_ms(), 0.0);

        // Partial buffer before full 64-frame wrap.
        for _ in 0..10 {
            c.push_dt(0.010);
        }
        c.push_dt(0.025);
        assert!((c.one_percent_low_ms() - 25.0).abs() < 0.05);

        // Full 64-frame window: 63 steady 120 FPS frames + 1 hitch at 32 ms.
        let mut c2 = FpsCounter::new();
        for _ in 0..(WINDOW - 1) {
            c2.push_dt(1.0 / 120.0);
        }
        c2.push_dt(0.032);
        let (fps, avg_ms) = c2.metrics();
        let low_ms = c2.one_percent_low_ms();
        let expected_avg = ((WINDOW - 1) as f32 * (1000.0 / 120.0) + 32.0) / WINDOW as f32;
        assert!((avg_ms - expected_avg).abs() < 0.05, "avg_ms={avg_ms}, expected={expected_avg}");
        assert!((fps - 1000.0 / expected_avg).abs() < 0.2, "fps={fps}");
        assert!((low_ms - 32.0).abs() < 0.05, "expected 32.0 ms 1%-low spike, got {low_ms}");

        // Once 64 clean 120 FPS frames push the spike out of the ring, 1%-low returns to ~8.33 ms.
        for _ in 0..WINDOW {
            c2.push_dt(1.0 / 120.0);
        }
        assert!(
            (c2.one_percent_low_ms() - (1000.0 / 120.0)).abs() < 0.05,
            "expected ~8.33 ms after spike ages out, got {}",
            c2.one_percent_low_ms()
        );
    }
}
