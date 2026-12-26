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
    fn starling_flag(&self, key: &str) -> Option<bool> {
        match self.starling_value(key)? {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }
    /// Writes one of Starling's switches: one line for it, where its first line was.
    fn set_starling_flag(&mut self, key: &str, on: bool) {
        self.set_starling_value(key, if on { "true" } else { "false" });
    }
    /// The text after the colon of one of Starling's lines, when it has one.
    fn starling_value(&self, key: &str) -> Option<&str> {
        let (_, raw) = self.unknown.iter().rev().find(|(k, _)| k == key)?;
        raw.split_once(':').map(|(_, v)| v.trim())
    }
    /// Writes one of Starling's lines: one line for it, where its first line was.
    fn set_starling_value(&mut self, key: &str, value: &str) {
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
    fn viewmodel_steps_wraps_and_reset_survives_a_save() {
        let dir = std::env::temp_dir().join(format!("extras-viewmodel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = Extras::default();
        for _ in 0..11 {
            e.step_viewmodel_horizontal(false);
        }
        assert_eq!(e.viewmodel().horizontal, 5, "wraps back to -50");
        e.step_viewmodel_scale(false);
        assert_eq!(e.viewmodel().scale, 105);
        e.save(&dir);
        assert_eq!(Extras::load(&dir).viewmodel().scale, 105);
        assert_eq!(Extras::load(&dir).viewmodel().horizontal, 5);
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
