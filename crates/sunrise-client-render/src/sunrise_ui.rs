//! Sunrise Settings: one screen on the settings shell (`settings_shell`) for everything Sunrise
//! adds to the options. Its pages are the graphics screen's (`graphics_ui`), with the shader packs
//! listed on Shaders (`shader_ui`), then the selected resource packs' options, then Gameplay (the
//! extras, `extras_ui`), Tools and Extras. Each page's rows, values and what pressing them does
//! stay in the screen they come from: this one hosts them, adds the rows that open other pages,
//! and keeps Undo to what the graphics screen and the pack list put back.
use crate::{
    extras::{apply_perf_profile, ChunkPriority, GuiInterface, Item as ExtraItem, PerfProfile},
    extras_ui::{self, ExtraRow, ExtrasScreen},
    graphics_ui::{self, GraphicsScreen},
    lang,
    options_ui::Page,
    settings::Settings,
    settings_shell::{self as shell, Group, Output, Row, Screen, Sheet, Value},
    shader_ui::{self, ShaderScreen},
};
use sunrise_hooks::pages as added;

/// The language key of the screen's name.
const TITLE: &str = "sunrise.pages.settings";
const PACK_OPTIONS: &str = "sunrise.settings.tab.resource_pack_options";
const PACK_OPTIONS_ABOUT: &str = "sunrise.settings.tab.resource_pack_options.about";
/// The Resource Pack Options page while no selected pack has options.
const NO_PACK_OPTIONS: &str = "sunrise.settings.pack_options.none";
/// A selected pack's row: what it opens.
const PACK_OPTIONS_ROW: &str = "sunrise.pack.optionsInfo";
const GAMEPLAY: &str = "sunrise.settings.tab.gameplay";
const TOOLS: &str = "sunrise.settings.tab.tools";
const TOOLS_ABOUT: &str = "sunrise.settings.tab.tools.about";
const EXTRAS: &str = "sunrise.settings.tab.extras";
/// Enhanced A3's Performance Center page.
const PERFORMANCE: &str = "sunrise.settings.tab.performance";
const PERFORMANCE_ABOUT: &str = "sunrise.settings.tab.performance.about";
/// Enhanced A3's Independent GUI Scaling page.
const INTERFACE: &str = "sunrise.settings.tab.interface";
const INTERFACE_ABOUT: &str = "sunrise.settings.tab.interface.about";
/// The Shaders page's row to the picked pack's own settings (that page's name).
const SHADER_OPTIONS: &str = "sunrise.pages.shader_options";

/// A page of the screen, in [`TABS`]' order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Graphics(graphics_ui::Page),
    /// The selected resource packs' Polytone options (`pack_options_ui`), a pack a row.
    PackOptions,
    /// The extras (`extras_ui`): what changes how the game plays, all off by default.
    Gameplay,
    /// The AI agent.
    Tools,
    /// The pages crates register for Sunrise Settings.
    Extras,
    /// Enhanced A3's Performance Center.
    Performance,
    /// Enhanced A3's Independent GUI Scaling.
    Interface,
}

/// The pages, in order. Starling: a phone's Display page (orientation, aspect ratio, the camera
/// cutout and safe zones) after General, as the graphics screen lists it (`Page::ALL`).
pub const TABS: [Tab; 12 + cfg!(target_os = "android") as usize] = {
    use graphics_ui::Page as G;
    [
        Tab::Graphics(G::General),
        #[cfg(target_os = "android")]
        Tab::Graphics(G::Display),
        Tab::Graphics(G::Quality),
        Tab::Graphics(G::Performance),
        Tab::Graphics(G::Shaders),
        Tab::PackOptions,
        Tab::Graphics(G::Advanced),
        Tab::Graphics(G::Hdr),
        Tab::Performance,
        Tab::Interface,
        Tab::Gameplay,
        Tab::Tools,
        Tab::Extras,
    ]
};

/// One row of the Independent GUI Scaling page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GuiScaleRow {
    Enable(GuiInterface),
    Scale(GuiInterface),
    Reset(GuiInterface),
}

/// One row of Enhanced A3's Performance Center.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PerfRow {
    Profile,
    Dashboard,
    FpsLimit,
    RenderDistance,
    SimulationDistance,
    ChunkPriority,
    EntityDistance,
    Particles,
    Clouds,
    AmbientEffects,
    AnimatedTextures,
    ViewBobbing,
    Workers,
    ResolutionScale,
    DynamicResolution,
    TextureBudget,
    BlockEntityCaches,
}

/// A row, by the screen it comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SunriseRow {
    Graphics(graphics_ui::Item),
    /// A shader pack, or the folder's row (`shader_ui`'s pack list).
    Pack(shader_ui::Item),
    /// Opens the picked shader pack's own settings (`Page::ShaderOptions`).
    ShaderOptions,
    /// An extra: Gameplay's rows, and the shader pack key on Shaders.
    Extra(ExtraRow),
    /// Opens the options of the `.0`th selected pack that has some.
    PackOptions(usize),
    /// The note while no selected pack has options.
    NoPackOptions,
    /// Opens another options page.
    Open(Page),
    /// Enhanced A3's Performance Center.
    Perf(PerfRow),
    /// Enhanced A3's Independent GUI Scaling.
    GuiScale(GuiScaleRow),
}

/// The screen: the screens whose rows it hosts, and what it needs from the options screen.
#[derive(Default)]
pub struct SunriseScreen {
    pub(crate) graphics: GraphicsScreen,
    shader: ShaderScreen,
    extras: ExtrasScreen,
    /// The resource packs with options, by id with their title, as the options screen knows them
    /// (`OptionsUi::pack_configs`): the selected ones are listed.
    pub(crate) packs_with_options: Vec<(String, String)>,
    /// The pack whose options a row asked to open: the options screen opens them.
    opening: Option<String>,
    /// The last row acted on was the graphics screen's (`Screen::changes`): an extra's change is
    /// none Undo puts back, as on the extras' own page, which had no Undo.
    last_graphics: bool,
    /// A row changed a graphics setting since the screen opened, or since Undo: Undo shows
    /// for it, as on the graphics screen, though the value may have been stepped back. A `Cell`:
    /// `Screen::changes`, which sees the change, reads the screen without changing it.
    graphics_changed: std::cell::Cell<bool>,
}

impl SunriseScreen {
    /// The pack a row asked to open the options of, once.
    pub(crate) fn take_opening(&mut self) -> Option<String> {
        self.opening.take()
    }
    /// The selected packs that have options, topmost first, as the pack screen lists them.
    fn selected_with_options<'a>(&'a self, s: &'a Settings) -> Vec<&'a (String, String)> {
        let selected = s.resource_packs.iter().rev();
        selected
            .filter_map(|id| self.packs_with_options.iter().find(|(p, _)| p == id))
            .collect()
    }
    /// Resource Pack Options' rows: a row opening each selected pack with options, topmost first,
    /// or a note when none has any.
    fn pack_options_rows(&self, s: &Settings) -> Vec<Row<SunriseRow>> {
        let packs = self.selected_with_options(s);
        if packs.is_empty() {
            let note = Row::new(
                SunriseRow::NoPackOptions,
                lang::get(NO_PACK_OPTIONS),
                Value::Note,
            );
            return vec![note.live(false)];
        }
        let about = lang::get(PACK_OPTIONS_ROW);
        let rows = packs.into_iter().enumerate();
        rows.map(|(i, (_, title))| {
            Row::new(SunriseRow::PackOptions(i), title.clone(), Value::Press).about(about.clone())
        })
        .collect()
    }
    /// Shaders: the packs, the way to the picked one's settings, then Sunrise's own settings
    /// for every pack and the key that turns the pick off and on.
    fn shaders(&self, s: &Settings, groups: Vec<Group<SunriseRow>>) -> Vec<Group<SunriseRow>> {
        let mut packs: Vec<_> = (shader_ui::pack_rows(s).into_iter())
            .map(|row| row.map_id(SunriseRow::Pack))
            .collect();
        let why = shader_ui::settings_blocked(s).map(lang::get);
        // A row that opens a page ends in "...", as Tools' rows do.
        let name = format!("{}...", lang::get(SHADER_OPTIONS));
        let options = Row::new(SunriseRow::ShaderOptions, name, Value::Press);
        packs.push(
            options
                .about(lang::get(shader_ui::PACK_SETTINGS))
                .blocked(why),
        );
        let mut all = vec![Group {
            name: shader_ui::INSTALLED,
            rows: packs,
        }];
        all.extend(groups);
        let key = extras_ui::item_row(ExtraItem::ShaderPackKey, s).map_id(SunriseRow::Extra);
        // Starling: what a pack costs (`shader_ui::pack_cost_rows`) before the key.
        let mut built_in: Vec<_> = (shader_ui::pack_cost_rows(s).into_iter())
            .map(|row| row.map_id(SunriseRow::Pack))
            .collect();
        built_in.push(key);
        match all.iter_mut().find(|g| g.name == shader_ui::BUILT_IN) {
            Some(group) => group.rows.extend(built_in),
            None => all.push(Group {
                name: shader_ui::BUILT_IN,
                rows: built_in,
            }),
        }
        // Starling: on a phone what a pack costs goes above however many packs there are.
        if cfg!(target_os = "android") {
            all.reverse();
        }
        all
    }
    /// Tools: a row for each of its pages.
    fn tools() -> Vec<Row<SunriseRow>> {
        vec![open_row(Page::Agent, lang::get("sunrise.pages.open.agent"))]
    }
    /// Extras: the pages registered for Sunrise Settings.
    fn extras() -> Vec<Row<SunriseRow>> {
        let pages = crate::options_ui::registered_pages().iter().enumerate();
        pages
            .filter(|(_, page)| page.place() == added::Place::SunriseSettings)
            .map(|(i, page)| open_row(Page::Added(i), lang::get(page.title())))
            .collect()
    }
}

/// A row that opens `page`, with what the page holds as its description.
fn open_row(page: Page, name: String) -> Row<SunriseRow> {
    let about = crate::options_ui::page_tooltip(page).map_or_else(String::new, lang::get);
    Row::new(SunriseRow::Open(page), name, Value::Press).about(about)
}

/// A page of the screen, with its groups; one group shows no name over it.
fn sheet(
    tab: Tab,
    name: String,
    about: String,
    mut groups: Vec<Group<SunriseRow>>,
) -> Sheet<Tab, SunriseRow> {
    if let [only] = groups.as_mut_slice() {
        only.name = "";
    }
    Sheet::new(tab, name, about, groups)
}

impl Screen for SunriseScreen {
    type Page = Tab;
    type Row = SunriseRow;
    fn title(&self) -> &'static str {
        TITLE
    }
    /// Gameplay's descriptions run long, as the Extras page's did, and the packs' on Shaders as
    /// the pack list's did.
    fn note_lines_on(&self, tab: Tab) -> usize {
        match tab {
            Tab::Gameplay => extras_ui::NOTE_LINES,
            Tab::Graphics(graphics_ui::Page::Shaders) => shader_ui::NOTE_LINES,
            _ => self.note_lines(),
        }
    }
    /// The rows read what the graphics screen's, the pack list's and the extras' read, and the
    /// selected packs with options.
    fn stamp(&self, s: &Settings) -> u64 {
        let packs = self.selected_with_options(s);
        let parts = (
            self.graphics.stamp(s),
            self.shader.stamp(s),
            self.extras.stamp(s),
            packs,
        );
        shell::stamp_of(&parts)
    }
    fn sheets(&self, s: &Settings) -> Vec<Sheet<Tab, SunriseRow>> {
        let mut graphics = self.graphics.sheets(s).into_iter();
        let mut sheets = Vec::new();
        for tab in TABS {
            let made = match tab {
                Tab::Graphics(page) => {
                    let Some(g) = graphics.find(|g| g.id == page) else {
                        continue;
                    };
                    let groups = g.groups.into_iter();
                    let groups: Vec<_> = groups.map(|g| g.map_id(SunriseRow::Graphics)).collect();
                    // Shaders says what the pack list said: how to get packs, or how to pick.
                    let (groups, about) = match page {
                        graphics_ui::Page::Shaders => {
                            (self.shaders(s, groups), shader_ui::packs_about(s))
                        }
                        _ => (groups, g.about),
                    };
                    sheet(tab, g.name, about, groups)
                }
                Tab::PackOptions => {
                    let rows = self.pack_options_rows(s);
                    let about = lang::get(PACK_OPTIONS_ABOUT);
                    sheet(tab, lang::get(PACK_OPTIONS), about, vec![group(rows)])
                }
                // The extras' page, under its own description.
                Tab::Gameplay => {
                    let Some(extras) = self.extras.sheets(s).into_iter().next() else {
                        continue;
                    };
                    let groups = extras.groups.into_iter();
                    let groups = groups.map(|g| g.map_id(SunriseRow::Extra)).collect();
                    sheet(tab, lang::get(GAMEPLAY), extras.about, groups)
                }
                Tab::Performance => sheet(
                    tab,
                    lang::get(PERFORMANCE),
                    lang::get(PERFORMANCE_ABOUT),
                    perf_groups(s),
                ),
                Tab::Interface => sheet(
                    tab,
                    lang::get(INTERFACE),
                    lang::get(INTERFACE_ABOUT),
                    gui_scaling_groups(s),
                ),
                Tab::Tools => {
                    let about = lang::get(TOOLS_ABOUT);
                    sheet(tab, lang::get(TOOLS), about, vec![group(Self::tools())])
                }
                Tab::Extras => {
                    let rows = Self::extras();
                    if rows.is_empty() {
                        continue;
                    }
                    sheet(tab, lang::get(EXTRAS), String::new(), vec![group(rows)])
                }
            };
            sheets.push(made);
        }
        sheets
    }
    fn press(&mut self, s: &mut Settings, row: SunriseRow, back: bool) -> Vec<Output> {
        self.last_graphics = false;
        match row {
            SunriseRow::Graphics(item) => {
                self.last_graphics = true;
                self.graphics.press(s, item, back)
            }
            // A pick shows Undo by `differs`.
            SunriseRow::Pack(item) => self.shader.press(s, item, back),
            // The pick's options, read as the screen opened, as a pick read them, or as coming
            // back from them read them again.
            SunriseRow::ShaderOptions if shader_ui::settings_blocked(s).is_none() => {
                vec![Output::Push(Page::ShaderOptions)]
            }
            SunriseRow::ShaderOptions | SunriseRow::NoPackOptions => Vec::new(),
            SunriseRow::Extra(row) => self.extras.press(s, row, back),
            SunriseRow::PackOptions(i) => {
                let pack = self.selected_with_options(s).get(i).map(|p| p.0.clone());
                match pack {
                    Some(id) => {
                        self.opening = Some(id);
                        vec![Output::Push(Page::PackOptions)]
                    }
                    None => Vec::new(),
                }
            }
            SunriseRow::Open(page) => vec![Output::Push(page)],
            SunriseRow::Perf(row) => perf_press(s, row, back),
            SunriseRow::GuiScale(row) => gui_scale_press(s, row),
        }
    }
    fn slide(&mut self, s: &mut Settings, row: SunriseRow, position: f64) {
        self.last_graphics = false;
        match row {
            SunriseRow::Graphics(item) => {
                self.last_graphics = true;
                self.graphics.slide(s, item, position);
            }
            SunriseRow::Extra(row) => self.extras.slide(s, row, position),
            SunriseRow::Perf(row) => perf_slide(s, row, position),
            SunriseRow::GuiScale(GuiScaleRow::Scale(interface)) => {
                let (lo, hi) = interface.range();
                let span = f64::from(hi - lo);
                let percent = (f64::from(lo) + position.clamp(0.0, 1.0) * span).round() as u8;
                s.extras.set_gui_scale_percent(interface, percent);
            }
            _ => {}
        }
    }
    fn wheel_step(&mut self, s: &mut Settings, row: SunriseRow, back: bool) -> Option<Vec<Output>> {
        self.last_graphics = false;
        match row {
            SunriseRow::Graphics(item) => {
                self.last_graphics = true;
                self.graphics.wheel_step(s, item, back)
            }
            SunriseRow::Pack(item) => self.shader.wheel_step(s, item, back),
            SunriseRow::Extra(row) => self.extras.wheel_step(s, row, back),
            SunriseRow::Perf(row) => perf_wheel(s, row, back),
            SunriseRow::GuiScale(row) => gui_scale_wheel(s, row, back),
            _ => None,
        }
    }
    fn undoes(&self) -> bool {
        true
    }
    /// The graphics screen's settings and the shader pick, as the screen opened with them: not
    /// a pack's own options, which its settings page keeps.
    fn undo(&mut self, s: &mut Settings, before: &Settings) -> Vec<Output> {
        self.graphics_changed.set(false);
        let mut outputs = self.shader.undo_pick(s, before);
        outputs.extend(self.graphics.undo(s, before));
        outputs
    }
    /// Undo shows while a graphics setting was changed (as on the graphics screen) or the pick
    /// differs (as on the pack list: a pack picked and unpicked again isn't a change).
    fn differs(&self, s: &Settings, before: &Settings) -> Option<bool> {
        let pick = ShaderScreen::pick_differs(s, before);
        Some(self.graphics_changed.get() || pick)
    }
    /// A change of the graphics screen's, as it counts them: an extra changed here leaves no
    /// Undo, as on the extras' own page, nor does a key being bound (the shell starts the wait
    /// without a press). A pick shows Undo by `differs`.
    fn changes(&self, outputs: &[Output]) -> bool {
        let bound = outputs.iter().any(|o| matches!(o, Output::Bind(_)));
        let changed = self.last_graphics && !bound && self.graphics.changes(outputs);
        if changed {
            self.graphics_changed.set(true);
        }
        changed
    }
}

/// One group of rows, untitled.
fn group(rows: Vec<Row<SunriseRow>>) -> Group<SunriseRow> {
    Group { name: "", rows }
}

/// The Independent GUI Scaling page: one group per interface, with its on/off switch, its own
/// percent slider and its Reset to default button.
fn gui_scaling_groups(s: &Settings) -> Vec<Group<SunriseRow>> {
    let mut groups = Vec::with_capacity(GuiInterface::ALL.len());
    for interface in GuiInterface::ALL {
        let g = s.extras.gui_scale(interface);
        let (lo, hi) = interface.range();
        let name = lang::get(interface.caption_key());
        let position = f64::from(g.percent.saturating_sub(lo)) / f64::from(hi - lo);
        let enable = Row::new(
            SunriseRow::GuiScale(GuiScaleRow::Enable(interface)),
            lang::get("sunrise.gui_scaling.enable"),
            Value::Switch(g.enabled),
        )
        .about(lang::tr("sunrise.gui_scaling.enable.about", &[&name]));
        let scale = Row::new(
            SunriseRow::GuiScale(GuiScaleRow::Scale(interface)),
            lang::get("sunrise.gui_scaling.scale"),
            Value::Slider {
                position,
                steps: Some(u32::from(hi - lo)),
                text: format!("{}%", g.percent),
            },
        )
        .about(lang::tr("sunrise.gui_scaling.scale.about", &[&name]))
        .live(g.enabled);
        let reset = Row::new(
            SunriseRow::GuiScale(GuiScaleRow::Reset(interface)),
            lang::get("sunrise.gui_scaling.reset"),
            Value::Press,
        )
        .about(lang::tr("sunrise.gui_scaling.reset.about", &[&name]));
        groups.push(Group {
            name: interface.caption_key(),
            rows: vec![enable, scale, reset],
        });
    }
    groups
}

fn gui_scale_press(s: &mut Settings, row: GuiScaleRow) -> Vec<Output> {
    match row {
        GuiScaleRow::Enable(interface) => {
            let on = !s.extras.gui_scale(interface).enabled;
            s.extras.set_gui_scale_enabled(interface, on);
            vec![Output::Event(crate::options_ui::Event::Changed)]
        }
        GuiScaleRow::Reset(interface) => {
            s.extras.reset_gui_scale(interface);
            vec![Output::Event(crate::options_ui::Event::Changed)]
        }
        GuiScaleRow::Scale(_) => Vec::new(),
    }
}

fn gui_scale_wheel(s: &mut Settings, row: GuiScaleRow, back: bool) -> Option<Vec<Output>> {
    match row {
        GuiScaleRow::Enable(interface) => {
            let on = !s.extras.gui_scale(interface).enabled;
            s.extras.set_gui_scale_enabled(interface, on);
            Some(vec![Output::Event(crate::options_ui::Event::Changed)])
        }
        GuiScaleRow::Scale(interface) => {
            let (lo, hi) = interface.range();
            let cur = s.extras.gui_scale(interface).percent;
            let next = if back {
                cur.saturating_sub(1).max(lo)
            } else {
                cur.saturating_add(1).min(hi)
            };
            s.extras.set_gui_scale_percent(interface, next);
            Some(vec![Output::Event(crate::options_ui::Event::Changed)])
        }
        GuiScaleRow::Reset(_) => None,
    }
}

/// The frame caps the Performance Center offers. 260 is vanilla's "unlimited".
const PERF_FPS_LIMITS: [u32; 8] = [30, 40, 45, 50, 60, 90, 120, 260];
/// The block texture budgets, in MiB; zero is the automatic default (256 MiB).
const PERF_TEXTURE_BUDGETS: [u32; 5] = [0, 128, 256, 512, 1024];
const PERF_PARTICLE_KEYS: [&str; 3] = [
    "sunrise.performance.particles.all",
    "sunrise.performance.particles.decreased",
    "sunrise.performance.particles.minimal",
];
const PERF_CLOUD_VALUES: [&str; 3] = ["false", "fast", "true"];
const PERF_CLOUD_KEYS: [&str; 3] = [
    "sunrise.performance.clouds.off",
    "sunrise.performance.clouds.fast",
    "sunrise.performance.clouds.fancy",
];

fn perf_max_workers() -> u32 {
    std::thread::available_parallelism().map_or(8, |n| n.get() as u32)
}

fn perf_next<T: Copy + PartialEq>(all: &[T], now: T, back: bool) -> T {
    let i = all.iter().position(|x| *x == now).unwrap_or(0);
    let n = all.len();
    all[if back { (i + n - 1) % n } else { (i + 1) % n }]
}

fn perf_mark_custom(s: &mut Settings) {
    if s.extras.perf_profile() != PerfProfile::Custom {
        s.extras.set_perf_profile(PerfProfile::Custom);
    }
}

fn perf_choice(
    id: PerfRow,
    name: &str,
    about: &str,
    value: String,
) -> Row<SunriseRow> {
    Row::new(SunriseRow::Perf(id), lang::get(name), Value::Choice(value)).about(lang::get(about))
}

fn perf_switch(id: PerfRow, name: &str, about: &str, on: bool) -> Row<SunriseRow> {
    Row::new(SunriseRow::Perf(id), lang::get(name), Value::Switch(on)).about(lang::get(about))
}

fn perf_slider(
    id: PerfRow,
    name: &str,
    about: &str,
    position: f64,
    steps: u32,
    text: String,
) -> Row<SunriseRow> {
    Row::new(
        SunriseRow::Perf(id),
        lang::get(name),
        Value::Slider {
            position: position.clamp(0.0, 1.0),
            steps: Some(steps),
            text,
        },
    )
    .about(lang::get(about))
}

fn perf_fps_text(fps: u32) -> String {
    if fps >= 260 {
        lang::get("sunrise.performance.fps.unlimited")
    } else {
        lang::tr("sunrise.performance.fps.value", &[&fps])
    }
}

fn perf_texture_budget_text(mib: u32) -> String {
    if mib == 0 {
        lang::get("sunrise.performance.texture_budget.auto")
    } else {
        lang::tr("sunrise.performance.mib", &[&mib])
    }
}

/// Enhanced A3's Performance Center: profiles, frame pacing, chunk and distance controls,
/// visual load and memory. Every row changes an existing, live setting.
fn perf_groups(s: &Settings) -> Vec<Group<SunriseRow>> {
    let g = &s.sunrise;
    let profile = s.extras.perf_profile();
    let profiles = vec![
        perf_choice(
            PerfRow::Profile,
            "sunrise.performance.profile",
            "sunrise.performance.profile.about",
            lang::get(profile.label_key()),
        ),
        perf_switch(
            PerfRow::Dashboard,
            "sunrise.performance.dashboard",
            "sunrise.performance.dashboard.about",
            s.extras.perf_dashboard(),
        ),
    ];
    let pacing = vec![
        perf_choice(
            PerfRow::FpsLimit,
            "sunrise.performance.fps_limit",
            "sunrise.performance.fps_limit.about",
            perf_fps_text(s.max_fps),
        ),
        perf_switch(
            PerfRow::DynamicResolution,
            "sunrise.performance.dynamic_resolution",
            "sunrise.performance.dynamic_resolution.about",
            g.dynamic_resolution,
        ),
        perf_slider(
            PerfRow::ResolutionScale,
            "sunrise.performance.resolution_scale",
            "sunrise.performance.resolution_scale.about",
            f64::from(g.resolution_scale.clamp(50, 200) - 50) / 150.0,
            150,
            format!("{}%", g.resolution_scale),
        ),
    ];
    let chunks = vec![
        perf_slider(
            PerfRow::RenderDistance,
            "sunrise.performance.render_distance",
            "sunrise.performance.render_distance.about",
            f64::from(s.render_distance.clamp(2, 32) - 2) / 30.0,
            30,
            lang::tr("sunrise.performance.chunks", &[&s.render_distance]),
        ),
        perf_slider(
            PerfRow::SimulationDistance,
            "sunrise.performance.simulation_distance",
            "sunrise.performance.simulation_distance.about",
            f64::from(s.simulation_distance.clamp(4, 32) - 4) / 28.0,
            28,
            lang::tr("sunrise.performance.chunks", &[&s.simulation_distance]),
        ),
        perf_choice(
            PerfRow::ChunkPriority,
            "sunrise.performance.chunk_priority",
            "sunrise.performance.chunk_priority.about",
            lang::get(s.extras.chunk_priority().label_key()),
        ),
        perf_slider(
            PerfRow::EntityDistance,
            "sunrise.performance.entity_distance",
            "sunrise.performance.entity_distance.about",
            (s.entity_distance.clamp(0.5, 5.0) - 0.5) / 4.5,
            18,
            format!("{}%", (s.entity_distance * 100.0).round() as i32),
        ),
        perf_slider(
            PerfRow::Workers,
            "sunrise.performance.workers",
            "sunrise.performance.workers.about",
            f64::from(g.workers) / f64::from(perf_max_workers()),
            perf_max_workers(),
            if g.workers == 0 {
                lang::tr("Auto (%s)", &[&g.worker_threads()])
            } else {
                g.workers.to_string()
            },
        ),
    ];
    let visuals = vec![
        perf_choice(
            PerfRow::Particles,
            "sunrise.performance.particles",
            "sunrise.performance.particles.about",
            lang::get(PERF_PARTICLE_KEYS[usize::from(s.particles.min(2))]),
        ),
        perf_choice(
            PerfRow::Clouds,
            "sunrise.performance.clouds",
            "sunrise.performance.clouds.about",
            lang::get(PERF_CLOUD_KEYS[PERF_CLOUD_VALUES
                .iter()
                .position(|v| *v == s.clouds)
                .unwrap_or(2)]),
        ),
        perf_switch(
            PerfRow::AmbientEffects,
            "sunrise.performance.ambient",
            "sunrise.performance.ambient.about",
            g.sky || g.fog || g.weather,
        ),
        perf_switch(
            PerfRow::AnimatedTextures,
            "sunrise.performance.animated_textures",
            "sunrise.performance.animated_textures.about",
            g.animated_textures,
        ),
        perf_switch(
            PerfRow::ViewBobbing,
            "sunrise.performance.view_bobbing",
            "sunrise.performance.view_bobbing.about",
            s.view_bobbing,
        ),
    ];
    let caches = g.cache_shulker_boxes
        && g.cache_signs
        && g.cache_decorated_pots
        && g.cache_bells
        && g.cache_chests
        && g.cache_banners
        && g.cache_copper_golem_statues;
    let memory = vec![
        perf_choice(
            PerfRow::TextureBudget,
            "sunrise.performance.texture_budget",
            "sunrise.performance.texture_budget.about",
            perf_texture_budget_text(g.texture_budget_mib),
        ),
        perf_switch(
            PerfRow::BlockEntityCaches,
            "sunrise.performance.block_entity_caches",
            "sunrise.performance.block_entity_caches.about",
            caches,
        ),
    ];
    vec![
        Group {
            name: "sunrise.performance.group.profiles",
            rows: profiles,
        },
        Group {
            name: "sunrise.performance.group.pacing",
            rows: pacing,
        },
        Group {
            name: "sunrise.performance.group.chunks",
            rows: chunks,
        },
        Group {
            name: "sunrise.performance.group.visuals",
            rows: visuals,
        },
        Group {
            name: "sunrise.performance.group.memory",
            rows: memory,
        },
    ]
}

/// Steps one non-slider Performance Center row. Returns whether the setting changed.
fn perf_step(s: &mut Settings, row: PerfRow, back: bool) -> bool {
    match row {
        PerfRow::Profile => {
            let next = perf_next(&PerfProfile::ALL, s.extras.perf_profile(), back);
            apply_perf_profile(next, s);
            true
        }
        PerfRow::Dashboard => {
            let on = !s.extras.perf_dashboard();
            s.extras.set_perf_dashboard(on);
            true
        }
        PerfRow::FpsLimit => {
            let next = if let Some(i) = PERF_FPS_LIMITS.iter().position(|&v| v == s.max_fps) {
                PERF_FPS_LIMITS[if back {
                    (i + PERF_FPS_LIMITS.len() - 1) % PERF_FPS_LIMITS.len()
                } else {
                    (i + 1) % PERF_FPS_LIMITS.len()
                }]
            } else if back {
                PERF_FPS_LIMITS
                    .iter()
                    .rev()
                    .copied()
                    .find(|&v| v < s.max_fps)
                    .unwrap_or(PERF_FPS_LIMITS[PERF_FPS_LIMITS.len() - 1])
            } else {
                PERF_FPS_LIMITS
                    .iter()
                    .copied()
                    .find(|&v| v > s.max_fps)
                    .unwrap_or(PERF_FPS_LIMITS[0])
            };
            s.max_fps = next;
            perf_mark_custom(s);
            true
        }
        PerfRow::ChunkPriority => {
            let next = perf_next(&ChunkPriority::ALL, s.extras.chunk_priority(), back);
            s.extras.set_chunk_priority(next);
            perf_mark_custom(s);
            true
        }
        PerfRow::Particles => {
            let n = s.particles.min(2) as i16;
            s.particles = if back { (n + 2) % 3 } else { (n + 1) % 3 } as u8;
            perf_mark_custom(s);
            true
        }
        PerfRow::Clouds => {
            let i = PERF_CLOUD_VALUES
                .iter()
                .position(|v| *v == s.clouds)
                .unwrap_or(2);
            let n = PERF_CLOUD_VALUES.len();
            s.clouds = PERF_CLOUD_VALUES[if back { (i + n - 1) % n } else { (i + 1) % n }].into();
            perf_mark_custom(s);
            true
        }
        PerfRow::AmbientEffects => {
            let on = !(s.sunrise.sky || s.sunrise.fog || s.sunrise.weather);
            s.sunrise.sky = on;
            s.sunrise.fog = on;
            s.sunrise.weather = on;
            perf_mark_custom(s);
            true
        }
        PerfRow::AnimatedTextures => {
            s.sunrise.animated_textures = !s.sunrise.animated_textures;
            perf_mark_custom(s);
            true
        }
        PerfRow::ViewBobbing => {
            s.view_bobbing = !s.view_bobbing;
            perf_mark_custom(s);
            true
        }
        PerfRow::DynamicResolution => {
            s.sunrise.dynamic_resolution = !s.sunrise.dynamic_resolution;
            perf_mark_custom(s);
            true
        }
        PerfRow::TextureBudget => {
            let i = PERF_TEXTURE_BUDGETS
                .iter()
                .position(|&v| v == s.sunrise.texture_budget_mib)
                .unwrap_or(0);
            let n = PERF_TEXTURE_BUDGETS.len();
            s.sunrise.texture_budget_mib =
                PERF_TEXTURE_BUDGETS[if back { (i + n - 1) % n } else { (i + 1) % n }];
            perf_mark_custom(s);
            true
        }
        PerfRow::BlockEntityCaches => {
            let g = &mut s.sunrise;
            let on = !(g.cache_shulker_boxes
                && g.cache_signs
                && g.cache_decorated_pots
                && g.cache_bells
                && g.cache_chests
                && g.cache_banners
                && g.cache_copper_golem_statues);
            g.cache_shulker_boxes = on;
            g.cache_signs = on;
            g.cache_decorated_pots = on;
            g.cache_bells = on;
            g.cache_chests = on;
            g.cache_banners = on;
            g.cache_copper_golem_statues = on;
            perf_mark_custom(s);
            true
        }
        // Sliders are driven by `perf_slide`; a press on one keeps its value.
        PerfRow::RenderDistance
        | PerfRow::SimulationDistance
        | PerfRow::EntityDistance
        | PerfRow::Workers
        | PerfRow::ResolutionScale => false,
    }
}

fn perf_press(s: &mut Settings, row: PerfRow, back: bool) -> Vec<Output> {
    if perf_step(s, row, back) {
        vec![Output::Event(crate::options_ui::Event::Changed)]
    } else {
        Vec::new()
    }
}

fn perf_slide(s: &mut Settings, row: PerfRow, position: f64) {
    let pos = position.clamp(0.0, 1.0);
    match row {
        PerfRow::RenderDistance => {
            let next = (2.0 + pos * 30.0).round() as i32;
            if next != s.render_distance {
                s.render_distance = next;
                perf_mark_custom(s);
            }
        }
        PerfRow::SimulationDistance => {
            let next = (4.0 + pos * 28.0).round() as i32;
            if next != s.simulation_distance {
                s.simulation_distance = next;
                perf_mark_custom(s);
            }
        }
        PerfRow::EntityDistance => {
            let next = (((0.5 + pos * 4.5) * 4.0).round() / 4.0).clamp(0.5, 5.0);
            if (next - s.entity_distance).abs() > f64::EPSILON {
                s.entity_distance = next;
                perf_mark_custom(s);
            }
        }
        PerfRow::Workers => {
            let max = perf_max_workers();
            let next = (pos * f64::from(max)).round().clamp(0.0, f64::from(max)) as u32;
            let next = if next == 0 { 0 } else { next.max(1) };
            if next != s.sunrise.workers {
                s.sunrise.workers = next;
                perf_mark_custom(s);
            }
        }
        PerfRow::ResolutionScale => {
            let next = (50.0 + pos * 150.0).round() as u32;
            if next != s.sunrise.resolution_scale {
                s.sunrise.resolution_scale = next;
                perf_mark_custom(s);
            }
        }
        _ => {}
    }
}

fn perf_wheel(s: &mut Settings, row: PerfRow, back: bool) -> Option<Vec<Output>> {
    if matches!(
        row,
        PerfRow::RenderDistance
            | PerfRow::SimulationDistance
            | PerfRow::EntityDistance
            | PerfRow::Workers
            | PerfRow::ResolutionScale
    ) {
        return None;
    }
    perf_step(s, row, back);
    Some(vec![
        Output::Event(crate::options_ui::Event::ButtonClick),
        Output::Event(crate::options_ui::Event::Changed),
    ])
}

#[cfg(test)]
#[path = "sunrise_ui_tests.rs"]
mod tests;
