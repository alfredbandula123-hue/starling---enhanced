//! Starling's part of batch.rs, out of Sunrise's file (tools/starling/move_out.py): what Starling
//! adds there lives here, so a sync with Sunrise meets only the `mod` line.
#![allow(clippy::wildcard_imports)]

#[allow(unused_imports)]
use super::*;

/// Which take of a letter a hand-written font draws at the `i`th character of text at `x, y`:
/// the same each frame for text that stays put.
pub(in super::super) fn take_seed(x: f32, y: f32, i: usize) -> u32 {
    let mut h = (x.round() as i32 as u32).wrapping_mul(0x9e37_79b9)
        ^ (y.round() as i32 as u32).wrapping_mul(0x85eb_ca6b)
        ^ (i as u32).wrapping_mul(0xc2b2_ae35);
    h ^= h >> 15;
    h.wrapping_mul(0x2c1b_3c6d) >> 7
}

/// The batch's view before [`HudBatch::begin_ui_scale`], to give back when it ends.
#[derive(Clone, Copy, Debug)]
pub struct UiScaleView {
    scale: f32,
    width: f32,
    height: f32,
}

impl HudBatch {
    /// Enhanced A3 Independent GUI Scaling: starts drawing one interface in its own GUI scale.
    /// `factor` is its size against the normal size (`1.0` = unchanged). The interface is laid
    /// out in a view `factor` times finer, with `scale` raised to match, so its own layout keeps
    /// its edges and centre; [`Self::end_ui_scale`] puts the geometry back into this batch's
    /// normal GUI pixels. Depth clips are made with the raised scale, so they already match.
    pub fn begin_ui_scale(&mut self, factor: f32) -> UiScaleView {
        let saved = UiScaleView {
            scale: self.scale,
            width: self.width,
            height: self.height,
        };
        if factor != 1.0 {
            self.scale *= factor;
            self.width /= factor;
            self.height /= factor;
        }
        saved
    }
    /// Ends the interface scale begun at `start`, scaling the vertices and scissors drawn since
    /// back into the batch's own GUI pixels and giving the saved view back.
    pub fn end_ui_scale(&mut self, start: usize, saved: UiScaleView, factor: f32) {
        if factor == 1.0 {
            return;
        }
        self.scale_since(start, 0.0, 0.0, factor, factor);
        self.scale = saved.scale;
        self.width = saved.width;
        self.height = saved.height;
    }
    /// Scales the draws since `start` about `(cx, cy)` in the batch's own GUI pixels, and the
    /// depth/scissor rectangles of those draws with them (they are kept in device pixels).
    pub fn scale_ui_since(&mut self, start: usize, cx: f32, cy: f32, sx: f32, sy: f32) {
        if sx == 1.0 && sy == 1.0 {
            return;
        }
        self.scale_since(start, cx, cy, sx, sy);
        let inv = 1.0 / self.scale.max(f32::EPSILON);
        for (range, blend) in &mut self.blends {
            if (range.start as usize) < start {
                continue;
            }
            if let Blend::Depth(rect) | Blend::DepthGlint(rect) = blend {
                let [x, y, w, h] = *rect;
                if w == 0 || h == 0 {
                    continue;
                }
                let x0 = x as f32 * inv;
                let y0 = y as f32 * inv;
                let x1 = (x + w) as f32 * inv;
                let y1 = (y + h) as f32 * inv;
                let map = |px: f32, py: f32| {
                    [cx + (px - cx) * sx, cy + (py - cy) * sy]
                };
                let [ax, ay] = map(x0, y0);
                let [bx, by] = map(x1, y1);
                let l = (ax.min(bx) * self.scale).max(0.0).floor() as u32;
                let t = (ay.min(by) * self.scale).max(0.0).floor() as u32;
                let r = (ax.max(bx) * self.scale).max(0.0).ceil() as u32;
                let b = (ay.max(by) * self.scale).max(0.0).ceil() as u32;
                *rect = [l, t, r.saturating_sub(l), b.saturating_sub(t)];
            }
        }
    }
    /// Moves the draws since `start` by `(dx, dy)` GUI pixels, with their scissors and depth
    /// rectangles, after a scale about an anchor.
    pub fn translate_ui_since(&mut self, start: usize, dx: f32, dy: f32) {
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        for v in &mut self.vertices[start..] {
            v.pos[0] += dx;
            v.pos[1] += dy;
        }
        let start32 = start as u32;
        for (range, rect) in &mut self.scissors {
            if range.start >= start32 {
                rect[0] += dx;
                rect[1] += dy;
                rect[2] += dx;
                rect[3] += dy;
            }
        }
        let dx = (dx * self.scale).round() as i32;
        let dy = (dy * self.scale).round() as i32;
        for (range, blend) in &mut self.blends {
            if (range.start as usize) < start {
                continue;
            }
            if let Blend::Depth(rect) | Blend::DepthGlint(rect) = blend {
                rect[0] = rect[0].saturating_add_signed(dx);
                rect[1] = rect[1].saturating_add_signed(dy);
            }
        }
    }
    /// Starling: the one-argument constructor native mods made for Sunrise before each view had
    /// its own scale settings, laid out with the last batch's (`HudBatch::new`); auto before any.
    /// `native_mod_adapt.py` points their `HudBatch::new(size)` here.
    pub fn new_old(window: [u32; 2]) -> Self {
        let bits = LAST_GUI_SCALE.load(std::sync::atomic::Ordering::Relaxed);
        Self::new(
            window,
            GuiScale {
                requested: bits & 0x7fff_ffff,
                unicode: bits >> 31 == 1,
            },
        )
    }
}

/// Starling: the scale inputs of the last batch laid out (`HudBatch::new`), the requested scale in
/// the low bits and Force Unicode in the top one, for [`HudBatch::new_old`].
pub(super) static LAST_GUI_SCALE: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);
