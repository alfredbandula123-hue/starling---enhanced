//! Starling's part of hud_room.rs, out of Sunrise's file (tools/starling/move_out.py): what Starling
//! adds there lives here, so a sync with Sunrise meets only the `mod` line.
#![allow(clippy::wildcard_imports)]

#[allow(unused_imports)]
use super::*;
use sunrise_client::extras::GuiInterface;
use sunrise_client::hud::{HudBatch, UiScaleView};
use sunrise_gameplay_common::game::Screen;

/// The view used while an interface draws at its own scale (see
/// [`ClientGame::begin_ui_scale`]); it ends with [`ClientGame::end_ui_scale`].
pub(in crate::game) struct UiScaleScope {
    start: usize,
    factor: f32,
    view: Option<UiScaleView>,
}

/// Which edge an independently scaled HUD layer stays attached to.
#[derive(Clone, Copy)]
enum HudAnchor {
    BottomCenter,
    BottomLeft,
    Center,
    TopCenter,
    TopRight,
    RightCenter,
}

/// The HUD works in local safe-area coordinates. Move its vertices and item
/// scissors back into the full frame after drawing it.
pub(in crate::game) struct HudArea {
    pub(super) full: [f32; 2],
    pub(super) origin: [f32; 2],
    pub(super) first_vertex: usize,
    pub(super) first_blend: usize,
}

impl HudArea {
    pub(in crate::game) fn begin(
        batch: &mut HudBatch,
        [left, top, right, bottom]: [f32; 4],
    ) -> Self {
        let area = Self {
            full: [batch.width, batch.height],
            origin: [left, top],
            first_vertex: batch.vertices.len(),
            first_blend: batch.blends.len(),
        };
        batch.width -= left + right;
        batch.height -= top + bottom;
        area
    }

    pub(in crate::game) fn finish(self, batch: &mut HudBatch) {
        let [x, y] = self.origin;
        [batch.width, batch.height] = self.full;
        if self.origin == [0.0; 2] {
            return;
        }
        for vertex in &mut batch.vertices[self.first_vertex..] {
            vertex.pos[0] += x;
            vertex.pos[1] += y;
        }
        for (_, blend) in &mut batch.blends[self.first_blend..] {
            use sunrise_client::hud::Blend;
            if let Blend::Depth(rect) | Blend::DepthGlint(rect) = blend {
                rect[0] += (x * batch.scale) as u32;
                rect[1] += (y * batch.scale) as u32;
            }
        }
    }

    #[cfg(target_os = "android")]
    pub(in crate::game) fn local_point(&self, point: [f32; 2], scale: f32) -> [f32; 2] {
        std::array::from_fn(|axis| point[axis] / scale - self.origin[axis])
    }
}

impl crate::game::ClientGame<'_> {
    /// Enhanced A3 Independent GUI Scaling: the factor one interface draws and hit-tests at.
    pub(in crate::game) fn gui_interface_scale(&self, interface: GuiInterface) -> f32 {
        self.client.settings.extras.gui_scale_factor(interface)
    }

    /// The factor for one screen; `1.0` for a screen it does not scale. The settings screen
    /// stays at the normal scale so its own sliders and controls keep their places while the
    /// scale sliders are dragged.
    pub(in crate::game) fn screen_ui_scale(&self, screen: Screen) -> f32 {
        match screen {
            Screen::Inventory => self.gui_interface_scale(GuiInterface::Inventory),
            Screen::Paused => self.gui_interface_scale(GuiInterface::Pause),
            Screen::Chat => self.gui_interface_scale(GuiInterface::Chat),
            Screen::Creative => self.gui_interface_scale(GuiInterface::Creative),
            Screen::Dead
            | Screen::Stats
            | Screen::Advancements
            | Screen::WorldOptions
            | Screen::Friends
            | Screen::Social
            | Screen::ServerLinks
            | Screen::ConfirmLink
            | Screen::DemoIntro
            | Screen::DialogWarning
            | Screen::CommandBlock
            | Screen::BlockEditor
            | Screen::GameModeSwitcher => self.gui_interface_scale(GuiInterface::OtherMenus),
            Screen::Playing
            | Screen::Options
            | Screen::Win
            | Screen::DebugOptions
            | Screen::Mod => 1.0,
        }
    }

    /// The scale of the screen whose input is handled now. A pack prompt or a book replaces
    /// the open screen while it is shown, so nothing is scaled then.
    pub(in crate::game) fn active_screen_ui_scale(&self) -> f32 {
        let screen = if self.client.server_packs.0.prompt.is_some() || self.client.book.is_some()
        {
            Screen::Playing
        } else {
            self.client.screen
        };
        self.screen_ui_scale(screen)
    }

    /// Starts drawing a screen at its own scale; pair with [`Self::end_ui_scale`].
    pub(in crate::game) fn begin_ui_scale(
        &self,
        batch: &mut HudBatch,
        screen: Screen,
    ) -> UiScaleScope {
        let factor = self.screen_ui_scale(screen);
        let start = batch.vertices.len();
        let view = (factor != 1.0).then(|| batch.begin_ui_scale(factor));
        UiScaleScope {
            start,
            factor,
            view,
        }
    }

    pub(in crate::game) fn end_ui_scale(&self, batch: &mut HudBatch, scope: UiScaleScope) {
        if let Some(view) = scope.view {
            batch.end_ui_scale(scope.start, view, scope.factor);
        }
    }

    /// Scales one HUD layer's draws since `start` (the vanilla layer's own geometry) about the
    /// edge it belongs to, keeping each part in place and clear of the others.
    pub(in crate::game) fn scale_hud_layer(
        &self,
        layer: &str,
        batch: &mut HudBatch,
        start: usize,
    ) {
        use GuiInterface as I;
        use HudAnchor as A;
        let (interface, anchor) = match layer {
            "minecraft:hotbar" | "minecraft:contextual_info_bar" => (I::Hotbar, A::BottomCenter),
            "minecraft:player_health"
            | "minecraft:armor_level"
            | "minecraft:food_level"
            | "minecraft:vehicle_health"
            | "minecraft:air_level" => {
                let f = self.gui_interface_scale(I::HealthHunger);
                if f == 1.0 {
                    return;
                }
                let (w, h) = (batch.width, batch.height);
                // Keep the rows just above the hotbar, however either one is scaled.
                let hotbar = self.gui_interface_scale(I::Hotbar);
                batch.scale_ui_since(start, w / 2.0, h - 22.0, f, f);
                batch.translate_ui_since(start, 0.0, 22.0 * (1.0 - hotbar));
                return;
            }
            "minecraft:chat" => (I::Chat, A::BottomLeft),
            "minecraft:crosshair" => (I::PlayerHud, A::Center),
            "minecraft:effects" => (I::PlayerHud, A::TopRight),
            "minecraft:boss_overlay" => (I::PlayerHud, A::TopCenter),
            "minecraft:selected_item_name"
            | "minecraft:overlay_message"
            | "minecraft:subtitle_overlay" => (I::PlayerHud, A::BottomCenter),
            "minecraft:title" => (I::PlayerHud, A::Center),
            "minecraft:scoreboard_sidebar" => (I::PlayerHud, A::RightCenter),
            "minecraft:tab_list" => (I::PlayerHud, A::TopCenter),
            "armorhud:armor_hud" => {
                self.scale_armor_hud_layer(batch, start);
                return;
            }
            _ => return,
        };
        let f = self.gui_interface_scale(interface);
        if f == 1.0 {
            return;
        }
        let (w, h) = (batch.width, batch.height);
        let (cx, cy) = match anchor {
            A::BottomCenter => (w / 2.0, h),
            A::BottomLeft => (0.0, h),
            A::Center => (w / 2.0, h / 2.0),
            A::TopCenter => (w / 2.0, 0.0),
            A::TopRight => (w, 0.0),
            A::RightCenter => (w, h / 2.0),
        };
        batch.scale_ui_since(start, cx, cy, f, f);
    }

    /// Scales Armor HUD's layer about its bottom edge next to the hotbar, keeps its gap to a
    /// scaled hotbar, keeps it on screen, and lifts it above the hotbar only when the screen is
    /// too narrow to fit it beside the hotbar at its chosen size.
    fn scale_armor_hud_layer(&self, batch: &mut HudBatch, start: usize) {
        let f = self.gui_interface_scale(GuiInterface::ArmorHud);
        if f == 1.0 {
            return;
        }
        let (w, h) = (batch.width, batch.height);
        let Some([x, y, bw, bh]) = batch.visible_vertex_bounds(start) else {
            return;
        };
        let hotbar = self.gui_interface_scale(GuiInterface::Hotbar);
        let half_hotbar = 91.0 * hotbar;
        let left = x + bw / 2.0 < w / 2.0;
        let side = if left { -1.0 } else { 1.0 };
        let inner_at_100 = if left { x + bw } else { x };
        let inner_wanted = w / 2.0 + side * (half_hotbar + 7.0);
        let shift = inner_wanted - inner_at_100;
        let anchor_x = inner_at_100 + shift;
        let anchor_y = y + bh;
        batch.scale_ui_since(start, anchor_x, anchor_y, f, f);
        // Keep the scaled widget inside the screen. Moving it inward from a screen edge is the
        // only way to stop clipping there; the hotbar overlap check below lifts it clear.
        if let Some([nx, ny, nw, nh]) = batch.visible_vertex_bounds(start) {
            let mut dx = 0.0;
            if nx < 0.0 {
                dx = -nx;
            } else if nx + nw > w {
                dx = w - (nx + nw);
            }
            let mut dy = 0.0;
            if ny < 0.0 {
                dy = -ny;
            } else if ny + nh > h {
                dy = h - (ny + nh);
            }
            if dx != 0.0 || dy != 0.0 {
                batch.translate_ui_since(start, dx, dy);
            }
        }
        // If the scaled widget reaches the hotbar, lift it just above the hotbar's scaled row.
        if let Some([nx, ny, nw, nh]) = batch.visible_vertex_bounds(start) {
            let (hx0, hx1) = (w / 2.0 - half_hotbar, w / 2.0 + half_hotbar);
            let hy0 = h - 22.0 * hotbar;
            if nx < hx1 && nx + nw > hx0 && ny + nh > hy0 {
                let dy = hy0 - 2.0 - (ny + nh);
                batch.translate_ui_since(start, 0.0, dy);
            }
        }
    }

    pub(in crate::game) fn interface_point(&self, p: [f32; 2], scale: f32) -> (f32, f32) {
        let [x, y] = self.interface_origin();
        let f = self.active_screen_ui_scale().max(0.01);
        (p[0] / scale - x / f, p[1] / scale - y / f)
    }

    pub(in crate::game) fn interface_window_point(
        &self,
        point: (f32, f32),
        scale: f32,
    ) -> winit::dpi::PhysicalPosition<f64> {
        let [x, y] = self.interface_origin();
        let f = self.active_screen_ui_scale().max(0.01);
        winit::dpi::PhysicalPosition::new(
            f64::from((point.0 + x / f) * scale),
            f64::from((point.1 + y / f) * scale),
        )
    }

    /// Where the menus' safe area starts in the window (`sync_interface_cursor`): the pointer is
    /// in its coordinates while a menu shows.
    pub(in crate::game) fn interface_origin(&self) -> [f32; 2] {
        #[cfg(target_os = "android")]
        {
            self.client.chat_ui.interface_origin
        }
        #[cfg(not(target_os = "android"))]
        {
            [0.0; 2]
        }
    }
    /// Menus use the framebuffer's GUI scale and lay out within its safe area.
    pub(in crate::game) fn interface_batch(&self, size: [u32; 2]) -> HudBatch {
        let mut batch = HudBatch::new(size, self.client.settings.gui_scale_inputs());
        let [left, top, right, bottom] = self.interface_insets(&batch);
        batch.width -= left + right;
        batch.height -= top + bottom;
        let f = self.active_screen_ui_scale();
        if f != 1.0 {
            batch.scale *= f;
            batch.width /= f;
            batch.height /= f;
        }
        batch
    }

    pub(in crate::game) fn interface_area(&self, batch: &mut HudBatch) -> HudArea {
        let insets = self.interface_insets(batch);
        HudArea::begin(batch, insets)
    }

    pub(in crate::game) fn draw_interface_overlays(&mut self, batch: &mut HudBatch) {
        let area = self.interface_area(batch);
        self.draw_slot_touch(batch);
        // The confirmation screen takes the dialog's place.
        if self.client.command_prompt.0.is_none() {
            self.draw_dialog(batch);
        }
        self.draw_pack_prompt(batch);
        self.draw_code_of_conduct(batch);
        self.draw_link_prompt(batch);
        area.finish(batch);

        self.draw_touch(batch);

        let area = self.interface_area(batch);
        let chat = self.client.screen == Screen::Chat;
        let scope = self.begin_ui_scale(batch, if chat { Screen::Chat } else { Screen::Playing });
        self.draw_chat_bar(batch);
        self.draw_command_prompt(batch);
        self.end_ui_scale(batch, scope);
        area.finish(batch);
    }

    pub(super) fn interface_insets(&self, batch: &HudBatch) -> [f32; 4] {
        #[cfg(target_os = "android")]
        if self.client.screen != Screen::Playing
            || self.client.title.0.is_some()
            || self.screen_over_playing()
            || self.remote_loading()
        {
            // Keep the editor in place while its sliders preview the menu bounds.
            let editing =
                self.client.screen == Screen::Options && self.client.chat_ui.options.display_open();
            return self.menu_margins(batch, editing);
        }
        let _ = batch;
        [0.0; 4]
    }

    #[cfg(target_os = "android")]
    pub(super) fn menu_margins(&self, batch: &HudBatch, editing: bool) -> [f32; 4] {
        use sunrise_client::android_display::{DisplayOption as D, interface_safe_zone};
        let margins = if editing {
            [0; 2]
        } else {
            [
                D::InterfaceHorizontal.value(&self.client.settings),
                D::InterfaceVertical.value(&self.client.settings),
            ]
        };
        interface_safe_zone([batch.width, batch.height], margins)
    }

    #[cfg(target_os = "android")]
    pub(in crate::game) fn button_safe_insets(&self, batch: &HudBatch) -> [f32; 4] {
        use sunrise_client::android_display::{DisplayOption as D, interface_safe_zone};
        interface_safe_zone(
            [batch.width, batch.height],
            [
                D::ButtonsHorizontal.value(&self.client.settings),
                D::ButtonsVertical.value(&self.client.settings),
            ],
        )
    }

    /// Rebase the pointer when the menu opens, closes, or changes size.
    pub(in crate::game) fn sync_interface_cursor(&mut self, size: [u32; 2]) {
        #[cfg(target_os = "android")]
        {
            let full = HudBatch::new(size, self.client.settings.gui_scale_inputs());
            let [x, y, _, _] = self.interface_insets(&full);
            let [old_x, old_y] =
                std::mem::replace(&mut self.client.chat_ui.interface_origin, [x, y]);
            let f = self.active_screen_ui_scale().max(0.01);
            self.client.cursor.0 += (old_x - x) / f;
            self.client.cursor.1 += (old_y - y) / f;
        }
        #[cfg(not(target_os = "android"))]
        let _ = size;
    }

    /// Starling's Stats overlay, within the HUD's safe area. The frames' counter and graph are
    /// Sunrise's own layer now (sunrise-perf-overlay).
    pub(in crate::game) fn draw_performance_overlays(&mut self, batch: &mut HudBatch) {
        let area = HudArea::begin(batch, self.hud_safe_insets(batch));
        self.draw_stats_overlay(batch);
        area.finish(batch);
    }

    pub(in crate::game) fn hud_safe_insets(&self, batch: &HudBatch) -> [f32; 4] {
        #[cfg(target_os = "android")]
        {
            use sunrise_client::android_display::{DisplayOption as D, safe_zone};
            safe_zone(
                [batch.width, batch.height],
                [
                    D::SafeHorizontal.value(&self.client.settings),
                    D::SafeVertical.value(&self.client.settings),
                ],
            )
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = batch;
            [0.0; 4]
        }
    }

    #[cfg(target_os = "android")]
    pub(super) fn draw_safe_zone(
        &self,
        batch: &mut HudBatch,
        zone: sunrise_client::android_display::SafeZone,
    ) {
        use sunrise_client::android_display::SafeZone;
        let (margins, color) = match zone {
            SafeZone::Hud => (self.hud_safe_insets(batch), 0xffffffff),
            SafeZone::Interface => (
                self.menu_margins(batch, false),
                sunrise_client::hud::rgba(188, 171, 255, 255),
            ),
            SafeZone::Buttons => (
                self.button_safe_insets(batch),
                sunrise_client::hud::rgba(115, 225, 193, 255),
            ),
        };
        let [left, top, right, bottom] = margins;
        let [right, bottom] = [batch.width - right - 2.0, batch.height - bottom - 2.0];
        for (x, y, dx, dy) in [
            (left, top, 1.0, 1.0),
            (right, top, -1.0, 1.0),
            (left, bottom, 1.0, -1.0),
            (right, bottom, -1.0, -1.0),
        ] {
            for [x, y, w, h] in [
                [x.min(x + 12.0 * dx), y, 14.0, 2.0],
                [x, y.min(y + 12.0 * dy), 2.0, 14.0],
            ] {
                batch.fill(&self.client.gui.atlas, x + 1.0, y + 1.0, w, h, 0xff162026);
                batch.fill(&self.client.gui.atlas, x, y, w, h, color);
            }
        }
    }

    pub(in crate::game) fn preview_display_safe_zone(&mut self, batch: &mut HudBatch) {
        #[cfg(target_os = "android")]
        if self.client.screen == Screen::Options {
            let [l, t, r, b] = self.interface_insets(batch);
            if let Some(zone) = self.client.chat_ui.options.safe_zone_preview(
                &self.client.settings,
                (batch.width - l - r, batch.height - t - b),
                self.client.cursor,
            ) {
                self.draw_safe_zone(batch, zone);
            }
        }
        let _ = batch;
    }
}
