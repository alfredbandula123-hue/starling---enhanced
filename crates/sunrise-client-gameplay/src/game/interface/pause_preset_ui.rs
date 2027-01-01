//! Enhanced A3: per-preset appearance for the pause menu's saved control preset
//! buttons. Stored apart from both control presets and inventory quick controls.
use super::quick_look::{
    LookEditorLayout, QuickLook, apply_look_action, draw_look_editor, draw_quick_button,
    look_editor_click, look_editor_layout,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use sunrise_client::android_controls::{ControlStyle, PresetMeta, Settings};
use sunrise_client::hud::{HudAtlas, HudBatch, rgba};
use sunrise_client::ui;
use sunrise_game_data::{lang, text::Text};

const FILE: &str = "preset-buttons.json";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct LookFile {
    #[serde(default)]
    looks: BTreeMap<String, QuickLook>,
}

#[derive(Clone, Debug, Default)]
pub(in crate::game) struct PausePresetUi {
    pub loaded: bool,
    pub looks: BTreeMap<String, QuickLook>,
    pub edit_mode: bool,
    pub editing: Option<String>,
    pub draft: QuickLook,
    pub status: String,
}

fn path() -> PathBuf {
    crate::game::ClientGame::game_dir().join(FILE)
}

fn load(path: &Path) -> BTreeMap<String, QuickLook> {
    let Some(file) = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<LookFile>(&bytes).ok())
    else {
        return BTreeMap::new();
    };
    file.looks
        .into_iter()
        .map(|(id, mut look)| {
            look.sanitize();
            (id, look)
        })
        .collect()
}

fn save(path: &Path, looks: &BTreeMap<String, QuickLook>) -> bool {
    let file = LookFile {
        looks: looks.clone(),
    };
    serde_json::to_vec_pretty(&file)
        .ok()
        .is_some_and(|bytes| std::fs::write(path, bytes).is_ok())
}

pub(in crate::game) fn look_for(looks: &BTreeMap<String, QuickLook>, id: &str) -> QuickLook {
    looks.get(id).copied().unwrap_or_default()
}

/// Same left column slots as the pause preset buttons (kept here so this module
/// does not depend on the screens module's private layout helper).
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

impl crate::game::ClientGame<'_> {
    pub(in crate::game) fn pause_looks_ensure_loaded(&mut self) {
        if !self.client.pause_preset_ui.loaded {
            let looks = load(&path());
            self.client.pause_preset_ui.looks = looks;
            self.client.pause_preset_ui.loaded = true;
        }
    }

    /// Layout of the left-side preset buttons: the column is the same as before,
    /// but each button uses its own width and height (clamped to its row).
    pub(in crate::game) fn pause_preset_button_rects(
        &self,
        w: f32,
        h: f32,
        presets: &[PresetMeta],
    ) -> Vec<[f32; 4]> {
        let base = pause_rect_slots(w, h, presets.len());
        presets
            .iter()
            .zip(base.iter())
            .map(|(preset, slot)| {
                let look = look_for(&self.client.pause_preset_ui.looks, &preset.id);
                let bw = look.width.clamp(40.0, slot[2].max(40.0)).min(slot[2]);
                let bh = look.height.clamp(10.0, slot[3].max(10.0)).min(slot[3]);
                [slot[0], slot[1] + (slot[3] - bh) * 0.5, bw, bh]
            })
            .collect()
    }

    fn pause_preset_toolbar_rects(w: f32, h: f32) -> ([f32; 4], [f32; 4]) {
        let gap = 4.0;
        let bw = ((w * 0.5 - 16.0) * 0.5).clamp(36.0, 62.0);
        let y = (h - 22.0).max(2.0);
        ([4.0, y, bw, 18.0], [4.0 + bw + gap, y, bw, 18.0])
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
            || self.client.pause_preset_ui.edit_mode;
        let fit = atlas.font.fit(&preset.name, (rect[2] - 6.0).max(4.0));
        let mut label: String = preset.name.chars().take(fit).collect();
        let count = preset.name.chars().count();
        if fit < count && fit > 2 {
            label = preset.name.chars().take(fit - 2).collect();
            label.push_str("..");
        }
        draw_quick_button(
            batch,
            atlas,
            rect,
            &label,
            look,
            hover && !self.client.pause_preset_ui.edit_mode,
            selected,
        );
    }

    /// Draws the preset buttons and their small Edit / New toolbar on the pause
    /// screen's left side.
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
        let (edit, new) = Self::pause_preset_toolbar_rects(w, h);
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
            ui::hovered(self.client.cursor, edit[0], edit[1], edit[2], edit[3])
                || self.client.pause_preset_ui.edit_mode,
        );
        if self.client.pause_preset_ui.edit_mode {
            ui::button(
                batch,
                atlas,
                new[0],
                new[1],
                new[2],
                new[3],
                &Text::translate("a3.pause_presets.new", &[]),
                true,
                ui::hovered(self.client.cursor, new[0], new[1], new[2], new[3])
                    || self.client.pause_preset_ui.edit_mode,
            );
            if presets.is_empty() {
                let hint = lang::tr("a3.pause_presets.empty", &[]);
                batch.text(atlas, &hint, 6.0, 8.0, rgba(220, 224, 232, 235), false);
            }
        }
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
        let look = look_editor_layout(w, h);
        let name = presets
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| id.clone());
        let atlas = &self.client.gui.atlas;
        draw_look_editor(
            batch,
            atlas,
            &look,
            self.client.pause_preset_ui.draft,
            &lang::tr("a3.pause_presets.editor", &[&name]),
            &name,
            self.client.cursor,
        );
    }

    /// Click while either the appearance editor or the left-side preset buttons
    /// are open. Returns true when the click was consumed.
    pub(in crate::game) fn pause_preset_click(
        &mut self,
        w: f32,
        h: f32,
        presets: &[PresetMeta],
        style: ControlStyle,
    ) -> bool {
        self.pause_looks_ensure_loaded();
        let cursor = self.client.cursor;
        if self.client.pause_preset_ui.editing.is_some() {
            let layout: LookEditorLayout = look_editor_layout(w, h);
            if let Some(action) = look_editor_click(&layout, cursor) {
                let mut draft = self.client.pause_preset_ui.draft;
                let done = apply_look_action(&mut draft, action);
                self.client.pause_preset_ui.draft = draft;
                match action {
                    super::quick_look::LookAction::Save => {
                        if draft.width.is_finite() && draft.height.is_finite() {
                            if let Some(id) = self.client.pause_preset_ui.editing.take() {
                                self.client.pause_preset_ui.looks.insert(id, draft);
                                let saved = save(&path(), &self.client.pause_preset_ui.looks);
                                self.client.pause_preset_ui.status = if saved {
                                    String::new()
                                } else {
                                    lang::tr("a3.quick_controls.save_failed", &[])
                                };
                            }
                        }
                    }
                    super::quick_look::LookAction::Cancel => {
                        self.client.pause_preset_ui.editing = None;
                        self.client.pause_preset_ui.status.clear();
                    }
                    _ => {}
                }
                let _ = done;
            }
            return true;
        }
        let rects = self.pause_preset_button_rects(w, h, presets);
        let (edit, new) = Self::pause_preset_toolbar_rects(w, h);
        if ui::hovered(cursor, edit[0], edit[1], edit[2], edit[3]) {
            self.client.pause_preset_ui.edit_mode = !self.client.pause_preset_ui.edit_mode;
            self.client.pause_preset_ui.editing = None;
            return true;
        }
        if self.client.pause_preset_ui.edit_mode {
            if ui::hovered(cursor, new[0], new[1], new[2], new[3]) {
                let name = self.pause_next_new_preset_name(style);
                if let Ok(meta) = Settings::copy_preset(
                    Path::new("."),
                    style,
                    "default",
                    &name,
                    "Created on the pause menu",
                ) {
                    self.client.pause_preset_ui.draft = QuickLook::default();
                    self.client.pause_preset_ui.editing = Some(meta.id);
                    self.client.pause_preset_ui.status.clear();
                    self.refresh_pause_presets_after_change(style);
                } else {
                    self.client.pause_preset_ui.status =
                        lang::tr("a3.pause_presets.create_failed", &[]);
                }
                return true;
            }
            for (preset, rect) in presets.iter().zip(rects.iter()) {
                if ui::hovered(cursor, rect[0], rect[1], rect[2], rect[3]) {
                    self.client.pause_preset_ui.draft =
                        look_for(&self.client.pause_preset_ui.looks, &preset.id);
                    self.client.pause_preset_ui.editing = Some(preset.id.clone());
                    self.client.pause_preset_ui.status.clear();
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
                return true;
            }
        }
        false
    }

    fn pause_next_new_preset_name(&self, style: ControlStyle) -> String {
        let base = lang::tr("a3.pause_presets.new_name", &[]);
        Settings::unique_preset_name(Path::new("."), style, &base)
    }

    fn refresh_pause_presets_after_change(&mut self, style: ControlStyle) {
        #[cfg(target_os = "android")]
        {
            let _ = style;
            self.client.mobile.ui.cached_presets_style = None;
            let style = self.pause_preset_style();
            self.client.mobile.ui.ensure_presets_cache(style);
        }
        #[cfg(not(target_os = "android"))]
        let _ = style;
    }

    /// Escape closes the editor or edit mode first.
    pub(in crate::game) fn pause_preset_escape(&mut self) -> bool {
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
    use crate::game::client_side::pause_preset_ui::{FILE, load, save};
    use crate::game::client_side::quick_look::QuickLook;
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
        assert!(save(&p, &looks));
        let loaded = load(&p);
        assert_eq!(loaded.get("my-preset"), Some(&look));
        assert!(loaded["my-preset"].width <= 220.0);
        assert!(loaded["my-preset"].height >= 14.0);
        assert!(loaded["my-preset"].text_size <= 1.8);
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
        assert!(save(&p, &looks));
        let loaded = load(&p);
        assert_eq!(loaded["a"].style, 0);
        assert_eq!(loaded["b"].style, 1);
        assert_eq!(loaded["b"].width, 80.0);
        assert_eq!(loaded["a"].width, QuickLook::default().width);
    }
}
