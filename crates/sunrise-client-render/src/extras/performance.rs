//! Enhanced A3's Performance Center settings: one stored profile, the real controls the
//! profile changes, and the chunk loading priority the streaming and upload schedulers read.
//!
//! The controls change Sunrise's own existing settings, so every profile and control has its
//! normal effect and no second copy of a setting can drift. A hand edit turns the profile to
//! Custom, and choosing Custom changes nothing else.

use super::Extras;
use crate::graphics::{
    EntityCullingMode, FarDetail, FrameGeneration, LeafCullingMode, ParticleCullingMode, Preset,
    Upscaling,
};
use crate::settings::Settings;

const PROFILE_KEY: &str = "perf.profile";
const CHUNK_PRIORITY_KEY: &str = "perf.chunkPriority";
const DASHBOARD_KEY: &str = "perf.dashboard";

/// A named Performance Center profile. `Custom` leaves every setting as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PerfProfile {
    BatterySaver,
    Balanced,
    Performance,
    Extreme,
    #[default]
    Custom,
}
impl PerfProfile {
    pub const ALL: [Self; 5] = [
        Self::BatterySaver,
        Self::Balanced,
        Self::Performance,
        Self::Extreme,
        Self::Custom,
    ];
    pub const fn key(self) -> &'static str {
        match self {
            Self::BatterySaver => "battery",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
            Self::Extreme => "extreme",
            Self::Custom => "custom",
        }
    }
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "battery" => Self::BatterySaver,
            "balanced" => Self::Balanced,
            "performance" => Self::Performance,
            "extreme" => Self::Extreme,
            _ => Self::Custom,
        }
    }
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::BatterySaver => "sunrise.performance.profile.battery",
            Self::Balanced => "sunrise.performance.profile.balanced",
            Self::Performance => "sunrise.performance.profile.performance",
            Self::Extreme => "sunrise.performance.profile.extreme",
            Self::Custom => "sunrise.performance.profile.custom",
        }
    }
    pub const fn label(self) -> &'static str {
        match self {
            Self::BatterySaver => "Battery Saver",
            Self::Balanced => "Balanced",
            Self::Performance => "Performance",
            Self::Extreme => "Extreme Performance",
            Self::Custom => "Custom",
        }
    }
}

/// Which queued chunks and finished meshes go first. `Forward` keeps the existing movement
/// direction priority; `Nearby` ranks by distance alone; `Balanced` uses half the forward bias.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChunkPriority {
    Nearby,
    Balanced,
    #[default]
    Forward,
}
impl ChunkPriority {
    pub const ALL: [Self; 3] = [Self::Nearby, Self::Balanced, Self::Forward];
    pub const fn key(self) -> &'static str {
        match self {
            Self::Nearby => "nearby",
            Self::Balanced => "balanced",
            Self::Forward => "forward",
        }
    }
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "nearby" => Self::Nearby,
            "balanced" => Self::Balanced,
            _ => Self::Forward,
        }
    }
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Nearby => "sunrise.performance.chunk_priority.nearby",
            Self::Balanced => "sunrise.performance.chunk_priority.balanced",
            Self::Forward => "sunrise.performance.chunk_priority.forward",
        }
    }
    /// Share of the player's movement direction passed to the chunk scheduler: zero keeps the
    /// queue purely nearest-first, one keeps the full forward boost.
    pub const fn movement_scale(self) -> f32 {
        match self {
            Self::Nearby => 0.0,
            Self::Balanced => 0.5,
            Self::Forward => 1.0,
        }
    }
}

impl Extras {
    pub fn perf_profile(&self) -> PerfProfile {
        self.starling_value(PROFILE_KEY)
            .map_or(PerfProfile::Custom, PerfProfile::parse)
    }
    /// Saves the chosen profile. `Custom` is the default, so it needs no line.
    pub fn set_perf_profile(&mut self, profile: PerfProfile) {
        if profile == PerfProfile::Custom {
            self.remove_starling_value(PROFILE_KEY);
        } else {
            self.set_starling_value(PROFILE_KEY, profile.key());
        }
    }
    pub fn perf_dashboard(&self) -> bool {
        self.starling_flag(DASHBOARD_KEY).unwrap_or(false)
    }
    pub fn set_perf_dashboard(&mut self, on: bool) {
        self.set_starling_flag(DASHBOARD_KEY, on);
    }
    pub fn chunk_priority(&self) -> ChunkPriority {
        self.starling_value(CHUNK_PRIORITY_KEY)
            .map_or(ChunkPriority::Forward, ChunkPriority::parse)
    }
    pub fn set_chunk_priority(&mut self, priority: ChunkPriority) {
        if priority == ChunkPriority::Forward {
            self.remove_starling_value(CHUNK_PRIORITY_KEY);
        } else {
            self.set_starling_value(CHUNK_PRIORITY_KEY, priority.key());
        }
    }
}

/// What one profile sets. All fields go to existing settings: render distances, frame cap,
/// power mode, chunk path, particle and entity load, sky/weather, animations and resolution.
struct Table {
    max_fps: u32,
    render_distance: i32,
    simulation_distance: i32,
    clouds: &'static str,
    particles: u8,
    entity_distance: f64,
    entity_shadows: bool,
    biome_blend: i32,
    mipmap_levels: i32,
    cutout_leaves: bool,
    weather_radius: i32,
    menu_blur: i32,
    vignette: bool,
    sky: bool,
    fog: bool,
    weather: bool,
    animated_textures: bool,
    resolution_scale: u32,
    battery: bool,
}

impl PerfProfile {
    fn table(self) -> Option<Table> {
        Some(match self {
            Self::BatterySaver => Table {
                max_fps: 30,
                render_distance: 4,
                simulation_distance: 4,
                clouds: "false",
                particles: 2,
                entity_distance: 0.4,
                entity_shadows: false,
                biome_blend: 0,
                mipmap_levels: 1,
                cutout_leaves: false,
                weather_radius: 2,
                menu_blur: 0,
                vignette: false,
                sky: false,
                fog: true,
                weather: false,
                animated_textures: false,
                resolution_scale: 100,
                battery: true,
            },
            Self::Balanced => Table {
                max_fps: 60,
                render_distance: 6,
                simulation_distance: 4,
                clouds: "false",
                particles: 1,
                entity_distance: 0.5,
                entity_shadows: false,
                biome_blend: 0,
                mipmap_levels: 1,
                cutout_leaves: false,
                weather_radius: 2,
                menu_blur: 0,
                vignette: false,
                sky: true,
                fog: true,
                weather: true,
                animated_textures: true,
                resolution_scale: 100,
                battery: false,
            },
            Self::Performance => Table {
                max_fps: 60,
                render_distance: 4,
                simulation_distance: 4,
                clouds: "false",
                particles: 2,
                entity_distance: 0.4,
                entity_shadows: false,
                biome_blend: 0,
                mipmap_levels: 1,
                cutout_leaves: false,
                weather_radius: 2,
                menu_blur: 0,
                vignette: false,
                sky: true,
                fog: true,
                weather: false,
                animated_textures: false,
                resolution_scale: 100,
                battery: false,
            },
            Self::Extreme => Table {
                max_fps: 60,
                render_distance: 2,
                simulation_distance: 4,
                clouds: "false",
                particles: 2,
                entity_distance: 0.4,
                entity_shadows: false,
                biome_blend: 0,
                mipmap_levels: 0,
                cutout_leaves: false,
                weather_radius: 2,
                menu_blur: 0,
                vignette: false,
                sky: false,
                fog: false,
                weather: false,
                animated_textures: false,
                resolution_scale: 100,
                battery: false,
            },
            Self::Custom => return None,
        })
    }
}

/// Applies `profile` to the real settings. `Custom` only changes the stored profile name.
pub fn apply_perf_profile(profile: PerfProfile, s: &mut Settings) {
    s.extras.set_perf_profile(profile);
    let Some(t) = profile.table() else {
        return;
    };
    s.max_fps = t.max_fps;
    s.render_distance = t.render_distance;
    s.simulation_distance = t.simulation_distance;
    s.clouds = t.clouds.into();
    s.particles = t.particles;
    s.entity_distance = t.entity_distance;
    s.entity_shadows = t.entity_shadows;
    s.biome_blend = t.biome_blend;
    s.mipmap_levels = t.mipmap_levels;
    s.cutout_leaves = t.cutout_leaves;
    s.weather_radius = t.weather_radius;
    s.menu_blur = t.menu_blur;
    s.vignette = t.vignette;
    s.graphics_preset = "custom".into();
    let g = &mut s.sunrise;
    g.preset = Preset::Custom;
    g.cave_culling = true;
    g.entity_culling = EntityCullingMode::Asynchronous;
    g.particle_culling = ParticleCullingMode::Asynchronous;
    g.leaf_culling = LeafCullingMode::Solid;
    g.opaque_ice = false;
    g.cache_shulker_boxes = true;
    g.cache_signs = true;
    g.cache_decorated_pots = true;
    g.cache_bells = true;
    g.cache_chests = true;
    g.cache_banners = true;
    g.cache_copper_golem_statues = true;
    g.far_detail = FarDetail::Mobile;
    g.lod_distance = 0;
    g.chunk_updates = 0;
    g.upload_budget_kib = 0;
    g.sky = t.sky;
    g.fog = t.fog;
    g.weather = t.weather;
    g.animated_textures = t.animated_textures;
    g.dither_cutout_mips = false;
    g.resolution_scale = t.resolution_scale;
    g.dynamic_resolution = false;
    g.target_fps = 60;
    g.fxaa = false;
    g.taa = false;
    g.upscaling = Upscaling::Native;
    g.frame_generation = FrameGeneration::Off;
    g.battery = t.battery;
    g.workers = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn performance_settings_default_and_round_trip() {
        let mut e = Extras::default();
        assert_eq!(e.perf_profile(), PerfProfile::Custom);
        assert_eq!(e.chunk_priority(), ChunkPriority::Forward);
        assert!(!e.perf_dashboard());
        for profile in PerfProfile::ALL {
            e.set_perf_profile(profile);
            assert_eq!(Extras::parse(&e.serialize()).perf_profile(), profile);
        }
        for priority in ChunkPriority::ALL {
            e.set_chunk_priority(priority);
            assert_eq!(Extras::parse(&e.serialize()).chunk_priority(), priority);
        }
        e.set_perf_dashboard(true);
        assert!(Extras::parse(&e.serialize()).perf_dashboard());
        let bad = Extras::parse("perf.profile:nope\nperf.chunkPriority:nope\nperf.dashboard:maybe\n");
        assert_eq!(bad.perf_profile(), PerfProfile::Custom);
        assert_eq!(bad.chunk_priority(), ChunkPriority::Forward);
        assert!(!bad.perf_dashboard());
    }

    #[test]
    fn every_profile_changes_real_settings_and_extreme_is_lightest() {
        let base = Settings::default();
        let mut seen = Vec::new();
        for profile in [
            PerfProfile::BatterySaver,
            PerfProfile::Balanced,
            PerfProfile::Performance,
            PerfProfile::Extreme,
        ] {
            let mut s = base.clone();
            apply_perf_profile(profile, &mut s);
            assert_eq!(s.extras.perf_profile(), profile);
            assert_ne!(
                (s.max_fps, s.render_distance, s.sunrise.animated_textures),
                (base.max_fps, base.render_distance, base.sunrise.animated_textures),
                "{profile:?}"
            );
            assert!(s.sunrise.cave_culling && s.sunrise.cache_chests);
            assert_eq!(s.sunrise.far_detail, FarDetail::Mobile);
            assert_eq!(s.sunrise.resolution_scale, 100);
            seen.push((profile, s.max_fps, s.render_distance, s.sunrise.animated_textures));
        }
        let battery = seen.iter().find(|(p, ..)| *p == PerfProfile::BatterySaver).unwrap();
        assert_eq!(battery.1, 30);
        let extreme = seen.iter().find(|(p, ..)| *p == PerfProfile::Extreme).unwrap();
        assert_eq!(extreme.2, 2);
        assert!(!extreme.3);
        let mut s = Settings::default();
        let before = s.clone();
        apply_perf_profile(PerfProfile::Custom, &mut s);
        assert_eq!(s.max_fps, before.max_fps);
        assert_eq!(s.extras.perf_profile(), PerfProfile::Custom);
    }
}
