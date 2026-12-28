//! Starling's part of extras.rs: Starling's own switches in `sunrise-extras.txt`. Extras keeps
//! them as lines no setting of Sunrise's reads (`unknown`), so a sync with Sunrise meets only
//! the `mod` line.

use super::Extras;

/// Bedrock Inventory: the creative screen with the inventory and a crafting grid beside it, as
/// Bedrock's. On unless its line says otherwise.
const BEDROCK_INVENTORY: &str = "bedrockInventory";
/// Custom viewmodel: the first-person hand and held item's place and size.
const VIEWMODEL_HORIZONTAL: &str = "viewmodelHorizontal";
const VIEWMODEL_VERTICAL: &str = "viewmodelVertical";
const VIEWMODEL_SCALE: &str = "viewmodelScale";

/// Enhanced A3's Custom Viewmodel: the first-person hand and held item have their own position
/// and size, independent of the world and the GUI. The hand keeps its natural shape and sits
/// where a 16:9 screen would put it; these move and scale it from there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Viewmodel {
    /// Left (negative) or right (positive) move, in percent of the screen height.
    pub horizontal: i8,
    /// Down (negative) or up (positive) move, in percent of the screen height.
    pub vertical: i8,
    /// Size in percent; 100 is the normal size.
    pub scale: u8,
}
impl Default for Viewmodel {
    fn default() -> Self {
        Self {
            horizontal: 0,
            vertical: 0,
            scale: 100,
        }
    }
}
/// The range of the viewmodel's horizontal and vertical moves, in percent of the screen height.
pub const VIEWMODEL_OFFSETS: (i8, i8) = (-50, 50);
/// The range of the viewmodel's size, in percent.
pub const VIEWMODEL_SCALES: (u8, u8) = (50, 200);
/// One click's step of the viewmodel's settings.
pub const VIEWMODEL_STEP: i8 = 5;

fn clamp_signed(v: i8, (lo, hi): (i8, i8)) -> i8 {
    v.clamp(lo, hi)
}
fn clamp_scale(v: u8, (lo, hi): (u8, u8)) -> u8 {
    v.clamp(lo, hi)
}

fn signed(value: &str, (lo, hi): (i8, i8), d: i8) -> i8 {
    value
        .parse::<i32>()
        .map_or(d, |v| v.clamp(i32::from(lo), i32::from(hi)) as i8)
}
fn unsigned(value: &str, (lo, hi): (u8, u8), d: u8) -> u8 {
    value
        .parse::<i32>()
        .map_or(d, |v| v.clamp(i32::from(lo), i32::from(hi)) as u8)
}

/// `v` one viewmodel step up or down within `lo..=hi`, wrapping.
fn step(v: i16, lo: i16, hi: i16, back: bool) -> i16 {
    match (back, v) {
        (false, v) if v >= hi => lo,
        (false, v) => (v + i16::from(VIEWMODEL_STEP)).min(hi),
        (true, v) if v <= lo => hi,
        (true, v) => (v - i16::from(VIEWMODEL_STEP)).max(lo),
    }
}

impl Extras {
    /// Bedrock Inventory, on by default.
    pub fn bedrock_inventory(&self) -> bool {
        self.starling_flag(BEDROCK_INVENTORY).unwrap_or(true)
    }
    pub fn set_bedrock_inventory(&mut self, on: bool) {
        self.set_starling_flag(BEDROCK_INVENTORY, on);
    }
    /// The value of one of Starling's switches, when its last line says `true` or `false`.
    pub(super) fn starling_flag(&self, key: &str) -> Option<bool> {
        match self.starling_value(key)? {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }
    /// Writes one of Starling's switches: one line for it, where its first line was.
    pub(super) fn set_starling_flag(&mut self, key: &str, on: bool) {
        self.set_starling_value(key, if on { "true" } else { "false" });
    }
    /// The text after the colon of one of Starling's lines, when it has one.
    pub(super) fn starling_value(&self, key: &str) -> Option<&str> {
        let (_, raw) = self.unknown.iter().rev().find(|(k, _)| k == key)?;
        raw.split_once(':').map(|(_, v)| v.trim())
    }
    /// Writes one of Starling's lines: one line for it, where its first line was.
    pub(super) fn set_starling_value(&mut self, key: &str, value: &str) {
        let line = format!("{key}:{value}\n");
        match self.unknown.iter().position(|(k, _)| k == key) {
            Some(at) => {
                self.unknown[at].1 = line;
                let mut seen = 0;
                self.unknown.retain(|(k, _)| {
                    k != key || {
                        seen += 1;
                        seen == 1
                    }
                });
            }
            None => {
                // The file's last record may lack its line end: this line starts on its own.
                if let Some((_, last)) = self.unknown.last_mut()
                    && !last.ends_with('\n')
                {
                    last.push('\n');
                }
                self.unknown.push((key.to_owned(), line));
            }
        }
    }
    /// Custom Viewmodel settings, clamped to their ranges; a missing or bad value keeps its
    /// default.
    pub fn viewmodel(&self) -> Viewmodel {
        let d = Viewmodel::default();
        Viewmodel {
            horizontal: self
                .starling_value(VIEWMODEL_HORIZONTAL)
                .map_or(d.horizontal, |v| signed(v, VIEWMODEL_OFFSETS, d.horizontal)),
            vertical: self
                .starling_value(VIEWMODEL_VERTICAL)
                .map_or(d.vertical, |v| signed(v, VIEWMODEL_OFFSETS, d.vertical)),
            scale: self
                .starling_value(VIEWMODEL_SCALE)
                .map_or(d.scale, |v| unsigned(v, VIEWMODEL_SCALES, d.scale)),
        }
    }
    pub fn set_viewmodel_horizontal(&mut self, v: i8) {
        let v = clamp_signed(v, VIEWMODEL_OFFSETS);
        self.set_starling_value(VIEWMODEL_HORIZONTAL, &v.to_string());
    }
    pub fn set_viewmodel_vertical(&mut self, v: i8) {
        let v = clamp_signed(v, VIEWMODEL_OFFSETS);
        self.set_starling_value(VIEWMODEL_VERTICAL, &v.to_string());
    }
    pub fn set_viewmodel_scale(&mut self, v: u8) {
        let v = clamp_scale(v, VIEWMODEL_SCALES);
        self.set_starling_value(VIEWMODEL_SCALE, &v.to_string());
    }
    /// One click on the viewmodel's horizontal position; `back` steps the other way.
    pub fn step_viewmodel_horizontal(&mut self, back: bool) {
        let cur = i16::from(self.viewmodel().horizontal);
        let v = step(cur, i16::from(VIEWMODEL_OFFSETS.0), i16::from(VIEWMODEL_OFFSETS.1), back);
        self.set_viewmodel_horizontal(v as i8);
    }
    /// One click on the viewmodel's vertical position; `back` steps the other way.
    pub fn step_viewmodel_vertical(&mut self, back: bool) {
        let cur = i16::from(self.viewmodel().vertical);
        let v = step(cur, i16::from(VIEWMODEL_OFFSETS.0), i16::from(VIEWMODEL_OFFSETS.1), back);
        self.set_viewmodel_vertical(v as i8);
    }
    /// One click on the viewmodel's size; `back` steps the other way.
    pub fn step_viewmodel_scale(&mut self, back: bool) {
        let cur = i16::from(self.viewmodel().scale);
        let v = step(cur, i16::from(VIEWMODEL_SCALES.0), i16::from(VIEWMODEL_SCALES.1), back);
        self.set_viewmodel_scale(v as u8);
    }
    /// Puts the viewmodel position and scale back to their defaults.
    pub fn reset_viewmodel(&mut self) {
        let d = Viewmodel::default();
        self.set_viewmodel_horizontal(d.horizontal);
        self.set_viewmodel_vertical(d.vertical);
        self.set_viewmodel_scale(d.scale);
    }
    /// Removes one of Starling's lines, wherever it is.
    pub(super) fn remove_starling_value(&mut self, key: &str) {
        self.unknown.retain(|(k, _)| k != key);
    }
}

/// Enhanced A3's Independent GUI Scaling: each of these interfaces has its own size,
/// separate from the global GUI scale and from the other interfaces. `100%` is the normal size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuiInterface {
    Inventory,
    Pause,
    Chat,
    PlayerHud,
    Hotbar,
    HealthHunger,
    OtherMenus,
    Creative,
    ArmorHud,
}
impl GuiInterface {
    pub const ALL: [Self; 9] = [
        Self::Inventory,
        Self::Pause,
        Self::Chat,
        Self::PlayerHud,
        Self::Hotbar,
        Self::HealthHunger,
        Self::OtherMenus,
        Self::Creative,
        Self::ArmorHud,
    ];
    /// The line in `sunrise-extras.txt` that keeps this interface's setting.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Inventory => "guiScale.inventory",
            Self::Pause => "guiScale.pause",
            Self::Chat => "guiScale.chat",
            Self::PlayerHud => "guiScale.playerHud",
            Self::Hotbar => "guiScale.hotbar",
            Self::HealthHunger => "guiScale.healthHunger",
            Self::OtherMenus => "guiScale.otherMenus",
            Self::Creative => "guiScale.creative",
            Self::ArmorHud => "guiScale.armorHud",
        }
    }
    pub const fn caption_key(self) -> &'static str {
        match self {
            Self::Inventory => "sunrise.gui_scaling.interface.inventory",
            Self::Pause => "sunrise.gui_scaling.interface.pause",
            Self::Chat => "sunrise.gui_scaling.interface.chat",
            Self::PlayerHud => "sunrise.gui_scaling.interface.player_hud",
            Self::Hotbar => "sunrise.gui_scaling.interface.hotbar",
            Self::HealthHunger => "sunrise.gui_scaling.interface.health_hunger",
            Self::OtherMenus => "sunrise.gui_scaling.interface.other_menus",
            Self::Creative => "sunrise.gui_scaling.interface.creative",
            Self::ArmorHud => "sunrise.gui_scaling.interface.armor_hud",
        }
    }
    /// The allowed percent range, low to high. The hotbar stops at 125% so a larger hotbar
    /// cannot reach up over the health and hunger rows.
    pub const fn range(self) -> (u8, u8) {
        match self {
            Self::Hotbar => (50, 125),
            _ => (50, 150),
        }
    }
}
/// One interface's Independent GUI Scaling setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuiScale {
    pub enabled: bool,
    pub percent: u8,
}
impl Default for GuiScale {
    fn default() -> Self {
        Self {
            enabled: false,
            percent: 100,
        }
    }
}
impl Extras {
    /// One interface's setting. When off it is the normal GUI scale; a bad or missing line
    /// keeps the default.
    pub fn gui_scale(&self, interface: GuiInterface) -> GuiScale {
        let d = GuiScale::default();
        let Some(value) = self.starling_value(interface.key()) else {
            return d;
        };
        let (lo, hi) = interface.range();
        let mut out = d;
        match value.split_once(':') {
            Some((enabled, percent)) => {
                out.enabled = matches!(enabled.trim(), "on" | "true");
                if let Ok(v) = percent.trim().parse::<i32>() {
                    out.percent = v.clamp(i32::from(lo), i32::from(hi)) as u8;
                }
            }
            None => out.enabled = matches!(value, "on" | "true"),
        }
        out
    }
    /// Turns one interface's own scaling on or off, keeping its percent.
    pub fn set_gui_scale_enabled(&mut self, interface: GuiInterface, on: bool) {
        let cur = self.gui_scale(interface);
        self.set_starling_value(
            interface.key(),
            &format!("{}:{}", if on { "on" } else { "off" }, cur.percent),
        );
    }
    /// Sets one interface's percent, clamped to its range.
    pub fn set_gui_scale_percent(&mut self, interface: GuiInterface, percent: u8) {
        let (lo, hi) = interface.range();
        let percent = percent.clamp(lo, hi);
        let enabled = self.gui_scale(interface).enabled;
        self.set_starling_value(
            interface.key(),
            &format!("{}:{}", if enabled { "on" } else { "off" }, percent),
        );
    }
    /// Puts one interface back to the normal size, with its own scaling off.
    pub fn reset_gui_scale(&mut self, interface: GuiInterface) {
        self.remove_starling_value(interface.key());
    }
    /// The factor to draw and hit-test `interface` at: `1.0` while its scaling is off.
    pub fn gui_scale_factor(&self, interface: GuiInterface) -> f32 {
        let g = self.gui_scale(interface);
        if g.enabled {
            f32::from(g.percent) / 100.0
        } else {
            1.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::FILE;
    use super::*;

    #[test]
    fn bedrock_inventory_is_on_until_turned_off() {
        assert!(Extras::default().bedrock_inventory());
        assert!(Extras::parse("").bedrock_inventory());
        assert!(Extras::parse("bedrockInventory:maybe\n").bedrock_inventory());
        assert!(!Extras::parse("bedrockInventory:false\n").bedrock_inventory());
    }

    #[test]
    fn bedrock_inventory_off_survives_a_save_and_a_load() {
        let dir = std::env::temp_dir().join(format!("extras-starling-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = Extras::load(&dir);
        e.set_bedrock_inventory(false);
        e.save(&dir);
        let read = Extras::load(&dir);
        assert!(!read.bedrock_inventory());
        let mut on = read.clone();
        on.set_bedrock_inventory(true);
        on.save(&dir);
        let text = std::fs::read_to_string(dir.join(FILE)).unwrap();
        assert_eq!(text.matches("bedrockInventory:").count(), 1, "{text}");
        assert!(Extras::load(&dir).bedrock_inventory());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_switch_keeps_the_other_lines_and_has_one_line() {
        let mut e = Extras::parse("bedrockInventory:true\nfutureKey:7\nbedrockInventory:true\n");
        e.set_bedrock_inventory(false);
        let out = e.serialize();
        assert!(
            out.ends_with("bedrockInventory:false\nfutureKey:7\n"),
            "{out}"
        );
        // After a last line without its line end, the switch starts a line of its own.
        let mut e = Extras::parse("ownNameTag:true\nlast:x");
        e.set_bedrock_inventory(false);
        let out = e.serialize();
        assert!(
            out.ends_with("\nlast:x\nbedrockInventory:false\n"),
            "{out:?}"
        );
        assert!(!Extras::parse(&out).bedrock_inventory());
        assert!(Extras::parse(&out).own_name_tag);
    }

    #[test]
    fn viewmodel_defaults_and_clamps_its_lines() {
        assert_eq!(Extras::default().viewmodel(), Viewmodel::default());
        let e = Extras::parse("viewmodelHorizontal:999\nviewmodelVertical:-999\nviewmodelScale:1\n");
        assert_eq!(
            e.viewmodel(),
            Viewmodel {
                horizontal: 50,
                vertical: -50,
                scale: 50
            }
        );
        let bad = Extras::parse("viewmodelHorizontal:x\nviewmodelScale:300\n");
        assert_eq!(bad.viewmodel().horizontal, 0);
        assert_eq!(bad.viewmodel().scale, 200);
    }

    #[test]
    fn gui_scaling_settings_are_independent_clamped_and_persist() {
        let dir = std::env::temp_dir().join(format!("extras-guiscale-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = Extras::default();
        for interface in GuiInterface::ALL {
            let g = e.gui_scale(interface);
            assert!(!g.enabled);
            assert_eq!(g.percent, 100);
            assert_eq!(e.gui_scale_factor(interface), 1.0);
        }
        e.set_gui_scale_percent(GuiInterface::Inventory, 85);
        // A percent does nothing while the interface is off.
        assert_eq!(e.gui_scale_factor(GuiInterface::Inventory), 1.0);
        e.set_gui_scale_enabled(GuiInterface::Inventory, true);
        assert_eq!(e.gui_scale_factor(GuiInterface::Inventory), 0.85);
        // The other interfaces keep their own values.
        assert!(!e.gui_scale(GuiInterface::Pause).enabled);
        assert_eq!(e.gui_scale_factor(GuiInterface::Pause), 1.0);
        // Percent clamps to each interface's range, and the hotbar has its own top.
        e.set_gui_scale_percent(GuiInterface::Hotbar, 250);
        assert_eq!(e.gui_scale(GuiInterface::Hotbar).percent, 125);
        e.set_gui_scale_percent(GuiInterface::Hotbar, 1);
        assert_eq!(e.gui_scale(GuiInterface::Hotbar).percent, 50);
        e.set_gui_scale_enabled(GuiInterface::Chat, true);
        e.set_gui_scale_percent(GuiInterface::Chat, 90);
        // Armor HUD has the 50-150% range and its own persisted line.
        e.set_gui_scale_enabled(GuiInterface::ArmorHud, true);
        e.set_gui_scale_percent(GuiInterface::ArmorHud, 150);
        assert_eq!(e.gui_scale(GuiInterface::ArmorHud).percent, 150);
        assert_eq!(e.gui_scale_factor(GuiInterface::ArmorHud), 1.5);
        e.save(&dir);
        let mut read = Extras::load(&dir);
        assert_eq!(read.gui_scale(GuiInterface::Inventory).percent, 85);
        assert!(read.gui_scale(GuiInterface::Inventory).enabled);
        assert!(read.gui_scale(GuiInterface::Chat).enabled);
        assert_eq!(read.gui_scale_factor(GuiInterface::Chat), 0.9);
        assert_eq!(read.gui_scale(GuiInterface::ArmorHud).percent, 150);
        assert!(!read.gui_scale(GuiInterface::Hotbar).enabled);
        // Reset removes only that interface's line and returns it to normal.
        read.reset_gui_scale(GuiInterface::Inventory);
        read.save(&dir);
        let text = std::fs::read_to_string(dir.join(FILE)).unwrap();
        assert!(!text.contains("guiScale.inventory:"), "{text}");
        assert!(text.contains("guiScale.chat:on:90"), "{text}");
        let read = Extras::load(&dir);
        assert_eq!(read.gui_scale(GuiInterface::Inventory), GuiScale::default());
        assert_eq!(read.gui_scale_factor(GuiInterface::Inventory), 1.0);
        assert_eq!(read.gui_scale(GuiInterface::Chat).percent, 90);
        assert_eq!(read.gui_scale(GuiInterface::ArmorHud).percent, 150);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn viewmodel_steps_wraps_and_reset_survives_a_save() {
        let dir = std::env::temp_dir().join(format!("extras-viewmodel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = Extras::default();
        for _ in 0..11 {
            e.step_viewmodel_horizontal(false);
        }
        // 0 -> 5 -> ... -> 50 is ten clicks; the eleventh wraps to the low end.
        assert_eq!(e.viewmodel().horizontal, -50, "wraps back to -50");
        e.step_viewmodel_scale(false);
        assert_eq!(e.viewmodel().scale, 105);
        e.save(&dir);
        assert_eq!(Extras::load(&dir).viewmodel().scale, 105);
        assert_eq!(Extras::load(&dir).viewmodel().horizontal, -50);
        e.reset_viewmodel();
        assert_eq!(e.viewmodel(), Viewmodel::default());
        e.save(&dir);
        let read = Extras::load(&dir);
        assert_eq!(read.viewmodel(), Viewmodel::default());
        let text = std::fs::read_to_string(dir.join(FILE)).unwrap();
        assert_eq!(text.matches("viewmodelHorizontal:").count(), 1, "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
