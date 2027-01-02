//! Enhanced A3: player-created Quick Control buttons for the Survival inventory.
//!
//! These are independent of the pause menu's control presets. A button stores a
//! name, a target item id, a destination hotbar slot (0..=8), an automatic
//! close flag and an enabled flag. Activation uses the open menu's normal
//! SWAP transaction, so items are swapped, never overwritten or duplicated.
use super::pause_preset_ui::{
    POSITION_TOP, PositionDrag, handle_at, handle_rects, position_bar_rects, resized_rect,
};
use super::quick_look::{
    LookAction, LookEditorOptions, QuickLook, apply_look_action, draw_look_editor,
    draw_quick_button, look_editor_click, look_editor_layout,
};
use super::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use sunrise_client::hud::{HudAtlas, HudBatch, rgba};
use sunrise_client::ui;
use sunrise_game_data::{lang, text::Text};
use sunrise_sim::menu::Input;
use winit::keyboard::KeyCode;

const QUICK_CONTROLS_FILE: &str = "quick-controls.json";
const QUICK_CONTROLS_NAME_MAX: usize = 24;
const QUICK_ROW_H: f32 = 18.0;
/// Item-name search mode (the original behavior).
const MODE_ITEM: u8 = 0;
/// Inventory-location to hotbar mode: sources and destinations paired by order.
const MODE_SLOTS: u8 = 1;
const QUICK_ROW_GAP: f32 = 4.0;
const QUICK_LIST_ROW_H: f32 = 20.0;
const QUICK_LIST_ROW_GAP: f32 = 2.0;

fn quick_controls_enabled_default() -> bool {
    true
}

/// One player-created inventory quick control.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct InventoryQuickControl {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub item: String,
    /// Zero-based hotbar slot: 0 is hotbar slot 1 and 8 is hotbar slot 9.
    #[serde(default)]
    pub hotbar_slot: u8,
    #[serde(default)]
    pub auto_close: bool,
    #[serde(default = "quick_controls_enabled_default")]
    pub enabled: bool,
    /// [`MODE_ITEM`] or [`MODE_SLOTS`].
    #[serde(default)]
    pub mode: u8,
    /// Slot-based sources, in selection order: game slot ids 0..35 or 500..=504.
    #[serde(default)]
    pub sources: Vec<u16>,
    /// Slot-based destinations, in selection order: hotbar slots 0..=8.
    #[serde(default)]
    pub targets: Vec<u8>,
    /// This button's own appearance.
    #[serde(default)]
    pub look: QuickLook,
}

pub(in crate::game) fn valid_source_slot(slot: u16) -> bool {
    slot < 36 || (500..=504).contains(&slot)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct InventoryQuickControlsFile {
    #[serde(default)]
    buttons: Vec<InventoryQuickControl>,
}

/// The form draft before it is saved into the list.
#[derive(Clone, Debug, PartialEq)]
pub struct QuickControlDraft {
    pub name: String,
    pub item: String,
    pub hotbar_slot: u8,
    pub auto_close: bool,
    pub enabled: bool,
    pub mode: u8,
    pub sources: Vec<u16>,
    pub targets: Vec<u8>,
    pub look: QuickLook,
}

impl QuickControlDraft {
    fn from_button(button: &InventoryQuickControl) -> Self {
        Self {
            name: button.name.clone(),
            item: button.item.clone(),
            hotbar_slot: button.hotbar_slot.min(8),
            auto_close: button.auto_close,
            enabled: button.enabled,
            mode: button.mode.min(MODE_SLOTS),
            sources: button.sources.clone(),
            targets: button.targets.clone(),
            look: button.look,
        }
    }

    fn new_empty() -> Self {
        Self {
            name: String::new(),
            item: String::new(),
            hotbar_slot: 0,
            auto_close: false,
            enabled: true,
            mode: MODE_ITEM,
            sources: Vec::new(),
            targets: Vec::new(),
            look: QuickLook::default(),
        }
    }

    fn validate(&self) -> std::result::Result<InventoryQuickControl, String> {
        let name: String = self
            .name
            .trim()
            .chars()
            .take(QUICK_CONTROLS_NAME_MAX)
            .collect();
        if name.is_empty() {
            return Err(lang::tr("a3.quick_controls.error_name", &[]));
        }
        let mut look = self.look;
        look.sanitize();
        if self.mode == MODE_SLOTS {
            if self.sources.is_empty() {
                return Err(lang::tr("a3.quick_controls.error_sources", &[]));
            }
            if self.sources.len() != self.targets.len() {
                return Err(lang::tr("a3.quick_controls.error_pairs", &[]));
            }
            if self.sources.len() > 9 {
                return Err(lang::tr("a3.quick_controls.error_pairs", &[]));
            }
            let mut seen_sources = std::collections::BTreeSet::new();
            for &src in &self.sources {
                if !valid_source_slot(src) || !seen_sources.insert(src) {
                    return Err(lang::tr("a3.quick_controls.error_dupe", &[]));
                }
            }
            let mut seen_targets = std::collections::BTreeSet::new();
            for &dst in &self.targets {
                if dst > 8 || !seen_targets.insert(dst) {
                    return Err(lang::tr("a3.quick_controls.error_dupe", &[]));
                }
            }
            return Ok(InventoryQuickControl {
                name,
                item: String::new(),
                hotbar_slot: self.targets.first().copied().unwrap_or(0).min(8),
                auto_close: self.auto_close,
                enabled: self.enabled,
                mode: MODE_SLOTS,
                sources: self.sources.clone(),
                targets: self.targets.clone(),
                look,
            });
        }
        let item = self.item.trim();
        if item.is_empty() {
            return Err(lang::tr("a3.quick_controls.error_item", &[]));
        }
        if self.hotbar_slot > 8 {
            return Err(lang::tr("a3.quick_controls.error_slot", &[]));
        }
        Ok(InventoryQuickControl {
            name,
            item: item.to_owned(),
            hotbar_slot: self.hotbar_slot,
            auto_close: self.auto_close,
            enabled: self.enabled,
            mode: MODE_ITEM,
            sources: Vec::new(),
            targets: Vec::new(),
            look,
        })
    }
}

/// UI state for the inventory quick controls. Kept on the client, independent of
/// control preset storage.
#[derive(Clone, Debug)]
pub struct InventoryQuickControlsUi {
    pub loaded: bool,
    pub buttons: Vec<InventoryQuickControl>,
    pub modal_open: bool,
    pub editing: Option<QuickControlDraft>,
    pub editing_index: Option<usize>,
    pub selecting_item: bool,
    pub selecting_slots: bool,
    /// Sources before source picking began, restored when it is cancelled.
    pub sources_snapshot: Option<Vec<u16>>,
    pub look_open: bool,
    /// Look before the preview opened, restored when the preview is cancelled.
    pub look_snapshot: Option<QuickLook>,
    pub name_focused: bool,
    pub status: String,
    pub list_page: usize,
    pub keyboard_request: bool,
    /// Per-button position/size editor: the button is dragged over the world.
    pub positioning: bool,
    /// Geometry before Position editing opened, restored when it is cancelled.
    pub position_original: Option<QuickLook>,
    pub position_drag: Option<PositionDrag>,
}

impl Default for InventoryQuickControlsUi {
    fn default() -> Self {
        Self {
            loaded: false,
            buttons: Vec::new(),
            modal_open: false,
            editing: None,
            editing_index: None,
            selecting_item: false,
            selecting_slots: false,
            sources_snapshot: None,
            look_open: false,
            look_snapshot: None,
            name_focused: false,
            status: String::new(),
            list_page: 0,
            keyboard_request: false,
            positioning: false,
            position_original: None,
            position_drag: None,
        }
    }
}

impl InventoryQuickControlsUi {
    pub(in crate::game) fn overlay_open(&self) -> bool {
        self.modal_open
            || self.editing.is_some()
            || self.selecting_item
            || self.selecting_slots
            || self.look_open
            || self.positioning
    }
}

fn quick_controls_path() -> PathBuf {
    crate::game::ClientGame::game_dir().join(QUICK_CONTROLS_FILE)
}

fn parse_quick_controls(bytes: &[u8]) -> Vec<InventoryQuickControl> {
    let Ok(file) = serde_json::from_slice::<InventoryQuickControlsFile>(bytes) else {
        return Vec::new();
    };
    file.buttons
        .into_iter()
        .filter_map(|mut button| {
            let item = button.item.trim().to_owned();
            if button.mode.min(MODE_SLOTS) != MODE_SLOTS && item.is_empty() {
                return None;
            }
            let mut name: String = button
                .name
                .trim()
                .chars()
                .take(QUICK_CONTROLS_NAME_MAX)
                .collect();
            if name.is_empty() {
                name = lang::tr("a3.quick_controls.unnamed", &[])
                    .chars()
                    .take(QUICK_CONTROLS_NAME_MAX)
                    .collect();
            }
            button.name = name;
            button.item = item;
            button.hotbar_slot = button.hotbar_slot.min(8);
            button.mode = button.mode.min(MODE_SLOTS);
            button.look.sanitize();
            if button.mode == MODE_SLOTS {
                let mut sources = Vec::new();
                for src in button.sources.drain(..) {
                    if valid_source_slot(src) && !sources.contains(&src) && sources.len() < 9 {
                        sources.push(src);
                    }
                }
                let mut targets = Vec::new();
                for dst in button.targets.drain(..) {
                    if dst <= 8 && !targets.contains(&dst) && targets.len() < 9 {
                        targets.push(dst);
                    }
                }
                let pairs = sources.len().min(targets.len());
                sources.truncate(pairs);
                targets.truncate(pairs);
                if pairs == 0 {
                    return None;
                }
                button.sources = sources;
                button.targets = targets;
            } else {
                button.mode = MODE_ITEM;
                button.sources.clear();
                button.targets.clear();
            }
            Some(button)
        })
        .collect()
}

/// Loads the saved inventory quick controls from `path`.
pub(in crate::game) fn load_quick_controls(path: &Path) -> Vec<InventoryQuickControl> {
    std::fs::read(path)
        .map(|bytes| parse_quick_controls(&bytes))
        .unwrap_or_default()
}

/// Saves the inventory quick controls to `path`.
pub(in crate::game) fn save_quick_controls(
    path: &Path,
    buttons: &[InventoryQuickControl],
) -> std::io::Result<()> {
    let file = InventoryQuickControlsFile {
        buttons: buttons.to_vec(),
    };
    let text = serde_json::to_vec_pretty(&file).map_err(std::io::Error::other)?;
    std::fs::write(path, text)
}

fn quick_controls_fit_label(atlas: &HudAtlas, text: &str, width: f32) -> String {
    let count = text.chars().count();
    let fit = atlas.font.fit(text, width.max(8.0));
    if fit >= count {
        return text.to_owned();
    }
    if fit <= 2 {
        return text.chars().take(fit).collect();
    }
    let mut out: String = text.chars().take(fit.saturating_sub(2)).collect();
    out.push_str("..");
    out
}

#[derive(Clone, Debug, PartialEq)]
struct QuickTopLayout {
    manage: [f32; 4],
    buttons: Vec<(usize, [f32; 4])>,
    more: Option<[f32; 4]>,
}

fn quick_controls_top_layout(w: f32, oy: f32, buttons: &[InventoryQuickControl]) -> QuickTopLayout {
    let manage_w = 84.0_f32.min((w - 8.0).max(60.0));
    let manage_x = (w - 4.0 - manage_w).max(4.0);
    let manage_y = (oy - 22.0).max(2.0);
    let manage = [manage_x, manage_y, manage_w, QUICK_ROW_H];
    let enabled: Vec<usize> = buttons
        .iter()
        .enumerate()
        .filter_map(|(index, button)| button.enabled.then_some(index))
        .collect();
    let x0 = 4.0;
    let avail_w = (manage_x - 4.0 - x0).max(0.0);
    let rows = if oy >= 44.0 { 2 } else { 1 };
    let capacity_cols =
        (((avail_w + QUICK_ROW_GAP) / (64.0 + QUICK_ROW_GAP)).floor() as usize).max(1);
    let capacity = capacity_cols * rows;
    if enabled.is_empty() || avail_w < 24.0 {
        return QuickTopLayout {
            manage,
            buttons: Vec::new(),
            more: None,
        };
    }
    let overflow = enabled.len() > capacity;
    let shown = if overflow {
        if capacity <= 1 { 0 } else { capacity - 1 }
    } else {
        enabled.len()
    };
    // With overflow the grid keeps its full column count so the `+N` button
    // takes the last free cell instead of wrapping to a row that is not there.
    let cols = if overflow {
        capacity_cols
    } else {
        shown.max(1).min(capacity_cols).max(1)
    };
    let mut more = None;
    let bw = ((avail_w - (cols.saturating_sub(1)) as f32 * QUICK_ROW_GAP) / cols as f32).max(1.0);
    let y0 = if rows == 2 {
        (oy - (2.0 * QUICK_ROW_H + 2.0)).max(2.0)
    } else {
        manage_y
    };
    let mut placed = Vec::new();
    for (slot, index) in enabled.into_iter().take(shown).enumerate() {
        let col = slot % cols;
        let row = slot / cols;
        let x = x0 + col as f32 * (bw + QUICK_ROW_GAP);
        let y = y0 + row as f32 * (QUICK_ROW_H + 2.0);
        placed.push((index, [x, y, bw, QUICK_ROW_H]));
    }
    if overflow {
        let slot = placed.len();
        let col = slot % cols;
        let row = slot / cols;
        more = Some([
            x0 + col as f32 * (bw + QUICK_ROW_GAP),
            y0 + row as f32 * (QUICK_ROW_H + 2.0),
            bw,
            QUICK_ROW_H,
        ]);
    }
    QuickTopLayout {
        manage,
        buttons: placed,
        more,
    }
}

fn enabled_count(buttons: &[InventoryQuickControl]) -> usize {
    buttons.iter().filter(|button| button.enabled).count()
}

#[derive(Clone, Debug, PartialEq)]
struct QuickFormRects {
    modal: [f32; 4],
    name: [f32; 4],
    mode_item: [f32; 4],
    mode_slots: [f32; 4],
    item: [f32; 4],
    sources: [f32; 4],
    slot_minus: [f32; 4],
    slot_plus: [f32; 4],
    target_buttons: Vec<[f32; 4]>,
    auto_close: [f32; 4],
    enabled: [f32; 4],
    save: [f32; 4],
    cancel: [f32; 4],
    look: [f32; 4],
    position: [f32; 4],
}

fn quick_controls_form_rects(w: f32, h: f32) -> QuickFormRects {
    let mw = (w - 16.0).clamp(250.0, 340.0);
    let mh = (h - 8.0).clamp(206.0, 232.0);
    let mx = ((w - mw) * 0.5).floor();
    let my = ((h - mh) * 0.5).max(2.0);
    let field_x = mx + 8.0;
    let field_w = (mw - 16.0).max(40.0);
    let gap = 4.0;
    let half_w = ((field_w - gap) * 0.5).max(1.0);
    let bottom_y = my + mh - 23.0;
    let look_y = bottom_y - 22.0;
    let target_w = ((field_w - gap * 8.0) / 9.0).floor().max(8.0);
    let target_buttons = (0..9)
        .map(|i| {
            [
                field_x + i as f32 * (target_w + gap),
                my + 82.0,
                target_w,
                20.0,
            ]
        })
        .collect();
    QuickFormRects {
        modal: [mx, my, mw, mh],
        name: [field_x, my + 19.0, field_w, 19.0],
        mode_item: [field_x, my + 41.0, half_w, 18.0],
        mode_slots: [field_x + half_w + gap, my + 41.0, half_w, 18.0],
        item: [field_x, my + 62.0, field_w, 18.0],
        sources: [field_x, my + 62.0, field_w, 18.0],
        slot_minus: [field_x, my + 85.0, 52.0, 20.0],
        slot_plus: [field_x + field_w - 52.0, my + 85.0, 52.0, 20.0],
        target_buttons,
        auto_close: [field_x, my + 107.0, half_w, 18.0],
        enabled: [field_x + half_w + gap, my + 107.0, half_w, 18.0],
        save: [field_x, bottom_y, half_w, 18.0],
        cancel: [field_x + half_w + gap, bottom_y, half_w, 18.0],
        look: [field_x, look_y, half_w, 18.0],
        position: [field_x + half_w + gap, look_y, half_w, 18.0],
    }
}

/// The on-screen rectangle of a saved inventory quick button. A button with its
/// own saved position uses it directly; otherwise it sits in its top-strip cell.
fn quick_control_display_rect(
    button: &InventoryQuickControl,
    slot: [f32; 4],
    w: f32,
    h: f32,
) -> [f32; 4] {
    let mut look = button.look;
    look.sanitize();
    if look.has_position() {
        look.clamp_to_screen(w, h, 2.0);
        return [look.x, look.y, look.width, look.height];
    }
    let mut lr = slot;
    lr[2] = look.width.clamp(36.0, slot[2].max(36.0)).min(slot[2]);
    lr[3] = look.height.clamp(13.0, slot[3].max(13.0)).min(slot[3]);
    lr[0] = slot[0] + (slot[2] - lr[2]) * 0.5;
    lr[1] = slot[1] + (slot[3] - lr[3]) * 0.5;
    lr
}

/// Rectangle of the button while the position editor is open.
fn quick_control_position_rect(mut look: QuickLook, w: f32, h: f32) -> [f32; 4] {
    look.clamp_to_screen(w, h, POSITION_TOP);
    [look.x, look.y, look.width, look.height]
}

/// Short name of an inventory slot for the pairing lines.
fn slot_short_name(slot: u16) -> String {
    match slot {
        0..=8 => lang::tr("a3.quick_controls.short_hotbar", &[&(slot + 1)]),
        9..=35 => lang::tr("a3.quick_controls.short_main", &[&(slot - 8)]),
        500 => lang::tr("a3.quick_controls.short_helmet", &[]),
        501 => lang::tr("a3.quick_controls.short_chest", &[]),
        502 => lang::tr("a3.quick_controls.short_legs", &[]),
        503 => lang::tr("a3.quick_controls.short_boots", &[]),
        504 => lang::tr("a3.quick_controls.short_offhand", &[]),
        _ => slot.to_string(),
    }
}

fn slot_pair_summary(sources: &[u16], targets: &[u8]) -> String {
    let count = sources.len().min(targets.len());
    (0..count)
        .map(|i| format!("{}>H{}", slot_short_name(sources[i]), targets[i] + 1))
        .collect::<Vec<_>>()
        .join("  ")
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct QuickRowRects {
    row: [f32; 4],
    name: [f32; 4],
    toggle: [f32; 4],
    edit: [f32; 4],
    delete: [f32; 4],
}

#[derive(Clone, Debug, PartialEq)]
struct QuickListLayout {
    modal: [f32; 4],
    rows: Vec<(usize, QuickRowRects)>,
    new_button: [f32; 4],
    prev_button: [f32; 4],
    next_button: [f32; 4],
    close_button: [f32; 4],
    page: usize,
    pages: usize,
}

fn quick_controls_list_layout(
    w: f32,
    h: f32,
    buttons: &[InventoryQuickControl],
    page: usize,
) -> QuickListLayout {
    let mw = (w - 16.0).clamp(240.0, 340.0);
    let mh = (h - 12.0).clamp(176.0, 230.0);
    let mx = ((w - mw) * 0.5).floor();
    let my = ((h - mh) * 0.5).floor();
    let list_top = my + 26.0;
    let list_bottom = my + mh - 28.0;
    let per_page = (((list_bottom - list_top) / (QUICK_LIST_ROW_H + QUICK_LIST_ROW_GAP)).floor()
        as usize)
        .max(1);
    let pages = buttons.len().div_ceil(per_page).max(1);
    let page = page.min(pages - 1);
    let row_w = (mw - 16.0).max(60.0);
    let button_w = (row_w * 0.16).clamp(34.0, 46.0);
    let gap = 3.0;
    let toggle_w = button_w;
    let edit_w = button_w;
    let delete_w = button_w;
    let name_w = (row_w - toggle_w - edit_w - delete_w - gap * 3.0).max(24.0);
    let mut rows = Vec::new();
    for (offset, index) in (page * per_page..buttons.len()).take(per_page).enumerate() {
        let ry = list_top + offset as f32 * (QUICK_LIST_ROW_H + QUICK_LIST_ROW_GAP);
        let row = [mx + 8.0, ry, row_w, QUICK_LIST_ROW_H];
        let name = [row[0], ry, name_w, QUICK_LIST_ROW_H];
        let toggle = [name[0] + name_w + gap, ry, toggle_w, QUICK_LIST_ROW_H];
        let edit = [toggle[0] + toggle_w + gap, ry, edit_w, QUICK_LIST_ROW_H];
        let delete = [edit[0] + edit_w + gap, ry, delete_w, QUICK_LIST_ROW_H];
        rows.push((
            index,
            QuickRowRects {
                row,
                name,
                toggle,
                edit,
                delete,
            },
        ));
    }
    let btn_y = my + mh - 24.0;
    let btn_h = 18.0;
    let nav_w = 42.0;
    let new_button = [mx + 8.0, btn_y, 62.0, btn_h];
    let prev_button = [mx + mw - 8.0 - 62.0 - 4.0 - nav_w, btn_y, nav_w, btn_h];
    let next_button = [mx + mw - 8.0 - 62.0 - 4.0, btn_y, nav_w, btn_h];
    let close_button = [mx + mw - 8.0 - 62.0, btn_y, 62.0, btn_h];
    QuickListLayout {
        modal: [mx, my, mw, mh],
        rows,
        new_button,
        prev_button,
        next_button,
        close_button,
        page,
        pages,
    }
}

fn inside(cursor: (f32, f32), rect: [f32; 4]) -> bool {
    ui::hovered(cursor, rect[0], rect[1], rect[2], rect[3])
}

/// Toggles an inventory source slot in selection order. Returns true when the
/// draft changed. Sources are unique and limited to 9.
pub(in crate::game) fn toggle_source_slot(sources: &mut Vec<u16>, slot: u16) -> bool {
    if !valid_source_slot(slot) {
        return false;
    }
    if let Some(pos) = sources.iter().position(|&s| s == slot) {
        sources.remove(pos);
        true
    } else if sources.len() < 9 {
        sources.push(slot);
        true
    } else {
        false
    }
}

/// Top bar of source-slot picking: (bar, hint area, Done, Cancel).
fn source_pick_bar_rects(w: f32, oy: f32) -> ([f32; 4], [f32; 4], [f32; 4], [f32; 4]) {
    let y = (oy + 2.0).max(2.0);
    let bw = 48.0;
    let gap = 4.0;
    let bar = [4.0, y, (w - 8.0).max(120.0), 36.0];
    let cancel = [bar[0] + bar[2] - 4.0 - bw, y + 9.0, bw, 18.0];
    let done = [cancel[0] - gap - bw, y + 9.0, bw, 18.0];
    let hint = [
        bar[0] + 4.0,
        y + 3.0,
        (done[0] - bar[0] - 8.0).max(20.0),
        30.0,
    ];
    (bar, hint, done, cancel)
}

fn quick_control_find_source(
    inventory: &[Option<ItemStack>],
    offhand: Option<&ItemStack>,
    item: &str,
    destination: usize,
) -> std::result::Result<Option<usize>, ()> {
    if destination >= 9 || inventory.len() < 36 {
        return Err(());
    }
    if let Some(stack) = inventory[destination].as_ref()
        && stack.item.as_ref() == item
    {
        return Ok(None);
    }
    for slot in 0..36 {
        if slot == destination {
            continue;
        }
        if let Some(stack) = inventory[slot].as_ref()
            && stack.item.as_ref() == item
            && stack.count > 0
        {
            return Ok(Some(slot));
        }
    }
    // The offhand is a real player inventory location (game slot 504).
    if let Some(stack) = offhand
        && stack.item.as_ref() == item
        && stack.count > 0
    {
        return Ok(Some(504));
    }
    Ok(None)
}

impl crate::game::ClientGame<'_> {
    fn quick_controls_ensure_loaded(&mut self) {
        if !self.client.inventory_quick_controls.loaded {
            let path = quick_controls_path();
            self.client.inventory_quick_controls.buttons = load_quick_controls(&path);
            self.client.inventory_quick_controls.loaded = true;
        }
    }

    fn quick_controls_save_file(&self) -> bool {
        save_quick_controls(
            &quick_controls_path(),
            &self.client.inventory_quick_controls.buttons,
        )
        .is_ok()
    }

    /// True only for the player's own Survival inventory, never a chest,
    /// crafting table, creative screen, title screen or other interface.
    pub(in crate::game) fn survival_inventory_open(&self) -> bool {
        self.client.screen == Screen::Inventory
            && self.client.title.0.is_none()
            && self.common.container.is_none()
            && self.common.station.is_none()
            && self.common.craft_size == 2
            && !self.mount_active()
            && !self.creative_inventory_open()
            && self.shown_native_screen().is_none()
    }

    pub(in crate::game) fn reset_inventory_quick_controls_overlay(&mut self) {
        let ui = &mut self.client.inventory_quick_controls;
        ui.modal_open = false;
        ui.editing = None;
        ui.editing_index = None;
        ui.selecting_item = false;
        ui.selecting_slots = false;
        ui.sources_snapshot = None;
        ui.look_open = false;
        ui.look_snapshot = None;
        ui.name_focused = false;
        ui.status.clear();
        ui.keyboard_request = false;
        ui.positioning = false;
        ui.position_original = None;
        ui.position_drag = None;
    }

    fn quick_control_item_label(&self, item: &str) -> String {
        if item.trim().is_empty() {
            return lang::tr("a3.quick_controls.pick_item", &[]);
        }
        let stack = ItemStack {
            item: item.into(),
            count: 1,
            damage: 0,
            extra: None,
        };
        let name = self.common.stack_hover_name(&stack);
        if name.trim().is_empty() {
            item.to_owned()
        } else {
            name
        }
    }

    /// Draws an instruction bar in picking modes. The overlay stays above the
    /// inventory and never covers the active drag with extra controls.
    fn draw_quick_pick_bar(
        &self,
        batch: &mut HudBatch,
        oy: f32,
        line1: &str,
        line2: &str,
        done: bool,
    ) -> ([f32; 4], [f32; 4], [f32; 4], [f32; 4]) {
        let (w, _) = (batch.width, batch.height);
        let atlas = &self.client.gui.atlas;
        let cursor = self.client.cursor;
        let (bar, hint, done_rect, cancel) = source_pick_bar_rects(w, oy);
        batch.fill(atlas, bar[0], bar[1], bar[2], bar[3], rgba(70, 78, 96, 235));
        batch.fill(
            atlas,
            bar[0] + 1.0,
            bar[1] + 1.0,
            bar[2] - 2.0,
            bar[3] - 2.0,
            rgba(16, 18, 24, 242),
        );
        let l1 = quick_controls_fit_label(atlas, line1, hint[2] - 2.0);
        let l2 = quick_controls_fit_label(atlas, line2, hint[2] - 2.0);
        batch.text(
            atlas,
            &l1,
            hint[0],
            hint[1] + 3.0,
            rgba(240, 242, 248, 255),
            false,
        );
        batch.text(
            atlas,
            &l2,
            hint[0],
            hint[1] + 17.0,
            rgba(184, 192, 208, 255),
            false,
        );
        if done {
            ui::button(
                batch,
                atlas,
                done_rect[0],
                done_rect[1],
                done_rect[2],
                done_rect[3],
                &Text::translate("a3.pause_presets.done", &[]),
                true,
                inside(cursor, done_rect),
            );
        }
        ui::button(
            batch,
            atlas,
            cancel[0],
            cancel[1],
            cancel[2],
            cancel[3],
            &Text::translate("a3.quick_controls.cancel", &[]),
            true,
            inside(cursor, cancel),
        );
        (bar, hint, done_rect, cancel)
    }

    /// Draws the source-slot picker over the real inventory: selected slots are
    /// outlined and numbered in the order they will map to hotbar destinations.
    fn draw_slot_source_picker(
        &self,
        batch: &mut HudBatch,
        oy: f32,
        ui: &InventoryQuickControlsUi,
    ) {
        let atlas = &self.client.gui.atlas;
        let (ox, inv_oy) = self.inventory_origin(batch);
        let sources = ui
            .editing
            .as_ref()
            .map(|d| d.sources.clone())
            .unwrap_or_default();
        for (index, &slot) in sources.iter().enumerate() {
            if !valid_source_slot(slot) {
                continue;
            }
            let (sx, sy) = self.slot_position(slot as usize);
            let x = ox + sx - 2.0;
            let y = inv_oy + sy - 2.0;
            let edge = rgba(255, 238, 150, 255);
            batch.fill(atlas, x, y, 20.0, 20.0, rgba(255, 224, 100, 55));
            batch.fill(atlas, x, y, 20.0, 1.0, edge);
            batch.fill(atlas, x, y + 19.0, 20.0, 1.0, edge);
            batch.fill(atlas, x, y, 1.0, 20.0, edge);
            batch.fill(atlas, x + 19.0, y, 1.0, 20.0, edge);
            let order = format!("{}", index + 1);
            batch.text(
                atlas,
                &order,
                x + 1.0,
                y + 1.0,
                rgba(255, 255, 255, 255),
                false,
            );
        }
        let names = sources
            .iter()
            .map(|&s| slot_short_name(s))
            .collect::<Vec<_>>()
            .join(", ");
        let line1 = lang::tr("a3.quick_controls.pick_slots_hint", &[]);
        let line2 = if names.is_empty() {
            lang::tr("a3.quick_controls.pick_slots_empty", &[])
        } else {
            format!("{}: {}", lang::tr("a3.quick_controls.sources", &[]), names)
        };
        self.draw_quick_pick_bar(batch, oy, &line1, &line2, true);
    }

    /// Draws the per-button position editor over the transparent game view:
    /// only the instructions/Save/Cancel bar, the button and its corner handles.
    pub(in crate::game) fn draw_inventory_quick_control_position(&self, batch: &mut HudBatch) {
        let ui = &self.client.inventory_quick_controls;
        let Some(draft) = ui.editing.as_ref() else {
            return;
        };
        let atlas = &self.client.gui.atlas;
        let cursor = self.client.cursor;
        let (w, h) = (batch.width, batch.height);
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
        let rect = quick_control_position_rect(draft.look, w, h);
        let name = if draft.name.trim().is_empty() {
            lang::tr("a3.quick_controls.name_hint", &[])
        } else {
            draft.name.clone()
        };
        draw_quick_button(
            batch,
            atlas,
            rect,
            &name,
            draft.look,
            inside(cursor, rect),
            false,
        );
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
        for handle in handle_rects(rect) {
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
        }
    }

    pub(in crate::game) fn draw_inventory_quick_controls(
        &mut self,
        batch: &mut HudBatch,
        _ox: f32,
        oy: f32,
    ) {
        if !self.survival_inventory_open() {
            return;
        }
        self.quick_controls_ensure_loaded();
        let ui = self.client.inventory_quick_controls.clone();
        let atlas = &self.client.gui.atlas;
        let cursor = self.client.cursor;
        let (w, h) = (batch.width, batch.height);
        // Picking modes use the inventory itself; no top strip or form is drawn
        // over the slots, so every slot and the Offhand slot stay reachable.
        if ui.selecting_item {
            let line1 = lang::tr("a3.quick_controls.pick_hint", &[]);
            let line2 = lang::tr("a3.quick_controls.pick_cancel", &[]);
            self.draw_quick_pick_bar(batch, oy, &line1, &line2, false);
            return;
        }
        if ui.selecting_slots {
            self.draw_slot_source_picker(batch, oy, &ui);
            return;
        }
        if ui.positioning {
            self.draw_inventory_quick_control_position(batch);
            return;
        }
        let top = quick_controls_top_layout(w, oy, &ui.buttons);
        let manage_label = quick_controls_fit_label(
            atlas,
            &lang::tr("a3.quick_controls.manage", &[]),
            top.manage[2] - 8.0,
        );
        ui::button(
            batch,
            atlas,
            top.manage[0],
            top.manage[1],
            top.manage[2],
            top.manage[3],
            &Text::literal(manage_label),
            true,
            inside(cursor, top.manage),
        );
        for (index, rect) in &top.buttons {
            let Some(button) = ui.buttons.get(*index) else {
                continue;
            };
            let lr = quick_control_display_rect(button, *rect, w, h);
            draw_quick_button(
                batch,
                atlas,
                lr,
                &button.name,
                button.look,
                inside(cursor, lr),
                false,
            );
        }
        if let Some(rect) = top.more {
            let hidden = enabled_count(&ui.buttons).saturating_sub(top.buttons.len());
            let label = format!("+{hidden}");
            ui::button(
                batch,
                atlas,
                rect[0],
                rect[1],
                rect[2],
                rect[3],
                &Text::literal(label),
                true,
                inside(cursor, rect),
            );
        }
        if !ui.modal_open && ui.editing.is_none() && !ui.selecting_item {
            return;
        }
        if ui.look_open {
            if let Some(draft) = &ui.editing {
                let opts = LookEditorOptions::default();
                let look_layout = look_editor_layout(w, h, opts);
                let name = if draft.name.trim().is_empty() {
                    lang::tr("a3.quick_controls.name_hint", &[])
                } else {
                    draft.name.clone()
                };
                draw_look_editor(
                    batch,
                    atlas,
                    &look_layout,
                    opts,
                    draft.look,
                    &lang::tr("a3.quick_controls.look_title", &[]),
                    &name,
                    false,
                    cursor,
                );
            }
            return;
        }
        if let Some(draft) = &ui.editing {
            let rects = quick_controls_form_rects(w, h);
            batch.fill(
                atlas,
                rects.modal[0],
                rects.modal[1],
                rects.modal[2],
                rects.modal[3],
                rgba(76, 84, 104, 245),
            );
            batch.fill(
                atlas,
                rects.modal[0] + 1.0,
                rects.modal[1] + 1.0,
                rects.modal[2] - 2.0,
                rects.modal[3] - 2.0,
                rgba(16, 18, 24, 248),
            );
            let title = if ui.editing_index.is_some() {
                lang::tr("a3.quick_controls.edit_title", &[])
            } else {
                lang::tr("a3.quick_controls.new_title", &[])
            };
            let title = quick_controls_fit_label(atlas, &title, rects.modal[2] - 16.0);
            batch.text(
                atlas,
                &title,
                rects.modal[0] + 8.0,
                rects.modal[1] + 5.0,
                rgba(240, 242, 248, 255),
                false,
            );
            let name_hint = if draft.name.is_empty() {
                lang::tr("a3.quick_controls.name_hint", &[])
            } else {
                draft.name.clone()
            };
            let name_shown = if ui.name_focused {
                format!("{name_hint}_")
            } else {
                name_hint
            };
            let name_text = quick_controls_fit_label(atlas, &name_shown, rects.name[2] - 8.0);
            batch.fill(
                atlas,
                rects.name[0],
                rects.name[1],
                rects.name[2],
                rects.name[3],
                rgba(28, 32, 42, 255),
            );
            batch.text(
                atlas,
                &name_text,
                rects.name[0] + 4.0,
                rects.name[1] + 5.0,
                rgba(240, 242, 248, 255),
                false,
            );
            let mode_item = format!(
                "{}: {}",
                lang::tr("a3.quick_controls.mode", &[]),
                lang::tr("a3.quick_controls.mode_item", &[])
            );
            ui::button(
                batch,
                atlas,
                rects.mode_item[0],
                rects.mode_item[1],
                rects.mode_item[2],
                rects.mode_item[3],
                &Text::literal(quick_controls_fit_label(
                    atlas,
                    &mode_item,
                    rects.mode_item[2] - 4.0,
                )),
                true,
                draft.mode == MODE_ITEM || inside(cursor, rects.mode_item),
            );
            let mode_slots = format!(
                "{}: {}",
                lang::tr("a3.quick_controls.mode", &[]),
                lang::tr("a3.quick_controls.mode_slots", &[])
            );
            ui::button(
                batch,
                atlas,
                rects.mode_slots[0],
                rects.mode_slots[1],
                rects.mode_slots[2],
                rects.mode_slots[3],
                &Text::literal(quick_controls_fit_label(
                    atlas,
                    &mode_slots,
                    rects.mode_slots[2] - 4.0,
                )),
                true,
                draft.mode == MODE_SLOTS || inside(cursor, rects.mode_slots),
            );
            if draft.mode == MODE_SLOTS {
                let sources_label = format!(
                    "{}: {} ({})",
                    lang::tr("a3.quick_controls.sources", &[]),
                    draft.sources.len(),
                    lang::tr("a3.quick_controls.tap_to_pick", &[])
                );
                ui::button(
                    batch,
                    atlas,
                    rects.sources[0],
                    rects.sources[1],
                    rects.sources[2],
                    rects.sources[3],
                    &Text::literal(quick_controls_fit_label(
                        atlas,
                        &sources_label,
                        rects.sources[2] - 6.0,
                    )),
                    true,
                    inside(cursor, rects.sources),
                );
                for (idx, rect) in rects.target_buttons.iter().enumerate() {
                    let selected = draft.targets.contains(&(idx as u8));
                    ui::button(
                        batch,
                        atlas,
                        rect[0],
                        rect[1],
                        rect[2],
                        rect[3],
                        &Text::literal(format!("{}", idx + 1)),
                        true,
                        selected || inside(cursor, *rect),
                    );
                }
                let pair1 = format!(
                    "{}: {}  {}: {}",
                    lang::tr("a3.quick_controls.sources", &[]),
                    draft.sources.len(),
                    lang::tr("a3.quick_controls.destinations", &[]),
                    draft.targets.len()
                );
                let pair1 = quick_controls_fit_label(atlas, &pair1, rects.modal[2] - 16.0);
                let tint =
                    if draft.sources.len() == draft.targets.len() && !draft.sources.is_empty() {
                        rgba(150, 220, 160, 255)
                    } else {
                        rgba(240, 190, 100, 255)
                    };
                batch.text(
                    atlas,
                    &pair1,
                    rects.modal[0] + 8.0,
                    rects.modal[1] + 129.0,
                    tint,
                    false,
                );
                if !ui.status.is_empty() {
                    let status = quick_controls_fit_label(atlas, &ui.status, rects.modal[2] - 16.0);
                    batch.text(
                        atlas,
                        &status,
                        rects.modal[0] + 8.0,
                        rects.modal[1] + 141.0,
                        rgba(240, 190, 100, 255),
                        false,
                    );
                } else {
                    let pairs = quick_controls_fit_label(
                        atlas,
                        &slot_pair_summary(&draft.sources, &draft.targets),
                        rects.modal[2] - 16.0,
                    );
                    batch.text(
                        atlas,
                        &pairs,
                        rects.modal[0] + 8.0,
                        rects.modal[1] + 141.0,
                        rgba(184, 192, 208, 255),
                        false,
                    );
                }
            } else {
                let item_label = format!(
                    "{}: {}",
                    lang::tr("a3.quick_controls.item", &[]),
                    self.quick_control_item_label(&draft.item)
                );
                let item_label = quick_controls_fit_label(atlas, &item_label, rects.item[2] - 8.0);
                ui::button(
                    batch,
                    atlas,
                    rects.item[0],
                    rects.item[1],
                    rects.item[2],
                    rects.item[3],
                    &Text::literal(item_label),
                    true,
                    inside(cursor, rects.item),
                );
                ui::button(
                    batch,
                    atlas,
                    rects.slot_minus[0],
                    rects.slot_minus[1],
                    rects.slot_minus[2],
                    rects.slot_minus[3],
                    &Text::literal("-"),
                    true,
                    inside(cursor, rects.slot_minus),
                );
                let slot_label = format!(
                    "{}: {}",
                    lang::tr("a3.quick_controls.slot", &[]),
                    draft.hotbar_slot + 1
                );
                let slot_x = rects.slot_minus[0] + rects.slot_minus[2] + 2.0;
                let slot_w = (rects.slot_plus[0] - slot_x - 2.0).max(10.0);
                let slot_shown = quick_controls_fit_label(atlas, &slot_label, slot_w);
                let tw = atlas.font.width_text(&Text::literal(slot_shown.as_str()));
                batch.text(
                    atlas,
                    &slot_shown,
                    slot_x + (slot_w - tw) * 0.5,
                    rects.slot_minus[1] + 6.0,
                    rgba(240, 242, 248, 255),
                    false,
                );
                ui::button(
                    batch,
                    atlas,
                    rects.slot_plus[0],
                    rects.slot_plus[1],
                    rects.slot_plus[2],
                    rects.slot_plus[3],
                    &Text::literal("+"),
                    true,
                    inside(cursor, rects.slot_plus),
                );
                if !ui.status.is_empty() {
                    let status = quick_controls_fit_label(atlas, &ui.status, rects.modal[2] - 16.0);
                    batch.text(
                        atlas,
                        &status,
                        rects.modal[0] + 8.0,
                        rects.modal[1] + 132.0,
                        rgba(240, 190, 100, 255),
                        false,
                    );
                }
            }
            let auto_label = format!(
                "{}: {}",
                lang::tr("a3.quick_controls.auto_close", &[]),
                if draft.auto_close {
                    lang::tr("a3.quick_controls.on", &[])
                } else {
                    lang::tr("a3.quick_controls.off", &[])
                }
            );
            ui::button(
                batch,
                atlas,
                rects.auto_close[0],
                rects.auto_close[1],
                rects.auto_close[2],
                rects.auto_close[3],
                &Text::literal(quick_controls_fit_label(
                    atlas,
                    &auto_label,
                    rects.auto_close[2] - 6.0,
                )),
                true,
                inside(cursor, rects.auto_close),
            );
            let enabled_label = format!(
                "{}: {}",
                lang::tr("a3.quick_controls.enabled", &[]),
                if draft.enabled {
                    lang::tr("a3.quick_controls.on", &[])
                } else {
                    lang::tr("a3.quick_controls.off", &[])
                }
            );
            ui::button(
                batch,
                atlas,
                rects.enabled[0],
                rects.enabled[1],
                rects.enabled[2],
                rects.enabled[3],
                &Text::literal(quick_controls_fit_label(
                    atlas,
                    &enabled_label,
                    rects.enabled[2] - 6.0,
                )),
                true,
                inside(cursor, rects.enabled),
            );
            for (rect, key, action) in [
                (rects.save, "a3.quick_controls.save", 0u8),
                (rects.cancel, "a3.quick_controls.cancel", 1),
                (rects.look, "a3.quick_controls.look", 2),
                (rects.position, "a3.look.position", 3),
            ] {
                ui::button(
                    batch,
                    atlas,
                    rect[0],
                    rect[1],
                    rect[2],
                    rect[3],
                    &Text::translate(key, &[]),
                    true,
                    inside(cursor, rect) || (action == 2 && ui.look_open),
                );
            }
            return;
        }
        let layout = quick_controls_list_layout(w, h, &ui.buttons, ui.list_page);
        batch.fill(
            atlas,
            layout.modal[0],
            layout.modal[1],
            layout.modal[2],
            layout.modal[3],
            rgba(76, 84, 104, 245),
        );
        batch.fill(
            atlas,
            layout.modal[0] + 1.0,
            layout.modal[1] + 1.0,
            layout.modal[2] - 2.0,
            layout.modal[3] - 2.0,
            rgba(16, 18, 24, 248),
        );
        let title = quick_controls_fit_label(
            atlas,
            &lang::tr("a3.quick_controls.title", &[]),
            layout.modal[2] - 16.0,
        );
        batch.text(
            atlas,
            &title,
            layout.modal[0] + 8.0,
            layout.modal[1] + 8.0,
            rgba(240, 242, 248, 255),
            false,
        );
        if ui.buttons.is_empty() {
            let empty = quick_controls_fit_label(
                atlas,
                &lang::tr("a3.quick_controls.empty", &[]),
                layout.modal[2] - 16.0,
            );
            batch.text(
                atlas,
                &empty,
                layout.modal[0] + 8.0,
                layout.modal[1] + 44.0,
                rgba(184, 192, 208, 255),
                false,
            );
        }
        for (index, row) in &layout.rows {
            let Some(button) = ui.buttons.get(*index) else {
                continue;
            };
            batch.fill(
                atlas,
                row.row[0],
                row.row[1],
                row.row[2],
                row.row[3],
                rgba(28, 32, 42, 220),
            );
            let name = quick_controls_fit_label(atlas, &button.name, row.name[2] - 4.0);
            batch.text(
                atlas,
                &name,
                row.name[0] + 2.0,
                row.name[1] + 6.0,
                rgba(240, 242, 248, 255),
                false,
            );
            let toggle = if button.enabled {
                lang::tr("a3.quick_controls.on", &[])
            } else {
                lang::tr("a3.quick_controls.off", &[])
            };
            ui::button(
                batch,
                atlas,
                row.toggle[0],
                row.toggle[1],
                row.toggle[2],
                row.toggle[3],
                &Text::literal(toggle),
                true,
                inside(cursor, row.toggle),
            );
            ui::button(
                batch,
                atlas,
                row.edit[0],
                row.edit[1],
                row.edit[2],
                row.edit[3],
                &Text::translate("a3.quick_controls.edit", &[]),
                true,
                inside(cursor, row.edit),
            );
            ui::button(
                batch,
                atlas,
                row.delete[0],
                row.delete[1],
                row.delete[2],
                row.delete[3],
                &Text::translate("a3.quick_controls.delete", &[]),
                true,
                inside(cursor, row.delete),
            );
        }
        if layout.pages > 1 {
            ui::button(
                batch,
                atlas,
                layout.prev_button[0],
                layout.prev_button[1],
                layout.prev_button[2],
                layout.prev_button[3],
                &Text::literal("<"),
                true,
                inside(cursor, layout.prev_button),
            );
            ui::button(
                batch,
                atlas,
                layout.next_button[0],
                layout.next_button[1],
                layout.next_button[2],
                layout.next_button[3],
                &Text::literal(">"),
                true,
                inside(cursor, layout.next_button),
            );
        }
        ui::button(
            batch,
            atlas,
            layout.new_button[0],
            layout.new_button[1],
            layout.new_button[2],
            layout.new_button[3],
            &Text::translate("a3.quick_controls.new", &[]),
            true,
            inside(cursor, layout.new_button),
        );
        ui::button(
            batch,
            atlas,
            layout.close_button[0],
            layout.close_button[1],
            layout.close_button[2],
            layout.close_button[3],
            &Text::translate("a3.quick_controls.close", &[]),
            true,
            inside(cursor, layout.close_button),
        );
    }

    /// A click while the Survival inventory is open. Returns true when the
    /// quick controls consumed it.
    pub(in crate::game) fn inventory_quick_controls_click(
        &mut self,
        batch: &HudBatch,
        _right: bool,
    ) -> bool {
        if !self.survival_inventory_open() {
            return false;
        }
        self.quick_controls_ensure_loaded();
        let cursor = self.client.cursor;
        let (w, h) = (batch.width, batch.height);
        if self.client.inventory_quick_controls.selecting_item {
            let (slot, _) = self.target_at(batch);
            // Main inventory, hotbar and offhand can all provide the item.
            let chosen = slot
                .filter(|slot| *slot < 36 || *slot == 504)
                .and_then(|slot| self.slot_view(slot))
                .map(|stack| stack.item.to_string());
            let ui = &mut self.client.inventory_quick_controls;
            if let Some(item) = chosen {
                if let Some(draft) = ui.editing.as_mut() {
                    draft.item = item;
                    ui.status.clear();
                }
            } else {
                ui.status = lang::tr("a3.quick_controls.no_item", &[]);
            }
            ui.selecting_item = false;
            return true;
        }
        if self.client.inventory_quick_controls.selecting_slots {
            // Source picking uses the real inventory. The Top bar's Done keeps
            // the selected locations; Cancel restores the earlier list; taps on
            // anything else do not leave the mode.
            let (_, oy) = self.inventory_origin(batch);
            let (_, _, done, cancel) = source_pick_bar_rects(w, oy);
            if inside(cursor, done) {
                let ui = &mut self.client.inventory_quick_controls;
                ui.selecting_slots = false;
                ui.sources_snapshot = None;
                ui.status.clear();
                return true;
            }
            if inside(cursor, cancel) {
                let ui = &mut self.client.inventory_quick_controls;
                if let (Some(snapshot), Some(draft)) =
                    (ui.sources_snapshot.take(), ui.editing.as_mut())
                {
                    draft.sources = snapshot;
                }
                ui.selecting_slots = false;
                ui.status.clear();
                return true;
            }
            let (slot, _) = self.target_at(batch);
            let mut changed = false;
            let mut capped = false;
            let ui = &mut self.client.inventory_quick_controls;
            if let Some(draft) = ui.editing.as_mut() {
                if let Some(slot) = slot.filter(|s| valid_source_slot(*s as u16)) {
                    let slot = slot as u16;
                    changed = toggle_source_slot(&mut draft.sources, slot);
                    capped = !changed && draft.sources.len() >= 9 && !draft.sources.contains(&slot);
                }
            } else {
                ui.selecting_slots = false;
            }
            if changed {
                ui.status.clear();
            } else if capped {
                ui.status = lang::tr("a3.quick_controls.error_pairs", &[]);
            }
            return true;
        }
        if self.client.inventory_quick_controls.positioning {
            let (_, save, cancel) = position_bar_rects(w);
            let Some(orig) = self
                .client
                .inventory_quick_controls
                .editing
                .as_ref()
                .map(|d| d.look)
            else {
                let ui = &mut self.client.inventory_quick_controls;
                ui.positioning = false;
                ui.position_original = None;
                ui.position_drag = None;
                return true;
            };
            if inside(cursor, save) {
                let mut look = orig;
                look.clamp_to_screen(w, h, POSITION_TOP);
                let index = self.client.inventory_quick_controls.editing_index;
                if let Some(draft) = self.client.inventory_quick_controls.editing.as_mut() {
                    draft.look = look;
                }
                let mut saved = true;
                if let Some(index) = index {
                    if let Some(button) =
                        self.client.inventory_quick_controls.buttons.get_mut(index)
                    {
                        button.look = look;
                    }
                    saved = self.quick_controls_save_file();
                }
                let ui = &mut self.client.inventory_quick_controls;
                ui.positioning = false;
                ui.position_original = None;
                ui.position_drag = None;
                ui.status = if saved {
                    String::new()
                } else {
                    lang::tr("a3.quick_controls.save_failed", &[])
                };
                return true;
            }
            if inside(cursor, cancel) {
                let ui = &mut self.client.inventory_quick_controls;
                if let (Some(snapshot), Some(draft)) =
                    (ui.position_original.take(), ui.editing.as_mut())
                {
                    draft.look = snapshot;
                }
                ui.positioning = false;
                ui.position_drag = None;
                return true;
            }
            let rect = quick_control_position_rect(orig, w, h);
            if let Some(corner) = handle_at(rect, cursor) {
                self.client.inventory_quick_controls.position_drag = Some(PositionDrag::Resize {
                    orig: rect,
                    corner,
                    grab_x: cursor.0,
                    grab_y: cursor.1,
                });
                return true;
            }
            if inside(cursor, rect) {
                self.client.inventory_quick_controls.position_drag = Some(PositionDrag::Move {
                    orig_x: rect[0],
                    orig_y: rect[1],
                    grab_x: cursor.0,
                    grab_y: cursor.1,
                });
            }
            return true;
        }
        if self.client.inventory_quick_controls.look_open {
            let opts = LookEditorOptions::default();
            let layout = look_editor_layout(w, h, opts);
            if let Some(action) = look_editor_click(&layout, cursor) {
                match action {
                    LookAction::Background(_) | LookAction::Border(_) => {
                        let mut draft = self
                            .client
                            .inventory_quick_controls
                            .editing
                            .clone()
                            .map(|d| d.look)
                            .unwrap_or_default();
                        apply_look_action(&mut draft, action);
                        if let Some(editing) = self.client.inventory_quick_controls.editing.as_mut()
                        {
                            editing.look = draft;
                        }
                    }
                    LookAction::Save => {
                        let ui = &mut self.client.inventory_quick_controls;
                        ui.look_open = false;
                        ui.look_snapshot = None;
                    }
                    LookAction::Cancel => {
                        let ui = &mut self.client.inventory_quick_controls;
                        if let (Some(snapshot), Some(editing)) =
                            (ui.look_snapshot.take(), ui.editing.as_mut())
                        {
                            editing.look = snapshot;
                        }
                        ui.look_open = false;
                    }
                    LookAction::Position | LookAction::ToggleAutoClose => {}
                }
            }
            return true;
        }
        if self.client.inventory_quick_controls.editing.is_some() {
            let rects = quick_controls_form_rects(w, h);
            if !inside(cursor, rects.modal) {
                return true;
            }
            if inside(cursor, rects.name) {
                let ui = &mut self.client.inventory_quick_controls;
                ui.name_focused = true;
                ui.keyboard_request = true;
                ui.status.clear();
            } else if inside(cursor, rects.mode_item) || inside(cursor, rects.mode_slots) {
                if let Some(draft) = self.client.inventory_quick_controls.editing.as_mut() {
                    draft.mode = if inside(cursor, rects.mode_slots) {
                        MODE_SLOTS
                    } else {
                        MODE_ITEM
                    };
                }
                let ui = &mut self.client.inventory_quick_controls;
                ui.name_focused = false;
                ui.keyboard_request = false;
                ui.selecting_item = false;
                ui.selecting_slots = false;
                ui.status.clear();
            } else if inside(cursor, rects.item) || inside(cursor, rects.sources) {
                // Item and Sources share this field row, one per mode.
                let slots_mode = self
                    .client
                    .inventory_quick_controls
                    .editing
                    .as_ref()
                    .is_some_and(|d| d.mode == MODE_SLOTS);
                if slots_mode {
                    let ui = &mut self.client.inventory_quick_controls;
                    ui.selecting_slots = true;
                    ui.sources_snapshot = ui.editing.as_ref().map(|d| d.sources.clone());
                    ui.name_focused = false;
                    ui.keyboard_request = false;
                    ui.status.clear();
                } else {
                    self.client.inventory_quick_controls.item_picker_requested();
                }
            } else if inside(cursor, rects.slot_minus) {
                if let Some(draft) = self.client.inventory_quick_controls.editing.as_mut() {
                    draft.hotbar_slot = if draft.hotbar_slot == 0 {
                        8
                    } else {
                        draft.hotbar_slot - 1
                    };
                }
                self.client.inventory_quick_controls.name_focused = false;
            } else if inside(cursor, rects.slot_plus) {
                if let Some(draft) = self.client.inventory_quick_controls.editing.as_mut() {
                    draft.hotbar_slot = (draft.hotbar_slot + 1) % 9;
                }
                self.client.inventory_quick_controls.name_focused = false;
            } else if let Some(index) = rects.target_buttons.iter().position(|r| inside(cursor, *r))
            {
                if let Some(draft) = self.client.inventory_quick_controls.editing.as_mut()
                    && draft.mode == MODE_SLOTS
                {
                    let target = index as u8;
                    if let Some(pos) = draft.targets.iter().position(|&t| t == target) {
                        draft.targets.remove(pos);
                    } else if draft.targets.len() < 9 {
                        draft.targets.push(target);
                    }
                    draft.hotbar_slot = draft.targets.first().copied().unwrap_or(0);
                }
                let ui = &mut self.client.inventory_quick_controls;
                ui.name_focused = false;
                ui.status.clear();
            } else if inside(cursor, rects.auto_close) {
                if let Some(draft) = self.client.inventory_quick_controls.editing.as_mut() {
                    draft.auto_close = !draft.auto_close;
                }
                self.client.inventory_quick_controls.name_focused = false;
            } else if inside(cursor, rects.enabled) {
                if let Some(draft) = self.client.inventory_quick_controls.editing.as_mut() {
                    draft.enabled = !draft.enabled;
                }
                self.client.inventory_quick_controls.name_focused = false;
            } else if inside(cursor, rects.look) {
                let ui = &mut self.client.inventory_quick_controls;
                ui.look_open = true;
                ui.look_snapshot = ui.editing.as_ref().map(|d| d.look);
                ui.name_focused = false;
                ui.keyboard_request = false;
                ui.selecting_item = false;
                ui.selecting_slots = false;
                ui.sources_snapshot = None;
            } else if inside(cursor, rects.position) {
                let ui = &mut self.client.inventory_quick_controls;
                let mut look = ui.editing.as_ref().map(|d| d.look).unwrap_or_default();
                ui.position_original = Some(look);
                if !look.has_position() {
                    look.sanitize();
                    let bw = look.width.min((w - 8.0).max(40.0));
                    look.x = ((w - bw) * 0.5).floor().max(2.0);
                    look.y = POSITION_TOP + 8.0;
                }
                look.clamp_to_screen(w, h, POSITION_TOP);
                if let Some(draft) = ui.editing.as_mut() {
                    draft.look = look;
                }
                ui.positioning = true;
                ui.position_drag = None;
                ui.name_focused = false;
                ui.keyboard_request = false;
                ui.selecting_item = false;
                ui.selecting_slots = false;
                ui.status.clear();
            } else if inside(cursor, rects.save) {
                self.quick_controls_save_form();
            } else if inside(cursor, rects.cancel) {
                let ui = &mut self.client.inventory_quick_controls;
                ui.editing = None;
                ui.editing_index = None;
                ui.name_focused = false;
                ui.keyboard_request = false;
                ui.look_open = false;
                ui.look_snapshot = None;
                ui.selecting_item = false;
                ui.selecting_slots = false;
                ui.sources_snapshot = None;
                ui.positioning = false;
                ui.position_original = None;
                ui.position_drag = None;
                ui.status.clear();
            }
            return true;
        }
        if self.client.inventory_quick_controls.modal_open {
            let ui = self.client.inventory_quick_controls.clone();
            let layout = quick_controls_list_layout(w, h, &ui.buttons, ui.list_page);
            if !inside(cursor, layout.modal) {
                self.client.inventory_quick_controls.modal_open = false;
                self.client.inventory_quick_controls.list_page = layout.page;
                return true;
            }
            self.client.inventory_quick_controls.list_page = layout.page;
            if inside(cursor, layout.new_button) {
                let ui = &mut self.client.inventory_quick_controls;
                ui.editing = Some(QuickControlDraft::new_empty());
                ui.editing_index = None;
                ui.name_focused = false;
                ui.status.clear();
                return true;
            }
            if inside(cursor, layout.close_button) {
                self.client.inventory_quick_controls.modal_open = false;
                return true;
            }
            if layout.pages > 1 && inside(cursor, layout.prev_button) {
                let page = &mut self.client.inventory_quick_controls.list_page;
                *page = if *page == 0 {
                    layout.pages - 1
                } else {
                    *page - 1
                };
                return true;
            }
            if layout.pages > 1 && inside(cursor, layout.next_button) {
                let page = &mut self.client.inventory_quick_controls.list_page;
                *page = (*page + 1) % layout.pages;
                return true;
            }
            for (index, row) in &layout.rows {
                if inside(cursor, row.toggle) {
                    if let Some(button) =
                        self.client.inventory_quick_controls.buttons.get_mut(*index)
                    {
                        button.enabled = !button.enabled;
                    }
                    let saved = self.quick_controls_save_file();
                    self.client.inventory_quick_controls.status = if saved {
                        String::new()
                    } else {
                        lang::tr("a3.quick_controls.save_failed", &[])
                    };
                    return true;
                }
                if inside(cursor, row.edit) || inside(cursor, row.name) {
                    if let Some(button) = self
                        .client
                        .inventory_quick_controls
                        .buttons
                        .get(*index)
                        .cloned()
                    {
                        let ui = &mut self.client.inventory_quick_controls;
                        ui.editing = Some(QuickControlDraft::from_button(&button));
                        ui.editing_index = Some(*index);
                        ui.name_focused = false;
                        ui.status.clear();
                    }
                    return true;
                }
                if inside(cursor, row.delete) {
                    {
                        let buttons = &mut self.client.inventory_quick_controls.buttons;
                        if *index < buttons.len() {
                            buttons.remove(*index);
                        }
                    }
                    let saved = self.quick_controls_save_file();
                    self.client.inventory_quick_controls.status = if saved {
                        String::new()
                    } else {
                        lang::tr("a3.quick_controls.save_failed", &[])
                    };
                    return true;
                }
            }
            return true;
        }
        let (_ox, oy) = self.inventory_origin(batch);
        let top = quick_controls_top_layout(w, oy, &self.client.inventory_quick_controls.buttons);
        if inside(cursor, top.manage) {
            let ui = &mut self.client.inventory_quick_controls;
            ui.modal_open = true;
            ui.editing = None;
            ui.selecting_item = false;
            ui.status.clear();
            return true;
        }
        if let Some(rect) = top.more {
            if inside(cursor, rect) {
                let ui = &mut self.client.inventory_quick_controls;
                ui.modal_open = true;
                ui.editing = None;
                ui.selecting_item = false;
                ui.status.clear();
                return true;
            }
        }
        for (index, rect) in &top.buttons {
            let Some(button) = self.client.inventory_quick_controls.buttons.get(*index) else {
                continue;
            };
            let display = quick_control_display_rect(button, *rect, w, h);
            if inside(cursor, display) {
                self.activate_inventory_quick_control(*index);
                return true;
            }
        }
        false
    }

    /// Whether a touch at `p` is on the edited inventory quick button or one of
    /// its corner handles. Android uses this to send a direct press and drag.
    pub(in crate::game) fn inventory_quick_control_position_hit(
        &self,
        p: (f32, f32),
        w: f32,
        h: f32,
    ) -> bool {
        let ui = &self.client.inventory_quick_controls;
        if !ui.positioning {
            return false;
        }
        let Some(look) = ui.editing.as_ref().map(|d| d.look) else {
            return false;
        };
        let rect = quick_control_position_rect(look, w, h);
        handle_at(rect, p).is_some() || inside(p, rect)
    }

    /// Updates the edited inventory quick button while it or a corner handle is
    /// dragged in the position editor.
    pub(in crate::game) fn inventory_quick_controls_drag(
        &mut self,
        cursor: (f32, f32),
        w: f32,
        h: f32,
    ) -> bool {
        if !self.client.inventory_quick_controls.positioning {
            return false;
        }
        let Some(drag) = self.client.inventory_quick_controls.position_drag else {
            return false;
        };
        let Some(orig) = self
            .client
            .inventory_quick_controls
            .editing
            .as_ref()
            .map(|d| d.look)
        else {
            return false;
        };
        let start = quick_control_position_rect(orig, w, h);
        let next = match drag {
            PositionDrag::Move {
                orig_x,
                orig_y,
                grab_x,
                grab_y,
            } => QuickLook {
                x: orig_x + cursor.0 - grab_x,
                y: orig_y + cursor.1 - grab_y,
                width: start[2],
                height: start[3],
                ..orig
            },
            PositionDrag::Resize {
                orig: rect,
                corner,
                grab_x,
                grab_y,
            } => {
                let geom = resized_rect(rect, corner, grab_x, grab_y, cursor, w, h);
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
        next.clamp_to_screen(w, h, POSITION_TOP);
        if let Some(draft) = self.client.inventory_quick_controls.editing.as_mut() {
            draft.look = next;
        }
        true
    }

    /// Drag entry point from the screen's cursor-move path.
    pub(in crate::game) fn inventory_quick_controls_drag_cursor(&mut self) -> bool {
        if !self.client.inventory_quick_controls.positioning || !self.survival_inventory_open() {
            return false;
        }
        let size = self
            .client
            .renderer
            .0
            .as_ref()
            .map_or([1280, 720], |r| [r.config.width, r.config.height]);
        let b = self.interface_batch(size);
        let (w, h) = (b.width, b.height);
        let cursor = self.client.cursor;
        self.inventory_quick_controls_drag(cursor, w, h)
    }

    pub(in crate::game) fn inventory_quick_controls_release(&mut self) -> bool {
        if self.client.inventory_quick_controls.positioning
            && self
                .client
                .inventory_quick_controls
                .position_drag
                .take()
                .is_some()
        {
            return true;
        }
        false
    }

    fn quick_controls_save_form(&mut self) -> bool {
        let Some(draft) = self.client.inventory_quick_controls.editing.clone() else {
            return false;
        };
        let button = match draft.validate() {
            Ok(button) => button,
            Err(message) => {
                self.client.inventory_quick_controls.status = message;
                return false;
            }
        };
        let index = self.client.inventory_quick_controls.editing_index;
        let buttons = &mut self.client.inventory_quick_controls.buttons;
        if let Some(index) = index {
            if let Some(existing) = buttons.get_mut(index) {
                *existing = button;
            } else {
                buttons.push(button);
            }
        } else {
            buttons.push(button);
        }
        let saved = self.quick_controls_save_file();
        let ui = &mut self.client.inventory_quick_controls;
        ui.editing = None;
        ui.editing_index = None;
        ui.name_focused = false;
        ui.keyboard_request = false;
        ui.modal_open = true;
        ui.status = if saved {
            String::new()
        } else {
            lang::tr("a3.quick_controls.save_failed", &[])
        };
        saved
    }

    /// Activates the saved button at `index`. Returns true when the inventory
    /// transaction was handled (including a no-op when the item is already in
    /// the destination slot).
    pub(in crate::game) fn activate_inventory_quick_control(&mut self, index: usize) -> bool {
        if !self.survival_inventory_open() || self.common.carried.is_some() {
            self.client
                .titles
                .set_overlay(Text::translate("a3.quick_controls.unavailable", &[]), false);
            return false;
        }
        let Some(button) = self
            .client
            .inventory_quick_controls
            .buttons
            .get(index)
            .cloned()
        else {
            return false;
        };
        if !button.enabled {
            return false;
        }
        if button.mode == MODE_SLOTS {
            return self.activate_inventory_quick_slots(&button);
        }
        let destination = usize::from(button.hotbar_slot);
        let item = button.item.trim();
        if item.is_empty() || destination >= 9 || self.common.inventory.len() < 36 {
            self.client
                .titles
                .set_overlay(Text::translate("a3.quick_controls.invalid", &[]), false);
            return false;
        }
        if self.common.inventory[destination]
            .as_ref()
            .is_some_and(|stack| stack.item.as_ref() == item)
        {
            return true;
        }
        let source = match quick_control_find_source(
            &self.common.inventory,
            self.common.offhand.as_ref(),
            item,
            destination,
        ) {
            Ok(None) => {
                self.client
                    .titles
                    .set_overlay(Text::translate("a3.quick_controls.missing", &[]), false);
                return true;
            }
            Ok(Some(slot)) => slot,
            Err(()) => return false,
        };
        let handled = self.click_open_inventory(Some(source), destination as i32, Input::Swap);
        if handled && button.auto_close {
            self.close_inventory_key();
        }
        if !handled {
            self.client
                .titles
                .set_overlay(Text::translate("a3.quick_controls.failed", &[]), false);
        }
        handled
    }

    /// Slot-based activation: each selected source location's current stack goes
    /// to its paired hotbar destination, in selection order, using the open menu's
    /// normal SWAP action. An occupied destination swaps, so no item is lost.
    fn activate_inventory_quick_slots(&mut self, button: &InventoryQuickControl) -> bool {
        if button.sources.is_empty() || button.sources.len() != button.targets.len() {
            self.client
                .titles
                .set_overlay(Text::translate("a3.quick_controls.invalid", &[]), false);
            return false;
        }
        let mut seen_sources = std::collections::BTreeSet::new();
        let mut seen_targets = std::collections::BTreeSet::new();
        if button
            .sources
            .iter()
            .any(|s| !valid_source_slot(*s) || !seen_sources.insert(*s))
            || button
                .targets
                .iter()
                .any(|t| *t > 8 || !seen_targets.insert(*t))
        {
            self.client
                .titles
                .set_overlay(Text::translate("a3.quick_controls.invalid", &[]), false);
            return false;
        }
        let mut handled_any = false;
        let mut empty = false;
        let mut failed = false;
        let pairs: Vec<(u16, u8)> = button
            .sources
            .iter()
            .copied()
            .zip(button.targets.iter().copied())
            .collect();
        for (source, destination) in pairs {
            let source = source as usize;
            let destination = usize::from(destination);
            if source == destination {
                handled_any = true;
                continue;
            }
            if self.slot_view(source).is_none() {
                empty = true;
                continue;
            }
            if self.common.carried.is_some() {
                failed = true;
                break;
            }
            if self.click_open_inventory(Some(source), destination as i32, Input::Swap) {
                handled_any = true;
            } else {
                failed = true;
            }
        }
        if empty {
            self.client.titles.set_overlay(
                Text::translate("a3.quick_controls.empty_source", &[]),
                false,
            );
        } else if failed || !handled_any {
            self.client
                .titles
                .set_overlay(Text::translate("a3.quick_controls.failed", &[]), false);
        }
        let complete = handled_any && !empty && !failed;
        if complete && button.auto_close {
            self.close_inventory_key();
        }
        complete
    }

    pub(in crate::game) fn quick_controls_type(&mut self, text: &str) {
        let ui = &mut self.client.inventory_quick_controls;
        if !ui.name_focused {
            return;
        }
        let Some(draft) = ui.editing.as_mut() else {
            return;
        };
        for ch in text.chars() {
            if ch.is_control() || draft.name.chars().count() >= QUICK_CONTROLS_NAME_MAX {
                continue;
            }
            draft.name.push(ch);
        }
    }

    pub(in crate::game) fn quick_controls_backspace(&mut self) {
        let ui = &mut self.client.inventory_quick_controls;
        if !ui.name_focused {
            return;
        }
        if let Some(draft) = ui.editing.as_mut() {
            draft.name.pop();
        }
    }

    /// Desktop key handling while the quick controls overlay is open. All keys
    /// are consumed so the inventory does not act under the dialog.
    pub(in crate::game) fn quick_controls_key(&mut self, key: KeyCode) -> bool {
        if !self.client.inventory_quick_controls.overlay_open() {
            return false;
        }
        if self.client.inventory_quick_controls.selecting_item {
            if key == KeyCode::Escape {
                self.client.inventory_quick_controls.selecting_item = false;
            }
            return true;
        }
        if self.client.inventory_quick_controls.selecting_slots {
            if key == KeyCode::Escape {
                let ui = &mut self.client.inventory_quick_controls;
                if let (Some(snapshot), Some(draft)) =
                    (ui.sources_snapshot.take(), ui.editing.as_mut())
                {
                    draft.sources = snapshot;
                }
                ui.selecting_slots = false;
                ui.status.clear();
            }
            return true;
        }
        if self.client.inventory_quick_controls.positioning {
            if key == KeyCode::Escape {
                let ui = &mut self.client.inventory_quick_controls;
                if let (Some(snapshot), Some(draft)) =
                    (ui.position_original.take(), ui.editing.as_mut())
                {
                    draft.look = snapshot;
                }
                ui.positioning = false;
                ui.position_drag = None;
            }
            return true;
        }
        if self.client.inventory_quick_controls.look_open {
            if key == KeyCode::Escape {
                let ui = &mut self.client.inventory_quick_controls;
                if let (Some(snapshot), Some(editing)) =
                    (ui.look_snapshot.take(), ui.editing.as_mut())
                {
                    editing.look = snapshot;
                }
                ui.look_open = false;
            }
            return true;
        }
        if self.client.inventory_quick_controls.editing.is_some() {
            match key {
                KeyCode::Escape => {
                    let ui = &mut self.client.inventory_quick_controls;
                    ui.editing = None;
                    ui.editing_index = None;
                    ui.selecting_item = false;
                    ui.selecting_slots = false;
                    ui.look_open = false;
                    ui.positioning = false;
                    ui.position_original = None;
                    ui.position_drag = None;
                    ui.name_focused = false;
                    ui.keyboard_request = false;
                    ui.status.clear();
                }
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    self.quick_controls_save_form();
                }
                KeyCode::Backspace if self.client.inventory_quick_controls.name_focused => {
                    self.quick_controls_backspace();
                }
                _ => {}
            }
            return true;
        }
        if self.client.inventory_quick_controls.modal_open {
            if key == KeyCode::Escape {
                self.client.inventory_quick_controls.modal_open = false;
                self.client.inventory_quick_controls.status.clear();
            }
            return true;
        }
        false
    }

    /// Text from Android's system keyboard while a quick control name is focused.
    pub(in crate::game) fn quick_controls_android_output(
        &mut self,
        out: &sunrise_client::android_control_keyboard::Output,
    ) -> bool {
        use sunrise_client::android_control_keyboard::Output;
        if !self.client.inventory_quick_controls.name_focused {
            return false;
        }
        let mut done = false;
        match out {
            Output::Text(text) => self.quick_controls_type(text),
            Output::Backspace | Output::Key(KeyCode::Backspace) => {
                self.quick_controls_backspace();
            }
            Output::Enter | Output::Close | Output::Key(KeyCode::Enter | KeyCode::Escape) => {
                done = true;
            }
            Output::Key(_) => {}
        }
        if done {
            self.client.inventory_quick_controls.name_focused = false;
            self.client.inventory_quick_controls.keyboard_request = false;
        }
        true
    }

    pub(in crate::game) fn quick_controls_keyboard_requested(&mut self) -> bool {
        std::mem::take(&mut self.client.inventory_quick_controls.keyboard_request)
    }
}

trait QuickControlUiExt {
    fn item_picker_requested(&mut self);
}

impl QuickControlUiExt for InventoryQuickControlsUi {
    fn item_picker_requested(&mut self) {
        self.selecting_item = true;
        self.name_focused = false;
        self.keyboard_request = false;
        self.status.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(name: &str, item: &str, slot: u8, enabled: bool) -> InventoryQuickControl {
        InventoryQuickControl {
            name: name.into(),
            item: item.into(),
            hotbar_slot: slot,
            auto_close: false,
            enabled,
            mode: MODE_ITEM,
            sources: Vec::new(),
            targets: Vec::new(),
            look: QuickLook::default(),
        }
    }

    fn stack(item: &str, count: u32) -> Option<ItemStack> {
        Some(ItemStack {
            item: item.into(),
            count,
            damage: 0,
            extra: None,
        })
    }

    #[test]
    fn loads_and_saves_only_valid_buttons() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("quick-controls.json");
        let raw = br#"{"buttons":[
            {"name":"  Sword ","item":"minecraft:iron_sword","hotbar_slot":2,"auto_close":true},
            {"name":"","item":"minecraft:bread","hotbar_slot":99},
            {"name":"Broken","item":"","hotbar_slot":1}
        ]}"#;
        let buttons = parse_quick_controls(raw);
        assert_eq!(buttons.len(), 2);
        assert_eq!(buttons[0].name, "Sword");
        assert!(!buttons[1].name.is_empty());
        assert!(buttons[1].name.chars().count() <= QUICK_CONTROLS_NAME_MAX);
        assert_eq!(buttons[1].hotbar_slot, 8);
        assert!(buttons[0].enabled);
        save_quick_controls(&path, &buttons).unwrap();
        assert_eq!(load_quick_controls(&path), buttons);
    }

    #[test]
    fn missing_or_broken_file_loads_no_buttons() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load_quick_controls(&dir.path().join("none.json")).is_empty());
        let path = dir.path().join("broken.json");
        std::fs::write(&path, b"not json").unwrap();
        assert!(load_quick_controls(&path).is_empty());
    }

    #[test]
    fn finds_item_in_hotbar_main_inventory_and_offhand() {
        let mut inv = vec![None; 36];
        inv[2] = stack("minecraft:bread", 1);
        inv[20] = stack("minecraft:iron_sword", 1);
        // Already in the destination: no move needed.
        assert_eq!(
            quick_control_find_source(&inv, None, "minecraft:bread", 2),
            Ok(None)
        );
        // Found in the main inventory and swaps into hotbar slot 0.
        assert_eq!(
            quick_control_find_source(&inv, None, "minecraft:iron_sword", 0),
            Ok(Some(20))
        );
        // Found in another hotbar slot.
        assert_eq!(
            quick_control_find_source(&inv, None, "minecraft:bread", 8),
            Ok(Some(2))
        );
        // Missing item.
        assert_eq!(
            quick_control_find_source(&inv, None, "minecraft:diamond", 0),
            Ok(None)
        );
        // Invalid destination is rejected.
        assert_eq!(
            quick_control_find_source(&inv, None, "minecraft:bread", 9),
            Err(())
        );
    }

    #[test]
    fn item_mode_finds_the_configured_item_in_the_offhand() {
        let mut inv = vec![None; 36];
        inv[0] = stack("minecraft:stone", 8);
        let offhand = ItemStack {
            item: "minecraft:torch".into(),
            count: 12,
            damage: 0,
            extra: None,
        };
        // Not in the main inventory or hotbar: the offhand is game slot 504.
        assert_eq!(
            quick_control_find_source(&inv, Some(&offhand), "minecraft:torch", 4),
            Ok(Some(504))
        );
        // Main/hotbar still wins before the offhand.
        inv[9] = stack("minecraft:torch", 3);
        assert_eq!(
            quick_control_find_source(&inv, Some(&offhand), "minecraft:torch", 4),
            Ok(Some(9))
        );
        // A zero-count offhand stack is not used.
        let empty = ItemStack {
            count: 0,
            ..offhand.clone()
        };
        let mut inv = vec![None; 36];
        inv[0] = stack("minecraft:stone", 8);
        assert_eq!(
            quick_control_find_source(&inv, Some(&empty), "minecraft:torch", 4),
            Ok(None)
        );
    }

    #[test]
    fn form_rows_and_transforms_do_not_overlap() {
        for (w, h) in [(427.0, 240.0), (320.0, 240.0), (800.0, 360.0)] {
            let r = quick_controls_form_rects(w, h);
            // Item/Sources is a shared row; main inventory target buttons start
            // below it instead of overlapping its bottom two pixels.
            assert!(r.sources[1] + r.sources[3] <= r.target_buttons[0][1]);
            assert!(r.slot_minus[1] + r.slot_minus[3] <= r.auto_close[1]);
            // Look and Position are separate buttons above Save/Cancel.
            assert!(r.look[0] + r.look[2] <= r.position[0]);
            assert!(r.position[0] + r.position[2] <= r.modal[0] + r.modal[2]);
            assert!(r.look[1] + r.look[3] <= r.save[1]);
            assert!(r.save[0] + r.save[2] <= r.cancel[0]);
            assert!(r.cancel[0] + r.cancel[2] <= r.modal[0] + r.modal[2]);
            assert!(r.save[1] + r.save[3] <= r.modal[1] + r.modal[3]);
            assert!(r.position[1] >= r.auto_close[1] + r.auto_close[3]);
        }
    }

    #[test]
    fn each_saved_button_keeps_its_own_position_and_size() {
        let mut a = button("A", "minecraft:bread", 0, true);
        let mut b = button("B", "minecraft:torch", 1, true);
        let slot = [4.0, 10.0, 64.0, 18.0];
        // Unsaved buttons still fill their top-strip cells.
        let da = quick_control_display_rect(&a, slot, 427.0, 240.0);
        let db = quick_control_display_rect(&b, slot, 427.0, 240.0);
        assert_eq!(da, db);
        a.look.x = 12.0;
        a.look.y = 150.0;
        a.look.width = 80.0;
        a.look.height = 22.0;
        b.look.x = 200.0;
        b.look.y = 60.0;
        b.look.width = 60.0;
        b.look.height = 18.0;
        let da = quick_control_display_rect(&a, slot, 427.0, 240.0);
        let db = quick_control_display_rect(&b, slot, 427.0, 240.0);
        assert_eq!(da, [12.0, 150.0, 80.0, 22.0]);
        assert_eq!(db, [200.0, 60.0, 60.0, 18.0]);
        // A position editor move clamps to the safe screen area below its bar.
        let mut look = a.look;
        look.x = 999.0;
        look.y = -50.0;
        let rect = quick_control_position_rect(look, 427.0, 240.0);
        assert_eq!(rect[1], POSITION_TOP);
        assert!(rect[0] + rect[2] <= 425.0);
        assert!(rect[1] + rect[3] <= 238.0);
        // The button and all four corner handles are touch targets.
        assert!(handle_at(rect, (rect[0], rect[1])).is_some());
        assert!(handle_at(rect, (rect[0] + rect[2], rect[1] + rect[3])).is_some());
        assert!(inside(
            (rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5),
            rect
        ));
    }

    #[test]
    fn draft_requires_name_item_and_valid_slot() {
        let mut draft = QuickControlDraft::new_empty();
        assert!(draft.validate().is_err());
        draft.name = "  Eat ".into();
        assert!(draft.validate().is_err());
        draft.item = "minecraft:bread".into();
        draft.hotbar_slot = 8;
        draft.auto_close = true;
        let saved = draft.validate().unwrap();
        assert_eq!(saved.name, "Eat");
        assert_eq!(saved.item, "minecraft:bread");
        assert_eq!(saved.hotbar_slot, 8);
        assert!(saved.auto_close);
        assert!(saved.enabled);
        draft.hotbar_slot = 9;
        assert!(draft.validate().is_err());
    }

    #[test]
    fn slot_mode_requires_matching_one_to_one_pairs_and_accepts_offhand() {
        let mut draft = QuickControlDraft::new_empty();
        draft.name = "Gear".into();
        draft.mode = MODE_SLOTS;
        // No sources yet.
        assert!(draft.validate().is_err());
        draft.sources = vec![9, 20, 504];
        // Three sources, two destinations: the counts must match.
        draft.targets = vec![2, 4];
        assert!(draft.validate().is_err());
        draft.targets = vec![2, 4, 8];
        let saved = draft.validate().unwrap();
        assert_eq!(saved.mode, MODE_SLOTS);
        assert_eq!(saved.sources, vec![9, 20, 504]);
        assert_eq!(saved.targets, vec![2, 4, 8]);
        assert!(saved.item.is_empty());
        // Duplicate source or destination is refused.
        draft.sources = vec![9, 9];
        draft.targets = vec![0, 1];
        assert!(draft.validate().is_err());
        draft.sources = vec![9, 10];
        draft.targets = vec![1, 1];
        assert!(draft.validate().is_err());
        // Armor and offhand are valid sources; unknown slots are not.
        draft.sources = vec![500, 504];
        draft.targets = vec![0, 8];
        assert!(draft.validate().is_ok());
        draft.sources = vec![200, 504];
        assert!(draft.validate().is_err());
    }

    #[test]
    fn slot_mode_round_trips_through_file_and_rejects_empty_pairs() {
        let raw = br#"{"buttons":[
            {"name":"Gear","mode":1,"sources":[9,504],"targets":[0,8],"look":{"style":0,"width":90}},
            {"name":"Bad","mode":1,"sources":[9],"targets":[0,1]},
            {"name":"Empty","mode":1,"sources":[],"targets":[]}
        ]}"#;
        let buttons = parse_quick_controls(raw);
        assert_eq!(buttons.len(), 2);
        assert_eq!(buttons[0].mode, MODE_SLOTS);
        assert_eq!(buttons[0].sources, vec![9, 504]);
        assert_eq!(buttons[0].targets, vec![0, 8]);
        // Mismatched extra destination is trimmed to the source count.
        assert_eq!(buttons[1].sources, vec![9]);
        assert_eq!(buttons[1].targets, vec![0]);
        assert_eq!(buttons[0].look.style, 0);
    }

    #[test]
    fn item_and_slot_modes_have_independent_looks_and_labels() {
        let mut a = button("Bread", "minecraft:bread", 0, true);
        a.look.style = 0;
        let mut b = button("Gear", "", 0, true);
        b.mode = MODE_SLOTS;
        b.sources = vec![9, 504];
        b.targets = vec![2, 4];
        b.look.style = 1;
        b.look.width = 70.0;
        assert_eq!(a.look.style, 0);
        assert_eq!(b.look.style, 1);
        assert_eq!(b.look.width, 70.0);
        assert_eq!(a.look.width, QuickLook::default().width);
        assert!(slot_pair_summary(&b.sources, &b.targets).contains("H3"));
        assert!(slot_pair_summary(&b.sources, &b.targets).contains("H5"));
    }

    #[test]
    fn top_strip_shows_only_enabled_buttons_and_fits_long_names_inside_screen() {
        let buttons = vec![
            button(
                "A very long quick control name that should be clipped",
                "minecraft:bread",
                0,
                true,
            ),
            button("Hidden", "minecraft:bread", 1, false),
            button("Second", "minecraft:bread", 2, true),
        ];
        let layout = quick_controls_top_layout(427.0, 37.0, &buttons);
        assert_eq!(layout.buttons.len(), 2);
        assert_eq!(layout.buttons[0].0, 0);
        assert_eq!(layout.buttons[1].0, 2);
        assert!(layout.buttons.iter().all(|(_, r)| r[2] > 0.0
            && r[0] >= 0.0
            && r[0] + r[2] <= layout.manage[0] - 4.0 + 0.01));
        assert!(layout.manage[0] + layout.manage[2] <= 427.0);
    }

    #[test]
    fn top_strip_shows_a_more_button_when_many_enabled_buttons_exist() {
        let buttons: Vec<_> = (0..30)
            .map(|i| button(&format!("B{i}"), "minecraft:bread", (i % 9) as u8, true))
            .collect();
        let layout = quick_controls_top_layout(427.0, 37.0, &buttons);
        assert!(layout.more.is_some());
        assert!(layout.buttons.len() < buttons.len());
    }

    #[test]
    fn source_picker_selects_multiple_slots_and_offhand_in_order() {
        let mut sources = vec![9u16];
        assert!(toggle_source_slot(&mut sources, 20));
        assert!(toggle_source_slot(&mut sources, 504));
        assert_eq!(sources, vec![9, 20, 504]);
        // A second tap removes the slot, so the picker toggles cleanly.
        assert!(toggle_source_slot(&mut sources, 20));
        assert_eq!(sources, vec![9, 504]);
        // Invalid slots do nothing; at most nine sources are kept.
        assert!(!toggle_source_slot(&mut sources, 200));
        for slot in 10..=16 {
            assert!(toggle_source_slot(&mut sources, slot));
        }
        assert_eq!(sources.len(), 9);
        assert!(!toggle_source_slot(&mut sources, 18));
        assert_eq!(sources.len(), 9);
    }

    #[test]
    fn source_picker_bar_stays_inside_screen_and_does_not_overlap() {
        for (w, oy) in [(427.0, 37.0), (320.0, 37.0), (800.0, 120.0)] {
            let (bar, hint, done, cancel) = source_pick_bar_rects(w, oy);
            assert!(bar[0] >= 0.0 && bar[0] + bar[2] <= w);
            assert!(hint[0] >= bar[0] && hint[0] + hint[2] <= done[0]);
            assert!(done[0] + done[2] <= cancel[0]);
            assert!(cancel[0] + cancel[2] <= w);
            assert!(hint[1] >= bar[1] && hint[1] + hint[3] <= bar[1] + bar[3]);
            assert!(done[1] >= bar[1] && done[1] + done[3] <= bar[1] + bar[3]);
        }
    }

    #[test]
    fn look_preview_cancel_restores_the_saved_look() {
        use crate::game::client_side::quick_look::BG_PALETTE;
        let original = QuickLook::default();
        let snapshot = original;
        let mut draft = original;
        assert!(!apply_look_action(&mut draft, LookAction::Background(4)));
        draft.width = 90.0;
        assert_ne!(draft.bg, original.bg);
        assert_eq!(snapshot.bg, original.bg);
        // Cancel restores exactly what the control had before Look opened.
        draft = snapshot;
        assert_eq!(draft, original);
        assert_eq!(BG_PALETTE.len(), 8);
    }
}
