//! Enhanced A3: per-preset appearance and position for the pause menu's saved
//! control preset buttons. Stored apart from both control presets and inventory
//! quick controls.
use super::Screen;
use super::quick_look::{
    LookAction, LookEditorLayout, LookEditorOptions, QuickLook, apply_look_action,
    draw_look_editor, draw_quick_button, look_editor_click, look_editor_layout,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use sunrise_client::android_controls::{ControlStyle, PresetMeta};
use sunrise_client::hud::{HudAtlas, HudBatch, rgba};
use sunrise_client::ui;
use sunrise_game_data::{lang, text::Text};

const FILE: &str = "preset-buttons.json";
/// Top of the area a moved button may use. It leaves room for the mobile top
/// bar (Back, Mouse, Keys, ...) and the position editor's own bar below it.
pub(in crate::game) const POSITION_TOP: f32 = 52.0;
/// Y of the position editor's instruction/Save/Cancel bar, below the HUD row.
pub(in crate::game) const POSITION_BAR_Y: f32 = 28.0;
/// Touch size of a corner resize handle.
const HANDLE: f32 = 16.0;
/// How far from a corner a touch still grabs that corner handle.
const HANDLE_GRAB: f32 = 18.0;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct LookFile {
    #[serde(default)]
    looks: BTreeMap<String, QuickLook>,
    #[serde(default)]
    auto_close: BTreeMap<String, bool>,
}

/// One drag in the position editor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::game) enum PositionDrag {
    Move {
        orig_x: f32,
        orig_y: f32,
        grab_x: f32,
        grab_y: f32,
    },
    /// Corner 0 top-left, 1 top-right, 2 bottom-left, 3 bottom-right.
    Resize {
        orig: [f32; 4],
        corner: u8,
        grab_x: f32,
        grab_y: f32,
    },
}

#[derive(Clone, Debug, Default)]
pub(in crate::game) struct PausePresetUi {
    pub loaded: bool,
    pub looks: BTreeMap<String, QuickLook>,
    pub auto_close: BTreeMap<String, bool>,
    pub edit_mode: bool,
    pub editing: Option<String>,
    pub draft: QuickLook,
    pub draft_auto_close: bool,
    pub positioning: bool,
    pub position_original: Option<QuickLook>,
    pub position_drag: Option<PositionDrag>,
    pub status: String,
}

fn path() -> PathBuf {
    crate::game::ClientGame::game_dir().join(FILE)
}

fn load_file(path: &Path) -> LookFile {
    let Some(mut file) = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<LookFile>(&bytes).ok())
    else {
        return LookFile::default();
    };
    for look in file.looks.values_mut() {
        look.sanitize();
    }
    file
}

#[cfg(test)]
fn load(path: &Path) -> BTreeMap<String, QuickLook> {
    load_file(path).looks
}

#[cfg(test)]
fn load_auto_close(path: &Path) -> BTreeMap<String, bool> {
    load_file(path).auto_close
}

fn save_file(
    path: &Path,
    looks: &BTreeMap<String, QuickLook>,
    auto_close: &BTreeMap<String, bool>,
) -> bool {
    let file = LookFile {
        looks: looks.clone(),
        auto_close: auto_close.clone(),
    };
    serde_json::to_vec_pretty(&file)
        .ok()
        .is_some_and(|bytes| std::fs::write(path, bytes).is_ok())
}

pub(in crate::game) fn look_for(looks: &BTreeMap<String, QuickLook>, id: &str) -> QuickLook {
    looks.get(id).copied().unwrap_or_default()
}

/// Same left column slots as the pause preset buttons.
fn pause_rect_slots(w: f32, h: f32, count: usize) -> Vec<[f32; 4]> {
    if count == 0 {
        return Vec::new();
    }
    let grid_x = ((w - 212.0) * 0.5).floor();
    let pw = (grid_x - 8.0).clamp(0.0, 120.0);
    if pw < 32.0 {
        return Vec::new();
    }
    let rows = count.min(10);
    let gap = 2.0;
    let gaps = rows.saturating_sub(1) as f32 * gap;
    let row_h = ((h - 8.0 - gaps) / rows as f32).clamp(10.0, 18.0);
    let total = rows as f32 * row_h + gaps;
    let y0 = ((h - total) * 0.5).max(1.0);
    (0..rows)
        .map(|i| [4.0, y0 + i as f32 * (row_h + gap), pw, row_h])
        .collect()
}

/// The screen rectangle of a pause quick button. A saved position is kept on
/// screen; otherwise the button stays in the left preset column.
pub(in crate::game) fn pause_button_rect(
    look: QuickLook,
    slot: Option<[f32; 4]>,
    w: f32,
    h: f32,
) -> [f32; 4] {
    let mut look = look;
    look.sanitize();
    if look.has_position() {
        let max_w = (w - 4.0).max(40.0);
        let max_h = (h - 4.0).max(16.0);
        let bw = look.width.clamp(40.0, max_w);
        let bh = look.height.clamp(16.0, max_h);
        let x = look.x.clamp(2.0, (w - bw - 2.0).max(2.0));
        let y = look.y.clamp(2.0, (h - bh - 2.0).max(2.0));
        return [x, y, bw, bh];
    }
    let Some(slot) = slot else {
        return [4.0, 4.0, look.width.min(110.0), look.height.min(18.0)];
    };
    let bw = look.width.min(slot[2]).max(40.0_f32.min(slot[2]));
    let bh = look.height.min(slot[3]).max(10.0_f32.min(slot[3]));
    [slot[0], slot[1] + (slot[3] - bh) * 0.5, bw, bh]
}

/// Moves a button from its drag start by (dx, dy).
#[cfg(test)]
pub(in crate::game) fn moved_rect(
    orig: [f32; 4],
    orig_x: f32,
    orig_y: f32,
    grab_x: f32,
    grab_y: f32,
    cursor: (f32, f32),
    w: f32,
    h: f32,
) -> QuickLook {
    let mut look = QuickLook {
        width: orig[2],
        height: orig[3],
        x: orig_x + cursor.0 - grab_x,
        y: orig_y + cursor.1 - grab_y,
        ..QuickLook::default()
    };
    look.clamp_to_screen(w, h, POSITION_TOP);
    look
}

/// Resizes a button by dragging one corner. The opposite corner stays put.
pub(in crate::game) fn resized_rect(
    orig: [f32; 4],
    corner: u8,
    grab_x: f32,
    grab_y: f32,
    cursor: (f32, f32),
    w: f32,
    h: f32,
) -> QuickLook {
    let dx = cursor.0 - grab_x;
    let dy = cursor.1 - grab_y;
    let (mut x, mut y, mut bw, mut bh) = (orig[0], orig[1], orig[2], orig[3]);
    let right = x + bw;
    let bottom = y + bh;
    match corner {
        0 => {
            x = (x + dx).clamp(2.0, right - 40.0);
            y = (y + dy).clamp(POSITION_TOP, bottom - 16.0);
            bw = right - x;
            bh = bottom - y;
        }
        1 => {
            bw = (bw + dx).min(w - 2.0 - x).max(40.0);
            y = (y + dy).clamp(POSITION_TOP, bottom - 16.0);
            bh = bottom - y;
        }
        2 => {
            x = (x + dx).clamp(2.0, right - 40.0);
            bw = right - x;
            bh = (bh + dy).min(h - 2.0 - y).max(16.0);
        }
        _ => {
            bw = (bw + dx).min(w - 2.0 - x).max(40.0);
            bh = (bh + dy).min(h - 2.0 - y).max(16.0);
        }
    }
    QuickLook {
        width: bw,
        height: bh,
        x,
        y,
        ..QuickLook::default()
    }
}

/// The four corner resize handles around `rect`.
pub(in crate::game) fn handle_rects(rect: [f32; 4]) -> [[f32; 4]; 4] {
    let [x, y, w, h] = rect;
    let half = HANDLE * 0.5;
    let center = |cx: f32, cy: f32| [cx - half, cy - half, HANDLE, HANDLE];
    [
        center(x, y),
        center(x + w, y),
        center(x, y + h),
        center(x + w, y + h),
    ]
}

/// The corner handle nearest to `cursor`, within its touch radius. Nearest wins
/// so small buttons still let the bottom corners be grabbed when the handle
/// boxes overlap.
pub(in crate::game) fn handle_at(rect: [f32; 4], cursor: (f32, f32)) -> Option<u8> {
    let [x, y, w, h] = rect;
    let corners = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)];
    let mut best: Option<(u8, f32)> = None;
    for (i, (cx, cy)) in corners.into_iter().enumerate() {
        let dx = cursor.0 - cx;
        let dy = cursor.1 - cy;
        if dx.abs() <= HANDLE_GRAB && dy.abs() <= HANDLE_GRAB {
            let d = dx * dx + dy * dy;
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((i as u8, d));
            }
        }
    }
    best.map(|(i, _)| i)
}

/// Top bar of the position editor: hint text and the Save / Cancel buttons.
pub(in crate::game) fn position_bar_rects(w: f32) -> ([f32; 4], [f32; 4], [f32; 4]) {
    let bw = 48.0;
    let gap = 4.0;
    let y = POSITION_BAR_Y;
    let cancel = [w - 4.0 - bw, y, bw, 18.0];
    let save = [cancel[0] - gap - bw, y, bw, 18.0];
    let hint = [6.0, y, (save[0] - 10.0).max(40.0), 18.0];
    (hint, save, cancel)
}

impl crate::game::ClientGame<'_> {
    pub(in crate::game) fn pause_looks_ensure_loaded(&mut self) {
        if !self.client.pause_preset_ui.loaded {
            let file = load_file(&path());
            self.client.pause_preset_ui.looks = file.looks;
            self.client.pause_preset_ui.auto_close = file.auto_close;
            self.client.pause_preset_ui.loaded = true;
        }
    }

    /// Layout of the pause preset buttons: each uses its own saved position,
    /// width and height, or its place in the left column.
    pub(in crate::game) fn pause_preset_button_rects(
        &self,
        w: f32,
        h: f32,
        presets: &[PresetMeta],
    ) -> Vec<[f32; 4]> {
        let base = pause_rect_slots(w, h, presets.len());
        presets
            .iter()
            .enumerate()
            .map(|(i, preset)| {
                let look = look_for(&self.client.pause_preset_ui.looks, &preset.id);
                pause_button_rect(look, base.get(i).copied(), w, h)
            })
            .collect()
    }

    fn pause_preset_toolbar_rect(w: f32, h: f32) -> [f32; 4] {
        let bw = (w * 0.25).clamp(36.0, 62.0);
        [4.0, (h - 22.0).max(2.0), bw, 18.0]
    }

    fn draw_pause_quick_button(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        rect: [f32; 4],
        preset: &PresetMeta,
        look: QuickLook,
        selected: bool,
    ) {
        let hover = ui::hovered(self.client.cursor, rect[0], rect[1], rect[2], rect[3])
            && !self.client.pause_preset_ui.edit_mode;
        let fit = atlas.font.fit(&preset.name, (rect[2] - 6.0).max(4.0));
        let mut label: String = preset.name.chars().take(fit).collect();
        let count = preset.name.chars().count();
        if fit < count && fit > 2 {
            label = preset.name.chars().take(fit - 2).collect();
            label.push_str("..");
        }
        draw_quick_button(batch, atlas, rect, &label, look, hover, selected);
    }

    /// Draws the preset buttons and the small Edit button on the pause screen.
    pub(in crate::game) fn draw_pause_preset_quick_buttons(
        &self,
        batch: &mut HudBatch,
        presets: &[PresetMeta],
        active_id: &str,
    ) {
        let (w, h) = (batch.width, batch.height);
        let rects = self.pause_preset_button_rects(w, h, presets);
        let atlas = &self.client.gui.atlas;
        for (preset, rect) in presets.iter().zip(rects.iter()) {
            let look = look_for(&self.client.pause_preset_ui.looks, &preset.id);
            self.draw_pause_quick_button(batch, atlas, *rect, preset, look, preset.id == active_id);
        }
        let edit = Self::pause_preset_toolbar_rect(w, h);
        let edit_label = if self.client.pause_preset_ui.edit_mode {
            lang::tr("a3.pause_presets.done", &[])
        } else {
            lang::tr("a3.pause_presets.edit", &[])
        };
        ui::button(
            batch,
            atlas,
            edit[0],
            edit[1],
            edit[2],
            edit[3],
            &Text::literal(edit_label),
            true,
            ui::hovered(self.client.cursor, edit[0], edit[1], edit[2], edit[3]),
        );
        if self.client.pause_preset_ui.edit_mode && presets.is_empty() {
            let hint = lang::tr("a3.pause_presets.empty", &[]);
            batch.text(atlas, &hint, 6.0, 8.0, rgba(220, 224, 232, 235), false);
        }
    }

    fn pause_preset_name(&self, presets: &[PresetMeta], id: &str) -> String {
        presets
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| id.to_owned())
    }

    /// Draws the appearance editor over the pause screen when open.
    pub(in crate::game) fn draw_pause_preset_editor(
        &self,
        batch: &mut HudBatch,
        presets: &[PresetMeta],
    ) {
        let Some(id) = self.client.pause_preset_ui.editing.clone() else {
            return;
        };
        let (w, h) = (batch.width, batch.height);
        let opts = LookEditorOptions {
            position: true,
            auto_close: true,
        };
        let layout = look_editor_layout(w, h, opts);
        let name = self.pause_preset_name(presets, &id);
        let atlas = &self.client.gui.atlas;
        draw_look_editor(
            batch,
            atlas,
            &layout,
            opts,
            self.client.pause_preset_ui.draft,
            &lang::tr("a3.pause_presets.editor", &[&name]),
            &name,
            self.client.pause_preset_ui.draft_auto_close,
            self.client.cursor,
        );
    }

    /// Draws the transparent position editor: only the game world behind, the
    /// working button, its resize handles and the small top bar.
    pub(in crate::game) fn draw_pause_preset_position(
        &self,
        batch: &mut HudBatch,
        presets: &[PresetMeta],
    ) {
        let Some(id) = self.client.pause_preset_ui.editing.clone() else {
            return;
        };
        let (w, h) = (batch.width, batch.height);
        let atlas = &self.client.gui.atlas;
        let cursor = self.client.cursor;
        let name = self.pause_preset_name(presets, &id);
        let (hint, save, cancel) = position_bar_rects(w);
        batch.fill(
            atlas,
            0.0,
            0.0,
            w,
            POSITION_TOP - 2.0,
            rgba(12, 14, 20, 190),
        );
        let hint_raw = lang::tr("a3.look.position_hint", &[]);
        let fit = atlas.font.fit(&hint_raw, (hint[2] - 4.0).max(8.0));
        let count = hint_raw.chars().count();
        let hint_text: String = if fit >= count {
            hint_raw
        } else if fit <= 2 {
            hint_raw.chars().take(fit).collect()
        } else {
            let mut s: String = hint_raw.chars().take(fit - 2).collect();
            s.push_str("..");
            s
        };
        batch.text(
            atlas,
            &hint_text,
            hint[0] + 2.0,
            hint[1] + 5.0,
            rgba(240, 242, 248, 255),
            false,
        );
        ui::button(
            batch,
            atlas,
            save[0],
            save[1],
            save[2],
            save[3],
            &Text::translate("a3.quick_controls.save", &[]),
            true,
            ui::hovered(cursor, save[0], save[1], save[2], save[3]),
        );
        ui::button(
            batch,
            atlas,
            cancel[0],
            cancel[1],
            cancel[2],
            cancel[3],
            &Text::translate("a3.quick_controls.cancel", &[]),
            true,
            ui::hovered(cursor, cancel[0], cancel[1], cancel[2], cancel[3]),
        );
        let rect = pause_button_rect(self.client.pause_preset_ui.draft, None, w, h);
        self.draw_pause_quick_button(
            batch,
            atlas,
            rect,
            &presets
                .iter()
                .find(|p| p.id == id)
                .cloned()
                .unwrap_or_else(|| PresetMeta {
                    id: id.clone(),
                    name: name.clone(),
                    description: String::new(),
                    system: ControlStyle::GoyControl,
                    is_default: false,
                }),
            self.client.pause_preset_ui.draft,
            false,
        );
        // Visible outline and corner handles above the button.
        let line = rgba(255, 238, 150, 255);
        batch.fill(
            atlas,
            rect[0] - 1.0,
            rect[1] - 1.0,
            rect[2] + 2.0,
            1.0,
            line,
        );
        batch.fill(
            atlas,
            rect[0] - 1.0,
            rect[1] + rect[3],
            rect[2] + 2.0,
            1.0,
            line,
        );
        batch.fill(
            atlas,
            rect[0] - 1.0,
            rect[1] - 1.0,
            1.0,
            rect[3] + 2.0,
            line,
        );
        batch.fill(
            atlas,
            rect[0] + rect[2],
            rect[1] - 1.0,
            1.0,
            rect[3] + 2.0,
            line,
        );
        for (i, handle) in handle_rects(rect).iter().enumerate() {
            let hot = ui::hovered(cursor, handle[0], handle[1], handle[2], handle[3]);
            batch.fill(
                atlas,
                handle[0] + 4.0,
                handle[1] + 4.0,
                8.0,
                8.0,
                if hot {
                    rgba(255, 250, 210, 255)
                } else {
                    rgba(255, 238, 150, 235)
                },
            );
            let _ = i;
        }
    }

    fn pause_save_look_file(&mut self) -> bool {
        let saved = save_file(
            &path(),
            &self.client.pause_preset_ui.looks,
            &self.client.pause_preset_ui.auto_close,
        );
        self.client.pause_preset_ui.status = if saved {
            String::new()
        } else {
            lang::tr("a3.quick_controls.save_failed", &[])
        };
        saved
    }

    fn cancel_position_edit(&mut self) {
        if let Some(orig) = self.client.pause_preset_ui.position_original.take() {
            self.client.pause_preset_ui.draft = orig;
        }
        self.client.pause_preset_ui.positioning = false;
        self.client.pause_preset_ui.position_drag = None;
    }

    fn begin_position_edit(&mut self, w: f32, h: f32, presets: &[PresetMeta], id: &str) {
        let ui = &mut self.client.pause_preset_ui;
        ui.position_original = Some(ui.draft);
        if !ui.draft.has_position() {
            let rects = pause_rect_slots(w, h, presets.len());
            let index = presets.iter().position(|p| p.id == id).unwrap_or(0);
            let slot = rects.get(index).copied();
            let rect = pause_button_rect(ui.draft, slot, w, h);
            ui.draft.x = rect[0];
            ui.draft.y = rect[1];
            // Keep the saved size, but make sure it fits inside the screen.
            ui.draft.width = ui.draft.width.max(40.0).min(rect[2].max(40.0));
            ui.draft.height = ui.draft.height.max(16.0).min(rect[3].max(16.0));
        }
        ui.draft.clamp_to_screen(w, h, POSITION_TOP);
        ui.positioning = true;
        ui.position_drag = None;
    }

    /// Click while either the appearance editor or the left-side preset buttons
    /// are open. Returns true when the click was consumed.
    pub(in crate::game) fn pause_preset_click(
        &mut self,
        w: f32,
        h: f32,
        presets: &[PresetMeta],
        _style: ControlStyle,
    ) -> bool {
        self.pause_looks_ensure_loaded();
        let cursor = self.client.cursor;
        if self.client.pause_preset_ui.positioning {
            let (_, save, cancel) = position_bar_rects(w);
            let rect = pause_button_rect(self.client.pause_preset_ui.draft, None, w, h);
            if ui::hovered(cursor, save[0], save[1], save[2], save[3]) {
                let ui = &mut self.client.pause_preset_ui;
                ui.draft.clamp_to_screen(w, h, POSITION_TOP);
                if let Some(id) = ui.editing.take() {
                    let draft = ui.draft;
                    let auto_close = ui.draft_auto_close;
                    ui.looks.insert(id.clone(), draft);
                    ui.auto_close.insert(id, auto_close);
                }
                self.client.pause_preset_ui.positioning = false;
                self.client.pause_preset_ui.position_drag = None;
                self.client.pause_preset_ui.position_original = None;
                self.client.pause_preset_ui.edit_mode = false;
                self.pause_save_look_file();
                return true;
            }
            if ui::hovered(cursor, cancel[0], cancel[1], cancel[2], cancel[3]) {
                self.cancel_position_edit();
                return true;
            }
            if let Some(corner) = handle_at(rect, cursor) {
                self.client.pause_preset_ui.position_drag = Some(PositionDrag::Resize {
                    orig: rect,
                    corner,
                    grab_x: cursor.0,
                    grab_y: cursor.1,
                });
                return true;
            }
            if ui::hovered(cursor, rect[0], rect[1], rect[2], rect[3]) {
                self.client.pause_preset_ui.position_drag = Some(PositionDrag::Move {
                    orig_x: rect[0],
                    orig_y: rect[1],
                    grab_x: cursor.0,
                    grab_y: cursor.1,
                });
            }
            return true;
        }
        if let Some(id) = self.client.pause_preset_ui.editing.clone() {
            let opts = LookEditorOptions {
                position: true,
                auto_close: true,
            };
            let layout: LookEditorLayout = look_editor_layout(w, h, opts);
            if let Some(action) = look_editor_click(&layout, cursor) {
                match action {
                    LookAction::Position => {
                        self.begin_position_edit(w, h, presets, &id);
                    }
                    LookAction::ToggleAutoClose => {
                        let ui = &mut self.client.pause_preset_ui;
                        ui.draft_auto_close = !ui.draft_auto_close;
                    }
                    LookAction::Save => {
                        let mut draft = self.client.pause_preset_ui.draft;
                        apply_look_action(&mut draft, action);
                        if draft.width.is_finite() && draft.height.is_finite() {
                            let ui = &mut self.client.pause_preset_ui;
                            let auto_close = ui.draft_auto_close;
                            ui.editing = None;
                            ui.looks.insert(id.clone(), draft);
                            ui.auto_close.insert(id, auto_close);
                        }
                        self.pause_save_look_file();
                    }
                    LookAction::Cancel => {
                        let ui = &mut self.client.pause_preset_ui;
                        ui.editing = None;
                        ui.positioning = false;
                        ui.position_drag = None;
                        ui.position_original = None;
                        ui.status.clear();
                    }
                    LookAction::Background(_) | LookAction::Border(_) => {
                        let mut draft = self.client.pause_preset_ui.draft;
                        apply_look_action(&mut draft, action);
                        self.client.pause_preset_ui.draft = draft;
                    }
                }
            }
            return true;
        }
        let rects = self.pause_preset_button_rects(w, h, presets);
        let edit = Self::pause_preset_toolbar_rect(w, h);
        if ui::hovered(cursor, edit[0], edit[1], edit[2], edit[3]) {
            self.client.pause_preset_ui.edit_mode = !self.client.pause_preset_ui.edit_mode;
            self.client.pause_preset_ui.editing = None;
            self.client.pause_preset_ui.positioning = false;
            return true;
        }
        if self.client.pause_preset_ui.edit_mode {
            for (preset, rect) in presets.iter().zip(rects.iter()) {
                if ui::hovered(cursor, rect[0], rect[1], rect[2], rect[3]) {
                    let ui = &mut self.client.pause_preset_ui;
                    ui.draft = look_for(&ui.looks, &preset.id);
                    ui.draft_auto_close = ui.auto_close.get(&preset.id).copied().unwrap_or(false);
                    ui.editing = Some(preset.id.clone());
                    ui.positioning = false;
                    ui.position_drag = None;
                    ui.position_original = None;
                    ui.status.clear();
                    return true;
                }
            }
            return false;
        }
        for (preset, rect) in presets.iter().zip(rects.iter()) {
            if ui::hovered(cursor, rect[0], rect[1], rect[2], rect[3]) {
                self.client.pause_focus = None;
                self.play_audio_button_click();
                self.activate_pause_control_preset(&preset.id);
                if self
                    .client
                    .pause_preset_ui
                    .auto_close
                    .get(&preset.id)
                    .copied()
                    .unwrap_or(false)
                {
                    self.set_screen(Screen::Playing);
                    self.capture(true);
                }
                return true;
            }
        }
        false
    }

    /// Whether a touch at `p` is on the edited button or one of its corner
    /// handles. Android uses this to send a direct press and drag events.
    pub(in crate::game) fn pause_preset_position_hit(&self, p: (f32, f32), w: f32, h: f32) -> bool {
        if !self.client.pause_preset_ui.positioning {
            return false;
        }
        let rect = pause_button_rect(self.client.pause_preset_ui.draft, None, w, h);
        handle_at(rect, p).is_some() || ui::hovered(p, rect[0], rect[1], rect[2], rect[3])
    }

    /// Updates the button while a finger or mouse drags it or a corner handle
    /// in the position editor. Returns true when the drag was handled.
    pub(in crate::game) fn pause_preset_position_drag(
        &mut self,
        cursor: (f32, f32),
        w: f32,
        h: f32,
    ) -> bool {
        if !self.client.pause_preset_ui.positioning {
            return false;
        }
        let Some(drag) = self.client.pause_preset_ui.position_drag else {
            return false;
        };
        let orig = self.client.pause_preset_ui.draft;
        let orig_rect = pause_button_rect(orig, None, w, h);
        let next = match drag {
            PositionDrag::Move {
                orig_x,
                orig_y,
                grab_x,
                grab_y,
            } => QuickLook {
                x: orig_x + cursor.0 - grab_x,
                y: orig_y + cursor.1 - grab_y,
                ..orig
            },
            PositionDrag::Resize {
                orig: start,
                corner,
                grab_x,
                grab_y,
            } => {
                let geom = resized_rect(start, corner, grab_x, grab_y, cursor, w, h);
                QuickLook {
                    x: geom.x,
                    y: geom.y,
                    width: geom.width,
                    height: geom.height,
                    ..orig
                }
            }
        };
        let mut next = next;
        // The button's own starting size is `orig_rect`; sanitize and clamp.
        if matches!(drag, PositionDrag::Move { .. }) {
            next.width = orig_rect[2];
            next.height = orig_rect[3];
        }
        next.clamp_to_screen(w, h, POSITION_TOP);
        self.client.pause_preset_ui.draft = next;
        true
    }

    pub(in crate::game) fn pause_preset_position_release(&mut self) -> bool {
        if self.client.pause_preset_ui.positioning
            && self.client.pause_preset_ui.position_drag.take().is_some()
        {
            return true;
        }
        false
    }

    /// Escape leaves position mode, then the editor, then edit mode.
    pub(in crate::game) fn pause_preset_escape(&mut self) -> bool {
        if self.client.pause_preset_ui.positioning {
            self.cancel_position_edit();
            return true;
        }
        if self.client.pause_preset_ui.editing.take().is_some() {
            self.client.pause_preset_ui.status.clear();
            return true;
        }
        if self.client.pause_preset_ui.edit_mode {
            self.client.pause_preset_ui.edit_mode = false;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use crate::game::client_side::pause_preset_ui::{
        FILE, POSITION_BAR_Y, POSITION_TOP, PositionDrag, handle_at, handle_rects, load,
        load_auto_close, moved_rect, pause_button_rect, position_bar_rects, resized_rect,
        save_file,
    };
    use crate::game::client_side::quick_look::{
        LookAction, LookEditorOptions, QuickLook, apply_look_action, look_editor_click,
        look_editor_layout,
    };
    use std::collections::BTreeMap;

    #[test]
    fn look_file_round_trips_and_sanitizes() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(FILE);
        let mut looks = BTreeMap::new();
        let mut look = QuickLook::default();
        look.style = 0;
        look.width = 999.0;
        look.height = 2.0;
        look.text_size = 9.0;
        look.sanitize();
        looks.insert("my-preset".into(), look);
        let mut auto_close = BTreeMap::new();
        auto_close.insert("my-preset".into(), true);
        assert!(save_file(&p, &looks, &auto_close));
        let loaded = load(&p);
        assert_eq!(loaded.get("my-preset"), Some(&look));
        assert!(loaded["my-preset"].width <= 260.0);
        assert!(loaded["my-preset"].height >= 16.0);
        assert!(loaded["my-preset"].text_size <= 1.8);
        assert_eq!(load_auto_close(&p).get("my-preset"), Some(&true));
    }

    #[test]
    fn different_presets_have_independent_looks() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(FILE);
        let mut looks = BTreeMap::new();
        let mut a = QuickLook::default();
        a.style = 0;
        let mut b = QuickLook::default();
        b.width = 80.0;
        b.text_size = 1.4;
        looks.insert("a".into(), a);
        looks.insert("b".into(), b);
        assert!(save_file(&p, &looks, &BTreeMap::new()));
        let loaded = load(&p);
        assert_eq!(loaded["a"].style, 0);
        assert_eq!(loaded["b"].style, 1);
        assert_eq!(loaded["b"].width, 80.0);
        assert_eq!(loaded["a"].width, QuickLook::default().width);
    }

    #[test]
    fn position_drag_moves_and_resizes_within_screen_and_saves() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(FILE);
        let start = pause_button_rect(
            QuickLook::default(),
            Some([4.0, 100.0, 110.0, 18.0]),
            427.0,
            240.0,
        );
        assert_eq!(start, [4.0, 100.0, 110.0, 18.0]);
        // Moving beyond the edge keeps the button inside the screen.
        let far = moved_rect(
            start,
            start[0],
            start[1],
            10.0,
            10.0,
            (500.0, -80.0),
            427.0,
            240.0,
        );
        assert_eq!(far.x, 427.0 - far.width - 2.0);
        assert_eq!(far.y, POSITION_TOP);
        // Dragging the bottom-right corner resizes the button.
        let resized = resized_rect(
            start,
            3,
            start[0] + start[2],
            start[1] + start[3],
            (160.0, 140.0),
            427.0,
            240.0,
        );
        assert_eq!(resized.width, 156.0);
        assert_eq!(resized.height, 40.0);
        // Top-left corner moves the origin and keeps the opposite corner.
        let resized = resized_rect(start, 0, start[0], start[1], (14.0, 90.0), 427.0, 240.0);
        assert_eq!((resized.x, resized.y), (14.0, 90.0));
        assert_eq!(resized.x + resized.width, start[0] + start[2]);
        assert_eq!(resized.y + resized.height, start[1] + start[3]);
        // Saved geometry survives a reload.
        let mut looks = BTreeMap::new();
        looks.insert("p".into(), far);
        assert!(save_file(&p, &looks, &BTreeMap::new()));
        let loaded = load(&p);
        assert_eq!(loaded["p"], far);
        assert!(loaded["p"].has_position());
        let rect = pause_button_rect(loaded["p"], Some([4.0, 4.0, 110.0, 18.0]), 427.0, 240.0);
        assert_eq!(rect[0], far.x);
        assert_eq!(rect[1], far.y);
    }

    #[test]
    fn position_editor_has_handles_and_save_cancel_without_style_or_tweak_buttons() {
        let rect = [40.0, 60.0, 100.0, 24.0];
        let handles = handle_rects(rect);
        assert_eq!(handles.len(), 4);
        for (h, (cx, cy)) in
            handles
                .iter()
                .zip([(40.0, 60.0), (140.0, 60.0), (40.0, 84.0), (140.0, 84.0)])
        {
            assert!(h[0] <= cx && cx <= h[0] + h[2]);
            assert!(h[1] <= cy && cy <= h[1] + h[3]);
        }
        let (hint, save, cancel) = position_bar_rects(427.0);
        assert!(hint[0] + hint[2] <= save[0]);
        assert!(save[0] + save[2] <= cancel[0]);
        assert!(cancel[0] + cancel[2] <= 427.0);
        // The bar sits below the mobile top HUD row (3..23) and above the
        // button area, so Save/Cancel never overlap Back, Mouse or Keys.
        assert!(hint[1] >= 24.0);
        assert!(hint[1] + hint[3] <= POSITION_TOP);
        assert_eq!(hint[1], POSITION_BAR_Y);
        // The nearest corner wins even when a small button's handle boxes overlap.
        let small = [40.0, 60.0, 40.0, 16.0];
        assert_eq!(handle_at(small, (80.0, 76.0)), Some(3));
        assert_eq!(handle_at(small, (40.0, 60.0)), Some(0));
        assert_eq!(handle_at(small, (60.0, 68.0)), None);
        // The appearance editor only offers colors, Position, Auto-close, Save and Cancel.
        let opts = LookEditorOptions {
            position: true,
            auto_close: true,
        };
        let layout = look_editor_layout(427.0, 240.0, opts);
        assert!(
            look_editor_click(
                &layout,
                (
                    layout.position.unwrap()[0] + 2.0,
                    layout.position.unwrap()[1] + 2.0
                )
            ) == Some(LookAction::Position)
        );
        assert!(
            look_editor_click(
                &layout,
                (
                    layout.auto_close.unwrap()[0] + 2.0,
                    layout.auto_close.unwrap()[1] + 2.0
                )
            ) == Some(LookAction::ToggleAutoClose)
        );
        assert_eq!(layout.bg.len(), 8);
        assert_eq!(layout.border.len(), 8);
        // Every control stays inside the modal and no controls overlap.
        let mut rects: Vec<[f32; 4]> = vec![
            layout.preview,
            layout.position.unwrap(),
            layout.auto_close.unwrap(),
            layout.save,
            layout.cancel,
        ];
        rects.extend(layout.bg.iter().copied());
        rects.extend(layout.border.iter().copied());
        for (i, a) in rects.iter().enumerate() {
            assert!(a[0] >= layout.modal[0] && a[1] >= layout.modal[1]);
            assert!(a[0] + a[2] <= layout.modal[0] + layout.modal[2] + 0.01);
            assert!(a[1] + a[3] <= layout.modal[1] + layout.modal[3] + 0.01);
            for b in rects.iter().skip(i + 1) {
                let overlap = a[0] < b[0] + b[2]
                    && b[0] < a[0] + a[2]
                    && a[1] < b[1] + b[3]
                    && b[1] < a[1] + a[3];
                assert!(!overlap, "controls overlap: {a:?} and {b:?}");
            }
        }
        // Color choice changes only the draft look.
        let mut draft = QuickLook::default();
        assert!(!apply_look_action(&mut draft, LookAction::Background(3)));
        assert_eq!(
            draft.bg,
            crate::game::client_side::quick_look::BG_PALETTE[3]
        );
    }

    #[test]
    fn drag_state_is_copy_and_distinct() {
        let a = PositionDrag::Move {
            orig_x: 1.0,
            orig_y: 2.0,
            grab_x: 3.0,
            grab_y: 4.0,
        };
        let b = PositionDrag::Resize {
            orig: [0.0; 4],
            corner: 3,
            grab_x: 0.0,
            grab_y: 0.0,
        };
        assert_ne!(a, b);
    }
}
