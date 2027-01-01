//! Enhanced A3: shared appearance settings and drawing for player-created quick
//! buttons. Pause-menu preset looks and inventory quick control looks are stored
//! separately by their own modules; this file only holds the shape, palettes and
//! drawing code.
use serde::{Deserialize, Serialize};
use sunrise_client::hud::{HudAtlas, HudBatch, rgba};
use sunrise_game_data::{lang, text::Text};

pub(in crate::game) const STYLE_MINECRAFT: u8 = 0;
pub(in crate::game) const STYLE_GOY: u8 = 1;

/// Colors are stored as `0xRRGGBBAA`.
const fn color(r: u8, g: u8, b: u8, a: u8) -> u32 {
    (r as u32) << 24 | (g as u32) << 16 | (b as u32) << 8 | a as u32
}

pub(in crate::game) const BG_PALETTE: [u32; 8] = [
    color(108, 108, 108, 255), // Minecraft grey
    color(78, 82, 90, 220),    // muted grey
    color(44, 48, 58, 235),    // dark slate
    color(92, 62, 54, 235),    // brown
    color(54, 82, 62, 235),    // green
    color(54, 66, 104, 235),   // blue
    color(98, 58, 84, 235),    // purple
    color(120, 96, 42, 235),   // gold
];

pub(in crate::game) const BORDER_PALETTE: [u32; 8] = [
    color(32, 32, 32, 255),    // black
    color(0, 0, 0, 200),       // dark outline
    color(180, 180, 180, 255), // light grey
    color(240, 240, 240, 255), // white
    color(214, 178, 90, 255),  // gold
    color(158, 72, 58, 255),   // brick
    color(72, 140, 82, 255),   // green
    color(76, 104, 170, 255),  // blue
];

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub(in crate::game) struct QuickLook {
    /// [`STYLE_MINECRAFT`] or [`STYLE_GOY`].
    pub style: u8,
    pub bg: u32,
    pub border: u32,
    /// Button width in GUI pixels.
    pub width: f32,
    /// Button height in GUI pixels.
    pub height: f32,
    /// Text scale (1.0 is the normal font size).
    pub text_size: f32,
    /// Pause-screen position in GUI pixels. A negative value keeps the default
    /// left-column place of that preset.
    pub x: f32,
    pub y: f32,
}

impl Default for QuickLook {
    fn default() -> Self {
        Self {
            style: STYLE_GOY,
            bg: BG_PALETTE[1],
            border: BORDER_PALETTE[1],
            width: 110.0,
            height: 20.0,
            text_size: 1.0,
            x: -1.0,
            y: -1.0,
        }
    }
}

impl QuickLook {
    pub fn sanitize(&mut self) {
        if self.style > STYLE_GOY {
            self.style = STYLE_MINECRAFT;
        }
        self.width = if self.width.is_finite() {
            self.width.clamp(40.0, 260.0)
        } else {
            110.0
        };
        self.height = if self.height.is_finite() {
            self.height.clamp(16.0, 60.0)
        } else {
            20.0
        };
        self.text_size = if self.text_size.is_finite() {
            self.text_size.clamp(0.6, 1.8)
        } else {
            1.0
        };
        if self.bg == 0 {
            self.bg = BG_PALETTE[1];
        }
        if self.border == 0 {
            self.border = BORDER_PALETTE[1];
        }
        if !self.x.is_finite() || self.x < -1.0 {
            self.x = -1.0;
        }
        if !self.y.is_finite() || self.y < -1.0 {
            self.y = -1.0;
        }
    }

    /// True when the player saved an explicit pause-screen position.
    pub fn has_position(&self) -> bool {
        self.x >= 0.0 && self.y >= 0.0
    }

    /// Keeps the button inside the screen and above the position-editor bar.
    pub fn clamp_to_screen(&mut self, w: f32, h: f32, top: f32) {
        self.sanitize();
        let max_w = (w - 4.0).max(40.0);
        let max_h = (h - top - 2.0).max(16.0);
        self.width = self.width.min(max_w);
        self.height = self.height.min(max_h);
        self.x = self.x.clamp(2.0, (w - self.width - 2.0).max(2.0));
        self.y = self.y.clamp(top, (h - self.height - 2.0).max(top));
    }
}

fn channel(color: u32, shift: u32) -> u8 {
    ((color >> shift) & 0xff) as u8
}

fn batch_color(color: u32, dim: bool) -> u32 {
    let (mut r, mut g, mut b, a) = (
        channel(color, 24),
        channel(color, 16),
        channel(color, 8),
        channel(color, 0),
    );
    if dim {
        r = r.saturating_sub(24);
        g = g.saturating_sub(24);
        b = b.saturating_sub(24);
    }
    rgba(r, g, b, a)
}

fn outline_color(color: u32, alpha: u8) -> u32 {
    rgba(
        channel(color, 24),
        channel(color, 16),
        channel(color, 8),
        alpha,
    )
}

/// Draws one customized quick button in `rect`. `label` is already fitted by
/// the caller to the button's width.
pub(in crate::game) fn draw_quick_button(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    rect: [f32; 4],
    label: &str,
    look: QuickLook,
    hover: bool,
    selected: bool,
) {
    let [x, y, w, h] = rect;
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let mut look = look;
    look.sanitize();
    let fill = batch_color(look.bg, hover);
    let border = if selected {
        rgba(255, 238, 150, 255)
    } else {
        batch_color(look.border, false)
    };
    match look.style {
        STYLE_MINECRAFT => {
            // Minecraft menu button: dark outer frame, stone face, light top and
            // left bevel, dark bottom and right bevel.
            batch.fill(atlas, x, y, w, h, border);
            let inner = rgba(
                channel(look.bg, 24),
                channel(look.bg, 16),
                channel(look.bg, 8),
                channel(look.bg, 0).max(235),
            );
            batch.fill(atlas, x + 1.0, y + 1.0, w - 2.0, h - 2.0, inner);
            if fill != inner {
                batch.fill(atlas, x + 1.0, y + 1.0, w - 2.0, h - 2.0, fill);
            }
            let light = rgba(255, 255, 255, 55);
            let shade = rgba(0, 0, 0, 80);
            batch.fill(atlas, x + 1.0, y + 1.0, w - 2.0, 1.0, light);
            batch.fill(atlas, x + 1.0, y + 1.0, 1.0, h - 2.0, light);
            batch.fill(atlas, x + 1.0, y + h - 2.0, w - 2.0, 1.0, shade);
            batch.fill(atlas, x + w - 2.0, y + 1.0, 1.0, h - 2.0, shade);
        }
        _ => {
            // Flat muted plate with a dark outline.
            batch.fill(atlas, x, y, w, h, fill);
            let edge = if look.border == BORDER_PALETTE[1] {
                outline_color(look.border, channel(look.border, 0).max(200))
            } else {
                border
            };
            batch.fill(atlas, x, y, w, 1.0, edge);
            batch.fill(atlas, x, y + h - 1.0, w, 1.0, edge);
            batch.fill(atlas, x, y, 1.0, h, edge);
            batch.fill(atlas, x + w - 1.0, y, 1.0, h, edge);
            if selected {
                batch.fill(
                    atlas,
                    x + 1.0,
                    y + 1.0,
                    w - 2.0,
                    1.0,
                    rgba(255, 238, 150, 160),
                );
            }
        }
    }
    let fit = atlas.font.fit(label, (w - 6.0).max(4.0));
    let shown: String = if fit >= label.chars().count() {
        label.to_owned()
    } else if fit <= 2 {
        label.chars().take(fit).collect()
    } else {
        let mut s: String = label.chars().take(fit - 2).collect();
        s.push_str("..");
        s
    };
    let text = Text::literal(shown.as_str());
    let tw = atlas.font.width_text(&text) * look.text_size;
    let tx = x + ((w - tw) * 0.5).floor().max(1.0);
    let ty = y + ((h - 9.0 * look.text_size) * 0.5).floor().max(0.0);
    sunrise_client::ui::text_scaled(
        batch,
        atlas,
        &text,
        tx,
        ty,
        look.text_size,
        rgba(240, 242, 248, 255),
    );
}

/// What the Look editor shows below the two color rows. Both are optional:
/// the pause preset editor shows Position and Auto-close; the inventory Look
/// preview shows only colors and the preview button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::game) struct LookEditorOptions {
    pub position: bool,
    pub auto_close: bool,
}

#[derive(Clone, Debug)]
pub(in crate::game) struct LookEditorLayout {
    pub modal: [f32; 4],
    pub preview: [f32; 4],
    pub bg: Vec<[f32; 4]>,
    pub border: Vec<[f32; 4]>,
    pub position: Option<[f32; 4]>,
    pub auto_close: Option<[f32; 4]>,
    pub save: [f32; 4],
    pub cancel: [f32; 4],
}

pub(in crate::game) fn look_editor_layout(
    w: f32,
    h: f32,
    opts: LookEditorOptions,
) -> LookEditorLayout {
    let options = usize::from(opts.position) + usize::from(opts.auto_close);
    let mw = (w - 12.0).clamp(250.0, 340.0);
    let option_h: f32 = if options > 0 { 24.0 } else { 0.0 };
    let mh = (136.0 + option_h).min((h - 8.0).max(120.0)).max(136.0);
    let mx = ((w - mw) * 0.5).floor();
    let my = ((h - mh) * 0.5).floor().max(2.0);
    let field_x = mx + 8.0;
    let field_w = (mw - 16.0).max(60.0);
    let gap = 4.0;
    let half_w = ((field_w - gap) * 0.5).max(20.0);
    let y0 = my + 22.0;
    let preview = [field_x, y0, field_w, 24.0];
    let sw = 16.0;
    let sw_gap = ((field_w - BG_PALETTE.len() as f32 * sw)
        / (BG_PALETTE.len().saturating_sub(1) as f32))
        .clamp(2.0, 8.0);
    let bg_y = y0 + 29.0;
    let border_y = bg_y + 20.0;
    let palette = |y: f32| -> Vec<[f32; 4]> {
        (0..BG_PALETTE.len())
            .map(|i| [field_x + i as f32 * (sw + sw_gap), y, sw, 14.0])
            .collect()
    };
    let bg = palette(bg_y);
    let border = palette(border_y);
    let option_y = border_y + 20.0;
    let (position, auto_close) = match (opts.position, opts.auto_close) {
        (true, true) => (
            Some([field_x, option_y, half_w, 18.0]),
            Some([field_x + half_w + gap, option_y, half_w, 18.0]),
        ),
        (true, false) => (Some([field_x, option_y, field_w, 18.0]), None),
        (false, true) => (None, Some([field_x, option_y, field_w, 18.0])),
        (false, false) => (None, None),
    };
    let bottom = my + mh - 23.0;
    LookEditorLayout {
        modal: [mx, my, mw, mh],
        preview,
        bg,
        border,
        position,
        auto_close,
        save: [field_x, bottom, half_w, 18.0],
        cancel: [field_x + half_w + gap, bottom, half_w, 18.0],
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::game) enum LookAction {
    Background(usize),
    Border(usize),
    Position,
    ToggleAutoClose,
    Save,
    Cancel,
}

fn inside(cursor: (f32, f32), rect: [f32; 4]) -> bool {
    sunrise_client::ui::hovered(cursor, rect[0], rect[1], rect[2], rect[3])
}

pub(in crate::game) fn look_editor_click(
    layout: &LookEditorLayout,
    cursor: (f32, f32),
) -> Option<LookAction> {
    for (i, rect) in layout.bg.iter().enumerate() {
        if inside(cursor, *rect) {
            return Some(LookAction::Background(i));
        }
    }
    for (i, rect) in layout.border.iter().enumerate() {
        if inside(cursor, *rect) {
            return Some(LookAction::Border(i));
        }
    }
    if layout.position.is_some_and(|rect| inside(cursor, rect)) {
        return Some(LookAction::Position);
    }
    if layout.auto_close.is_some_and(|rect| inside(cursor, rect)) {
        return Some(LookAction::ToggleAutoClose);
    }
    if inside(cursor, layout.save) {
        return Some(LookAction::Save);
    }
    if inside(cursor, layout.cancel) {
        return Some(LookAction::Cancel);
    }
    None
}

pub(in crate::game) fn apply_look_action(draft: &mut QuickLook, action: LookAction) -> bool {
    match action {
        LookAction::Background(index) => {
            if let Some(c) = BG_PALETTE.get(index) {
                draft.bg = *c;
            }
        }
        LookAction::Border(index) => {
            if let Some(c) = BORDER_PALETTE.get(index) {
                draft.border = *c;
            }
        }
        LookAction::Save => {
            draft.sanitize();
            return true;
        }
        LookAction::Cancel => return true,
        LookAction::Position | LookAction::ToggleAutoClose => return false,
    }
    draft.sanitize();
    false
}

pub(in crate::game) fn draw_look_editor(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    layout: &LookEditorLayout,
    opts: LookEditorOptions,
    draft: QuickLook,
    title: &str,
    preview_label: &str,
    auto_close: bool,
    cursor: (f32, f32),
) {
    use sunrise_client::ui;
    let m = layout.modal;
    batch.fill(atlas, m[0], m[1], m[2], m[3], rgba(76, 84, 104, 245));
    batch.fill(
        atlas,
        m[0] + 1.0,
        m[1] + 1.0,
        m[2] - 2.0,
        m[3] - 2.0,
        rgba(16, 18, 24, 248),
    );
    let fit = |text: &str, width: f32| -> String {
        let count = text.chars().count();
        let f = atlas.font.fit(text, width.max(8.0));
        if f >= count {
            text.to_owned()
        } else if f <= 2 {
            text.chars().take(f).collect()
        } else {
            let mut s: String = text.chars().take(f - 2).collect();
            s.push_str("..");
            s
        }
    };
    let title = fit(title, m[2] - 16.0);
    batch.text(
        atlas,
        &title,
        m[0] + 8.0,
        m[1] + 6.0,
        rgba(240, 242, 248, 255),
        false,
    );
    let p = layout.preview;
    let label = fit(preview_label, p[2] - 8.0);
    draw_quick_button(batch, atlas, p, &label, draft, false, false);
    for (i, rect) in layout.bg.iter().enumerate() {
        let selected = draft.bg == BG_PALETTE[i];
        let c = BG_PALETTE[i];
        batch.fill(
            atlas,
            rect[0],
            rect[1],
            rect[2],
            rect[3],
            batch_color(c, false),
        );
        let edge = if selected {
            rgba(255, 238, 150, 255)
        } else {
            rgba(0, 0, 0, 180)
        };
        batch.fill(atlas, rect[0], rect[1], rect[2], 1.0, edge);
        batch.fill(atlas, rect[0], rect[1] + rect[3] - 1.0, rect[2], 1.0, edge);
    }
    for (i, rect) in layout.border.iter().enumerate() {
        let selected = draft.border == BORDER_PALETTE[i];
        let c = BORDER_PALETTE[i];
        batch.fill(
            atlas,
            rect[0],
            rect[1],
            rect[2],
            rect[3],
            batch_color(c, false),
        );
        let edge = if selected {
            rgba(255, 238, 150, 255)
        } else {
            rgba(0, 0, 0, 180)
        };
        batch.fill(atlas, rect[0], rect[1], rect[2], 1.0, edge);
        batch.fill(atlas, rect[0], rect[1] + rect[3] - 1.0, rect[2], 1.0, edge);
    }
    if opts.position
        && let Some(rect) = layout.position
    {
        ui::button(
            batch,
            atlas,
            rect[0],
            rect[1],
            rect[2],
            rect[3],
            &Text::translate("a3.look.position", &[]),
            true,
            inside(cursor, rect),
        );
    }
    if opts.auto_close
        && let Some(rect) = layout.auto_close
    {
        let label = format!(
            "{}: {}",
            lang::tr("a3.quick_controls.auto_close", &[]),
            if auto_close {
                lang::tr("a3.quick_controls.on", &[])
            } else {
                lang::tr("a3.quick_controls.off", &[])
            }
        );
        ui::button(
            batch,
            atlas,
            rect[0],
            rect[1],
            rect[2],
            rect[3],
            &Text::literal(fit(&label, rect[2] - 6.0)),
            true,
            inside(cursor, rect),
        );
    }
    ui::button(
        batch,
        atlas,
        layout.save[0],
        layout.save[1],
        layout.save[2],
        layout.save[3],
        &Text::translate("a3.quick_controls.save", &[]),
        true,
        inside(cursor, layout.save),
    );
    ui::button(
        batch,
        atlas,
        layout.cancel[0],
        layout.cancel[1],
        layout.cancel[2],
        layout.cancel[3],
        &Text::translate("a3.quick_controls.cancel", &[]),
        true,
        inside(cursor, layout.cancel),
    );
}
