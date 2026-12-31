//! The tools that sum up the values of a layer: counted values, zones, volumes and comparisons. They read every pixel, so they work on
//! their own until they are done or stopped. Their numbers are in the panel with the results.

use crate::app::keyboard::{Following, in_row};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{self, Ui};
use geotiffy_core::{
    Base, ChangedAreas, Channel, Colours, Comparison, Counted, Crs, CutAndFill, Formula, LayerId,
    LiveOf, Measure, Measures, Outlet, Outlines, Ramp, Range, Raster, Rim, Rule, Shift,
    StockpileReport, Style, ValueArea, Values, Volume, Volumes, ZoneName, Zoned, Zones,
};

pub mod changes;
pub mod piles;

use crate::lineup::describe;

use super::areas::Areas;
use super::files::InUse;
use super::flowing::least_depth;
use super::ground::BANDS_OF_PICTURE;
use super::heights::Matching;
use super::jobs::{Job, Progress};
use super::layers::{Action, PolygonsFor, note, warning};
use super::making::{Around, field, shift_in, sized_field};
use super::polygon_choice::{PolygonChoice, PolygonLayer, Polygons};
use super::saving::Reporting;
use super::sizes::{self, Differences, Typed, area_text, decimals, volume_text, weight_text};
use super::sources::{Candidate, Pick, Source, conversion};
use super::status::number_text;
use super::styling::{band_name, choice, labelled};
use super::waiting::Waiting;
use super::water::{self, Asked, Filled};
use changes::Compared;

/// What two layers are needed for says so.
const NO_OTHER: &str = "There is no other layer: open the other file too";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Values,
    Zones,
    Volume,
    Comparison,
    CutAndFill,
    Water,
}

impl Kind {
    fn button(self) -> &'static str {
        match self {
            Kind::Values => "Count",
            Kind::Zones => "Sum up",
            Kind::Volume => "Measure",
            Kind::Comparison => "Compare them",
            Kind::CutAndFill => "Measure",
            Kind::Water => "Fill",
        }
    }

    fn doing(self) -> &'static str {
        match self {
            Kind::Values => "Counting the values of",
            Kind::Zones => "Summing up the zones of",
            Kind::Volume => "Measuring the volume of",
            Kind::Comparison => "Comparing",
            Kind::CutAndFill => "Measuring the cut and fill of",
            Kind::Water => "Filling a hollow of",
        }
    }

    /// What it finds.
    fn numbers(self) -> &'static str {
        match self {
            Kind::Values => "values",
            Kind::Zones => "zones",
            Kind::Volume => "volume",
            Kind::Comparison => "comparison",
            Kind::CutAndFill => "cut-and-fill",
            Kind::Water => "curve",
        }
    }

    fn problem(self) -> &'static str {
        match self {
            Kind::Values => "It cannot be counted",
            Kind::Zones => "The zones cannot be summed up",
            Kind::Volume => "The volume cannot be measured",
            Kind::Comparison => "They cannot be compared",
            Kind::CutAndFill => "The change cannot be measured",
            Kind::Water => "The water cannot be worked out",
        }
    }
}

/// Which pixels are looked at.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Inside {
    LayerPolygons,
    Polygons,
    Outline,
    Layer,
    Everything,
    Nowhere,
}

impl Inside {
    fn name(self) -> &'static str {
        match self {
            Inside::Nowhere => "None",
            Inside::LayerPolygons => "The polygons of a layer",
            Inside::Polygons => "The polygons of a file",
            Inside::Outline => "Drawn outlines",
            Inside::Layer => "The values of a layer",
            Inside::Everything => "Everything",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Against {
    Rim(Rim),
    Level,
    Layer,
}

impl Against {
    const ALL: [Against; 5] = [
        Against::Rim(Rim::Plane),
        Against::Rim(Rim::Lowest),
        Against::Rim(Rim::Mean),
        Against::Level,
        Against::Layer,
    ];

    fn name(self) -> &'static str {
        match self {
            Against::Rim(Rim::Plane) => "Plane through the outline",
            Against::Rim(Rim::Lowest) => "Lowest of the outline",
            Against::Rim(Rim::Mean) => "Mean of the outline",
            Against::Level => "Typed height",
            Against::Layer => "Another layer",
        }
    }

    fn about(self) -> &'static str {
        match self {
            Against::Rim(Rim::Plane) => {
                "A tilted plane, as close as can be to the heights along the outline. For a pile on a slope."
            }
            Against::Rim(Rim::Lowest) => "The lowest height along the outline.",
            Against::Rim(Rim::Mean) => "The mean of the heights along the outline.",
            Against::Level => "The same height everywhere, such as the water level of a basin.",
            Against::Layer => "Such as the ground below a surface, or an earlier survey.",
        }
    }
}

/// What outlines are chosen for.
#[derive(Clone, Copy)]
enum Outlined {
    Zones,
    Volume,
    /// The ground that did not change, for lining up.
    Unchanged,
    /// What gets its own cut and fill, such as the parts of a site.
    Change,
}

/// Outlines that are still to be read.
#[derive(Clone, PartialEq)]
pub enum Shapes {
    Drawn(Outlines),
    Chosen {
        polygons: Polygons,
        /// The column with their names.
        names: Option<String>,
    },
}

impl std::fmt::Debug for Shapes {
    /// Not their corners, of which there can be millions.
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Shapes::Drawn(_) => formatter.write_str("Drawn"),
            Shapes::Chosen { polygons, .. } => write!(formatter, "Chosen({})", polygons.name()),
        }
    }
}

impl Shapes {
    pub fn outlines(self) -> Result<Outlines, String> {
        match self {
            Shapes::Drawn(outlines) => Ok(outlines),
            Shapes::Chosen { polygons, names } => polygons.outlines(names.as_deref()),
        }
    }

    /// The file they are read from, when they are not drawn.
    pub fn file(&self) -> Option<&Path> {
        match self {
            Shapes::Drawn(_) => None,
            Shapes::Chosen { polygons, .. } => Some(polygons.file()),
        }
    }
}

/// Two surveys of the same ground, and the changes of height that are ignored.
#[derive(Clone, PartialEq)]
pub struct Surveys {
    pub after: Source,
    pub band: usize,
    pub before: Source,
    pub before_band: usize,
    /// In the unit of the heights of the later one.
    pub ignore_below: f64,
    /// That unit.
    pub unit: Option<String>,
    /// What the heights of either count as where its file does not say it.
    pub heights: Vec<String>,
    /// What they are called in the results: their layers, and their bands where they have several.
    pub names: (String, String),
    /// What a formula calls their layers: their names, told apart.
    pub called: (String, String),
}

impl std::fmt::Debug for Surveys {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(
            formatter,
            "Surveys({} since {})",
            self.names.0, self.names.1
        )
    }
}

impl Surveys {
    fn about(&self) -> About {
        About {
            kind: Kind::CutAndFill,
            name: self.names.0.clone(),
            sources: vec![self.after.clone(), self.before.clone()],
            names: None,
            own: None,
            unit: self.unit.clone(),
            heights: self.heights.clone(),
            is_drawn: false,
            polygons: None,
        }
    }

    /// A layer of the later heights less the earlier ones, which are multiplied by `ratio` to be in the same unit. The changes
    /// that are ignored are see-through.
    fn live(&self, ratio: f64) -> Result<LiveOf, String> {
        let (after, before) = (&self.called.0, &self.called.1);
        let before = match ratio == 1.0 {
            true => format!("\"{before}@{}\"", self.before_band),
            false => format!("\"{before}@{}\" * {ratio}", self.before_band),
        };
        let change = format!("\"{after}@{}\" - {before}", self.band);
        let text = match self.ignore_below > 0.0 {
            true => format!(
                "if(abs({change}) < {}, nodata, {change})",
                self.ignore_below
            ),
            false => change,
        };
        let names = [after.as_str(), &self.called.1];
        let formula = Formula::parse(&text)
            .and_then(|formula| formula.uses(&names).map(|used| (formula, used)))
            .map_err(|mistake| format!("the formula is wrong {mistake}"))?;
        let formula = (formula.0.for_used(&formula.1)).ok_or("the formula is too long")?;
        Ok(LiveOf {
            recipe: geotiffy_core::Recipe::Formula(formula),
            sources: vec![
                (names[0].into(), self.after.layer),
                (names[1].into(), self.before.layer),
            ],
        })
    }
}

/// What a formula calls two layers: their names, changed where it could not read them or tell them apart.
fn called(after: &str, before: &str) -> (String, String) {
    let (after, before) = (after.replace('"', "'"), before.replace('"', "'"));
    match after == before {
        true => (after, format!("{before} (2)")),
        false => (after, before),
    }
}

/// The colours of a change: cut red, fill blue, and no change white between them, as far as `largest` on each side.
fn change_look(largest: f64) -> Style {
    let mut channel = Channel::new(1, Rule::Typed);
    channel.range = Range::new(-largest, largest);
    Style::from(Colours::Ramp {
        channel,
        ramp: Ramp::Vik,
        is_reversed: true,
        light: None,
    })
}

/// Areas of cut and fill that have been written to a file.
pub struct AreasWritten {
    pub areas: ChangedAreas,
    pub file: PathBuf,
    /// What the earlier heights are multiplied by to be in the unit of the later ones.
    pub ratio: f64,
    pub surveys: Surveys,
    /// That of the later survey, which the bounds of the areas are in.
    pub crs: Option<Crs>,
}

/// What volumes are measured of, and what a report of the piles is made from. It is made when it is saved, since it reads the
/// surface again for each base.
#[derive(PartialEq)]
pub struct Reported {
    source: Source,
    band: usize,
    pub shapes: Shapes,
    against: Against,
    level: f64,
    other: Option<(Source, usize)>,
    density: Option<f64>,
    name: String,
}

impl Reporting for Reported {
    fn name(&self) -> &str {
        &self.name
    }

    fn write(&self, file: &Path, measures: Measures, overwrite: bool) -> Result<(), String> {
        let outlines = self.shapes.clone().outlines()?;
        let (_in_use, raster) = self.source.file.open()?;
        let other = match &self.other {
            Some((source, band)) => Some((source.file.open()?, *band)),
            None => None,
        };
        let other_raster = other.as_ref().map(|((_, raster), band)| (raster, *band));
        let base = base_of(self.against, self.level, other_raster);
        let asked = StockpileReport {
            units: Some(measures),
            band: self.band,
            chosen: Some(&base),
            density: self.density,
        };
        let going_on = &mut |_| std::ops::ControlFlow::Continue(());
        let report = (raster.stockpile_report(&outlines, &asked, going_on))
            .map_err(|error| error.to_string())?;
        let mut sources = vec![self.source.file.path()];
        sources.extend(self.other.as_ref().map(|(source, _)| source.file.path()));
        sources.extend(self.shapes.file());
        (report.save(file, &sources, overwrite)).map_err(|error| error.to_string())
    }
}

/// The base that `against` names, with the level typed and the other layer chosen.
fn base_of<'a>(against: Against, level: f64, other: Option<(&'a Raster, usize)>) -> Base<'a> {
    match (against, other) {
        (Against::Rim(rim), _) => Base::Rim(rim),
        (_, Some((raster, band))) => Base::Raster { raster, band },
        _ => Base::Level(level),
    }
}

enum Found {
    Values(Counted),
    Zones(Zoned),
    Volumes {
        volumes: Volumes,
        /// In tonnes for each cubic metre, as typed.
        density: Option<f64>,
        /// When they were measured inside outlines.
        report: Option<Arc<Reported>>,
    },
    /// With what its differences are.
    Comparison(Comparison, String),
    CutAndFill {
        totals: CutAndFill,
        /// When it is large enough to matter.
        shift: Option<Shift>,
        ratio: f64,
        /// The change inside each area, with its name.
        within: Vec<(String, CutAndFill)>,
        compared: Arc<Compared>,
    },
    Areas(Box<AreasWritten>),
    Water(Arc<Filled>),
}

/// What the numbers are about.
struct About {
    kind: Kind,
    name: String,
    /// The numbers are gone when one of these changes.
    sources: Vec<Source>,
    /// The layer and the band whose style may name the values.
    names: Option<(LayerId, usize)>,
    /// Those that are summed up, whose style may name their values in turn.
    own: Option<(LayerId, usize)>,
    unit: Option<String>,
    /// What the heights count as where the files do not say it.
    heights: Vec<String>,
    /// They are about the outline that the user has drawn.
    is_drawn: bool,
    /// The layer of the map whose polygons they are about, and its name.
    polygons: Option<(LayerId, String)>,
}

struct Running {
    about: About,
    progress: Progress,
    /// Nothing when it was stopped.
    job: Job<Result<Option<Found>, String>>,
}

pub struct Summing {
    zones: Inside,
    volume: Inside,
    unchanged: Inside,
    change: Inside,
    against: Against,
    level: String,
    /// How far values may lie apart and still be the same.
    tolerance: String,
    /// The changes of height that are ignored.
    ignore_below: Typed,
    /// The layer with the zones, or the one to compare with.
    other: Pick,
    matching: Matching,
    polygons: PolygonChoice,
    /// The column with the names of the polygons.
    names: Option<String>,
    /// The outlines drawn on the map.
    pub areas: Areas,
    /// In tonnes for each cubic metre, as typed.
    density: Typed,
    running: Option<Running>,
    found: Option<(About, Found)>,
    problem: Option<(Kind, String)>,
    /// Hollows less deep than this are passed over, as typed.
    least_depth: Typed,
    /// Where on the map the water is to come from: a place clicked, until the panel has seen it.
    pub water_place: Option<(f64, f64)>,
    /// As chosen.
    water_level: f64,
    /// Where the water that is worked out comes from.
    water_asked: Option<(f64, f64)>,
}

/// The band of a layer to look at.
#[derive(Clone, Copy)]
pub struct Subject<'a, 'b> {
    pub raster: &'a Candidate<'b>,
    pub band: usize,
}

impl Subject<'_, '_> {
    fn about(&self, kind: Kind) -> About {
        let info = self.raster.info;
        let name = match info.bands.len() {
            1 => self.raster.name.to_owned(),
            _ => format!("{}, band {}", self.raster.name, band_name(info, self.band)),
        };
        About {
            kind,
            name,
            sources: vec![self.raster.source.clone()],
            names: None,
            own: Some((self.raster.layer(), self.band)),
            unit: self.unit().map(str::to_owned),
            heights: match kind {
                Kind::Volume | Kind::Water => self.about_heights().into_iter().collect(),
                _ => Vec::new(),
            },
            is_drawn: false,
            polygons: None,
        }
    }

    fn about_heights(&self) -> Option<String> {
        self.raster.info.bands.get(self.band - 1)?.about_heights()
    }

    pub(super) fn unit(&self) -> Option<&str> {
        let band = self.raster.info.bands.get(self.band - 1);
        band.and_then(|band| band.height_unit())
    }

    /// What is typed as a difference of its heights, in their unit.
    pub(super) fn typed(&self, typed: &Typed) -> Option<f64> {
        typed.of_file(self.unit(), self.raster.info.crs.is_some())
    }

    /// How differences of its heights are shown.
    pub(super) fn differences(&self, measures: Measures) -> Differences {
        Differences::new(measures, self.unit(), self.raster.info.crs.is_some())
    }

    pub(super) fn opener(&self) -> impl FnOnce() -> Result<(InUse, Raster), String> + Send + use<> {
        let source = self.raster.source.clone();
        move || source.file.open()
    }
}

/// Nothing when it was stopped.
fn unless_stopped<T>(outcome: geotiffy_core::Result<T>) -> Result<Option<T>, String> {
    match outcome {
        Ok(found) => Ok(Some(found)),
        Err(error) if error.is_cancelled() => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

impl Summing {
    pub fn new() -> Self {
        Summing {
            zones: Inside::Polygons,
            volume: Inside::Outline,
            unchanged: Inside::Nowhere,
            change: Inside::Nowhere,
            against: Against::Rim(Rim::Plane),
            level: String::new(),
            tolerance: String::new(),
            ignore_below: Typed::default(),
            other: Pick::default(),
            matching: Matching::default(),
            polygons: PolygonChoice::default(),
            names: None,
            areas: Areas::default(),
            density: Typed::default(),
            running: None,
            found: None,
            problem: None,
            least_depth: Typed::default(),
            water_place: None,
            water_level: 0.0,
            water_asked: None,
        }
    }

    /// Whether what is summed up lies inside a drawn outline.
    pub fn takes_outline(&self, kind: Kind) -> bool {
        match kind {
            Kind::Values | Kind::Comparison | Kind::Water => false,
            Kind::CutAndFill => self.change == Inside::Outline,
            Kind::Zones => self.zones == Inside::Outline,
            Kind::Volume => self.volume == Inside::Outline,
        }
    }

    /// Whether the ground that did not change lies inside a drawn outline.
    pub fn takes_unchanged_outline(&self) -> bool {
        self.unchanged == Inside::Outline
    }

    /// Keeps an outline that has just been finished on the map. Returns whether there is one more.
    pub fn settle_areas(&mut self) -> bool {
        let is_more = self.areas.settle();
        if is_more {
            self.forget_drawn();
        }
        is_more
    }

    /// The outlines are others now, and the numbers would seem to be about them.
    fn forget_drawn(&mut self) {
        self.found.take_if(|(about, _)| about.is_drawn);
    }

    /// The outlines drawn on the map, to be changed.
    pub fn show_areas(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        if self.areas.show(ui, actions) {
            self.forget_drawn();
        }
    }

    /// Takes the polygons of a layer, which has the outlines `saved`, in place of those drawn. Returns whether it does: not
    /// when others have been drawn since.
    pub fn take_saved(&mut self, layer: LayerId, saved: &Outlines) -> bool {
        let drawn = self.areas.outlines(None);
        if drawn.is_none_or(|drawn| drawn.list != saved.list) {
            return false;
        }
        self.areas.clear();
        self.polygons.choose(layer);
        self.names = Some("name".to_owned());
        for inside in [
            &mut self.zones,
            &mut self.volume,
            &mut self.unchanged,
            &mut self.change,
        ] {
            if *inside == Inside::Outline {
                *inside = Inside::LayerPolygons;
            }
        }
        true
    }

    /// The polygons that make zones, or that volumes are measured in.
    pub fn polygons(&mut self) -> &mut PolygonChoice {
        &mut self.polygons
    }

    /// The file of a layer has changed, or the layer is gone.
    pub fn forget(&mut self, layer: LayerId) {
        let is_about = |about: &About| {
            let polygons = about.polygons.as_ref().map(|(polygons, _)| *polygons);
            about.sources.iter().any(|it| it.layer == layer) || polygons == Some(layer)
        };
        let found = self.found.take_if(|(about, _)| is_about(about));
        let running = self.running.as_ref().filter(|it| is_about(&it.about));
        if let Some(running) = running {
            running.progress.stop();
        }
        let about = (running.map(|it| &it.about)).or(found.as_ref().map(|(about, _)| about));
        if let Some(about) = about {
            let name = match &about.polygons {
                Some((polygons, name)) if *polygons == layer => name,
                _ => &about.name,
            };
            let problem = format!("{name} has changed, or is gone. Start again.");
            self.problem = Some((about.kind, problem));
        }
    }

    /// The user has seen enough of the numbers.
    pub fn close(&mut self) {
        self.found = None;
    }

    pub fn stop(&self) {
        if let Some(running) = &self.running {
            running.progress.stop();
        }
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.running.is_none()
    }

    pub fn receive(&mut self, context: &egui::Context) {
        let Some(running) = self.running.take() else {
            return;
        };
        let kind = running.about.kind;
        match running.job.result() {
            None => {
                // So that the bar moves.
                context.request_repaint_after(std::time::Duration::from_millis(100));
                self.running = Some(running);
            }
            Some(Some(Ok(Some(found)))) => {
                if let Found::Water(filled) = &found {
                    self.water_level = filled.water.level;
                }
                self.found = Some((running.about, found));
            }
            // Stopped.
            Some(Some(Ok(None))) => {}
            Some(Some(Err(problem))) => self.problem = Some((kind, problem)),
            Some(None) => self.problem = Some((kind, "This stopped unexpectedly".into())),
        }
    }

    fn start(
        &mut self,
        context: &egui::Context,
        about: About,
        work: impl FnOnce(&Progress) -> Result<Option<Found>, String> + Send + 'static,
    ) {
        let progress = Progress::default();
        let reported = progress.clone();
        (self.found, self.problem) = (None, None);
        self.running = Some(Running {
            about,
            progress,
            job: Job::start(context, move || work(&reported)),
        });
    }

    pub fn show_count(&mut self, ui: &mut Ui, subject: Subject) {
        note(
            ui,
            "Counts every pixel of each value, and measures how much ground they cover. For classes and other whole numbers.",
        );
        if self.start_button(ui, Kind::Values, None) {
            let band = subject.band;
            let mut about = subject.about(Kind::Values);
            about.names = Some((subject.raster.layer(), band));
            let open = subject.opener();
            self.start(ui.ctx(), about, move |progress| {
                let (_in_use, raster) = open()?;
                let counted = raster.count_values(band, &mut |done| progress.report(done));
                let conversion = conversion(raster.info(), band);
                let counted = unless_stopped(counted)?;
                Ok(counted.map(|it| Found::Values(it.converted(conversion))))
            });
        }
        self.show_progress(ui, Kind::Values);
    }

    /// Says whether the work is to start. `missing` is what has to be chosen before.
    fn start_button(&self, ui: &mut Ui, kind: Kind, missing: Option<&str>) -> bool {
        if let Some(missing) = missing {
            note(ui, missing);
        }
        let is_possible = self.running.is_none() && missing.is_none();
        let button = egui::Button::new(kind.button());
        ui.add_enabled(is_possible, button).clicked()
    }

    fn show_progress(&self, ui: &mut Ui, kind: Kind) {
        if let Some(Running {
            about, progress, ..
        }) = &self.running
        {
            note(ui, &format!("{} {}", about.kind.doing(), about.name));
            ui.horizontal(|ui| {
                let stop = egui::Button::new("Stop this").small();
                if ui.add_enabled(!progress.is_stopping(), stop).clicked() {
                    progress.stop();
                }
                ui.add(egui::ProgressBar::new(progress.done()).show_percentage());
            });
        }
        if let Some((_, problem)) = self.problem.as_ref().filter(|(of, _)| *of == kind) {
            warning(ui, &format!("{}: {problem}", kind.problem()));
        }
        if (self.found.as_ref()).is_some_and(|(about, _)| about.kind == kind) {
            note(ui, "The numbers are in the panel Results.");
        }
    }

    /// Offers `all`, and what belongs to the chosen one. Returns what is still missing.
    fn show_inside(
        &mut self,
        ui: &mut Ui,
        outlined: Outlined,
        all: &[Inside],
        layers: &[PolygonLayer],
        actions: &mut Vec<Action>,
    ) -> Option<&'static str> {
        let (label, inside) = match outlined {
            Outlined::Zones => ("Zones:", &mut self.zones),
            Outlined::Volume => ("Within:", &mut self.volume),
            Outlined::Unchanged => ("Unchanged ground:", &mut self.unchanged),
            Outlined::Change => ("Areas:", &mut self.change),
        };
        let before = *inside;
        choice(ui, label, inside.name(), |ui| {
            for other in all {
                ui.selectable_value(inside, *other, other.name());
            }
        });
        let inside = *inside;
        match inside {
            Inside::LayerPolygons | Inside::Polygons => {
                let purpose = PolygonsFor::Summing;
                let polygons = match inside {
                    Inside::LayerPolygons => self.polygons.show_layer(ui, purpose, layers, actions),
                    _ => (self.polygons.show_file(ui, purpose, "", actions))
                        .ok_or("Choose a file with polygons"),
                };
                let polygons = match polygons {
                    Ok(polygons) => polygons,
                    Err(missing) => return Some(missing),
                };
                // Another file or layer may not have that column.
                self.names.take_if(|name| !polygons.columns.contains(name));
                if !matches!(outlined, Outlined::Unchanged) {
                    choose_names(ui, &mut self.names, &polygons.columns);
                }
                None
            }
            Inside::Outline => {
                if before != inside && self.areas.is_empty() {
                    actions.push(Action::Draw);
                }
                self.show_areas(ui, actions);
                self.areas.missing()
            }
            Inside::Layer | Inside::Everything | Inside::Nowhere => None,
        }
    }

    /// The outlines that have been chosen. None when something else makes the zones.
    fn shapes(&self, inside: Inside, map: Option<&Crs>) -> Option<Shapes> {
        match inside {
            Inside::LayerPolygons => Some(Shapes::Chosen {
                polygons: self.polygons.of_layer()?.clone(),
                names: self.names.clone(),
            }),
            Inside::Polygons => Some(Shapes::Chosen {
                polygons: self.polygons.file.clone()?,
                names: self.names.clone(),
            }),
            Inside::Outline => Some(Shapes::Drawn(self.areas.outlines(map)?)),
            Inside::Layer | Inside::Everything | Inside::Nowhere => None,
        }
    }

    /// "Line up with:" and "Unchanged ground:": the other layer and the outlines, or what is missing.
    pub fn show_lining_up<'a, 'b>(
        &mut self,
        ui: &mut Ui,
        subject: Subject,
        rasters: &'a [Candidate<'b>],
        around: Around,
        actions: &mut Vec<Action>,
    ) -> Result<(Subject<'a, 'b>, Option<Shapes>), &'static str> {
        let other = self.choose_other_heights(ui, "Line up with:", subject, rasters);
        const ALL: [Inside; 4] = [
            Inside::Nowhere,
            Inside::LayerPolygons,
            Inside::Polygons,
            Inside::Outline,
        ];
        let missing = self.show_inside(ui, Outlined::Unchanged, &ALL, around.polygons, actions);
        note(
            ui,
            match self.unchanged {
                Inside::Nowhere => "The heights stay as they are.",
                _ => {
                    "Mark only ground that did not change, such as roads and roofs: the heights move by how much higher or lower they lie there, the median."
                }
            },
        );
        let other = other.ok_or(NO_OTHER)?;
        if let Some(missing) = missing {
            return Err(missing);
        }
        let shapes = match self.unchanged {
            Inside::Nowhere => None,
            inside => {
                let shapes = self.shapes(inside, around.map);
                let shapes = shapes.ok_or("Draw or choose the unchanged ground first")?;
                Some(match shapes {
                    Shapes::Chosen { polygons, .. } => Shapes::Chosen {
                        polygons,
                        names: None,
                    },
                    drawn => drawn,
                })
            }
        };
        Ok((other, shapes))
    }

    /// The layer of the map whose polygons are chosen.
    fn polygons_of(&self, inside: Inside) -> Option<(LayerId, String)> {
        let polygons = (inside == Inside::LayerPolygons).then(|| self.polygons.of_layer())??;
        Some((polygons.layer()?, polygons.name()))
    }

    /// The band of another layer, for zones.
    fn choose_other<'a, 'b>(
        &mut self,
        ui: &mut Ui,
        label: &str,
        subject: Subject,
        rasters: &'a [Candidate<'b>],
    ) -> Option<Subject<'a, 'b>> {
        let own = Some(subject.raster.layer());
        self.other.choose(ui, label, "Its band:", rasters, own);
        let raster = self.other.chosen(rasters, own)?;
        Some(Subject {
            raster,
            band: self.other.band(raster),
        })
    }

    /// The heights of another layer, as a base or as the other survey.
    fn choose_other_heights<'a, 'b>(
        &mut self,
        ui: &mut Ui,
        label: &str,
        subject: Subject,
        rasters: &'a [Candidate<'b>],
    ) -> Option<Subject<'a, 'b>> {
        let own = Some(subject.raster.layer());
        self.other
            .choose_heights(ui, label, "Its band:", rasters, own);
        let raster = self.other.chosen_heights(rasters, own)?;
        // It stays when others come, such as a converted copy of the later survey.
        if raster.likeness.is_heights() {
            self.other.layer = Some(raster.layer());
        }
        Some(Subject {
            raster,
            band: self.other.band(raster),
        })
    }

    pub fn show_zones(
        &mut self,
        ui: &mut Ui,
        subject: Subject,
        rasters: &[Candidate],
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        const ALL: [Inside; 4] = [
            Inside::LayerPolygons,
            Inside::Polygons,
            Inside::Outline,
            Inside::Layer,
        ];
        note(
            ui,
            "The mean, the sum and other numbers about the values in each zone.",
        );
        let mut missing = self.show_inside(ui, Outlined::Zones, &ALL, around.polygons, actions);
        let mut other = None;
        if self.zones == Inside::Layer {
            other = self.choose_other(ui, "Their layer:", subject, rasters);
            match other {
                Some(_) => note(
                    ui,
                    "The pixels with the same value are one zone. For classes and other whole numbers.",
                ),
                None => missing = Some(NO_OTHER),
            }
        }
        if self.start_button(ui, Kind::Zones, missing) {
            let band = subject.band;
            let mut about = subject.about(Kind::Zones);
            about.is_drawn = self.zones == Inside::Outline;
            about.polygons = self.polygons_of(self.zones);
            let open = subject.opener();
            if let Some(other) = other {
                about.sources.push(other.raster.source.clone());
                about.names = Some((other.raster.layer(), other.band));
                let (open_zones, of_zones) = (other.opener(), other.band);
                self.start(ui.ctx(), about, move |progress| {
                    let (_in_use, zones) = open_zones()?;
                    let zones = Zones::Values {
                        raster: &zones,
                        band: of_zones,
                    };
                    let (_in_use, raster) = open()?;
                    let zoned = raster.zones(band, &zones, &mut |done| progress.report(done));
                    Ok(unless_stopped(zoned)?.map(Found::Zones))
                });
            } else if let Some(shapes) = self.shapes(self.zones, around.map) {
                self.start(ui.ctx(), about, move |progress| {
                    let zones = Zones::Outlines(&shapes.outlines()?);
                    let (_in_use, raster) = open()?;
                    let zoned = raster.zones(band, &zones, &mut |done| progress.report(done));
                    Ok(unless_stopped(zoned)?.map(Found::Zones))
                });
            }
        }
        self.show_progress(ui, Kind::Zones);
    }

    /// The base that volumes are measured from.
    fn choose_base(&mut self, ui: &mut Ui, subject: Subject, rasters: &[Candidate]) {
        choice(ui, "Base:", self.against.name(), |ui| {
            for against in Against::ALL {
                ui.selectable_value(&mut self.against, against, against.name());
            }
        });
        note(ui, self.against.about());
        match self.against {
            Against::Rim(_) => {}
            Against::Level => {
                let unit = subject.unit().map(|unit| format!(", in {unit}"));
                let hint = format!("As the heights of the layer{}", unit.unwrap_or_default());
                field(ui, "Height:", &mut self.level, "", &hint);
            }
            Against::Layer => {
                if let Some(other) = self.choose_other_heights(ui, "Base layer:", subject, rasters)
                {
                    self.matching.warn(ui, subject.raster, other.raster);
                }
            }
        }
    }

    /// The height and the layer of the base, as chosen, or what is missing.
    fn base<'a, 'b>(
        &self,
        subject: Subject,
        rasters: &'a [Candidate<'b>],
    ) -> Result<(f64, Option<Subject<'a, 'b>>), &'static str> {
        match self.against {
            Against::Rim(_) => Ok((0.0, None)),
            Against::Level => {
                let typed = self.level.trim().parse().ok();
                let level = typed.filter(|level: &f64| level.is_finite());
                Ok((level.ok_or("Type the height of the base")?, None))
            }
            Against::Layer => {
                let own = Some(subject.raster.layer());
                let raster = self.other.chosen_heights(rasters, own);
                let raster = raster.ok_or(NO_OTHER)?;
                let band = self.other.band(raster);
                Ok((0.0, Some(Subject { raster, band })))
            }
        }
    }

    pub fn choose_density(&mut self, ui: &mut Ui) {
        let measures = sizes::measures(ui.ctx());
        self.density.show_in(measures.density());
        let hint = match measures {
            Measures::Metric => {
                "Tonnes for each cubic metre, to give the tonnes too. Empty for none"
            }
            Measures::Us => "Tons for each cubic yard, to give the tons too. Empty for none",
        };
        sized_field(ui, "Density:", &mut self.density, "none", hint);
    }

    /// In tonnes for each cubic metre, or what is wrong with what is typed.
    fn density(&self) -> Result<Option<f64>, &'static str> {
        if self.density.is_empty() {
            return Ok(None);
        }
        let density = self.density.metric().filter(|density| *density > 0.0);
        let wrong = "Type the density as a number more than 0, or leave it empty";
        density.map(Some).ok_or(wrong)
    }

    /// What the volumes are to be measured of: with the base and the density as they are chosen, inside `shapes`.
    fn wanted(
        &self,
        subject: Subject,
        rasters: &[Candidate],
        shapes: Shapes,
    ) -> Result<Reported, &'static str> {
        let (level, other) = self.base(subject, rasters)?;
        Ok(Reported {
            source: subject.raster.source.clone(),
            band: subject.band,
            shapes,
            against: self.against,
            level,
            other: other.map(|it| (it.raster.source.clone(), it.band)),
            density: self.density()?,
            name: format!("{}-report.html", subject.about(Kind::Volume).name),
        })
    }

    pub fn show_volume(
        &mut self,
        ui: &mut Ui,
        subject: Subject,
        rasters: &[Candidate],
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        const ALL: [Inside; 4] = [
            Inside::Outline,
            Inside::LayerPolygons,
            Inside::Polygons,
            Inside::Everything,
        ];
        self.choose_base(ui, subject, rasters);
        let mut all = &ALL[..];
        // Without an outline there are no heights along it.
        if let Against::Rim(_) = self.against {
            all = &ALL[..3];
            if self.volume == Inside::Everything {
                self.volume = Inside::Outline;
            }
        }
        let without = self.show_inside(ui, Outlined::Volume, all, around.polygons, actions);
        note_unit(ui, subject);
        self.choose_density(ui);
        let base = self.base(subject, rasters);
        let missing = without
            .or(base.as_ref().err().copied())
            .or(self.density().err());
        if self.start_button(ui, Kind::Volume, missing) {
            let shapes = self.shapes(self.volume, around.map);
            self.measure(ui.ctx(), subject, rasters, shapes);
        }
        self.show_progress(ui, Kind::Volume);
    }

    /// Measures the volumes inside `shapes`, or of everything, as the base and the density are chosen.
    fn measure(
        &mut self,
        context: &egui::Context,
        subject: Subject,
        rasters: &[Candidate],
        shapes: Option<Shapes>,
    ) {
        let (Ok((level, other)), Ok(density)) = (self.base(subject, rasters), self.density())
        else {
            return;
        };
        self.areas.stop();
        let report = shapes.clone();
        let report = report.and_then(|shapes| self.wanted(subject, rasters, shapes).ok());
        let report = report.map(Arc::new);
        let band = subject.band;
        let against = self.against;
        let mut about = subject.about(Kind::Volume);
        about.is_drawn = self.volume == Inside::Outline;
        about.polygons = self.polygons_of(self.volume);
        (about.sources).extend(other.map(|other| other.raster.source.clone()));
        let open = subject.opener();
        let other = other.map(|other| (other.opener(), other.band));
        self.start(context, about, move |progress| {
            let outlines = shapes.map(Shapes::outlines).transpose()?;
            let other = match other {
                Some((open, band)) => Some((open()?, band)),
                None => None,
            };
            let other_raster = other.as_ref().map(|((_, raster), band)| (raster, *band));
            let base = base_of(against, level, other_raster);
            let (_in_use, raster) = open()?;
            let found = raster.volumes(band, outlines.as_ref(), &base, &mut |done| {
                progress.report(done)
            });
            let found = unless_stopped(found)?;
            Ok(found.map(|volumes| Found::Volumes {
                volumes,
                density,
                report,
            }))
        });
    }

    /// The water that is shown, when there is any.
    pub fn water(&self) -> Option<&Arc<Filled>> {
        match &self.found {
            Some((_, Found::Water(filled))) => Some(filled),
            _ => None,
        }
    }

    /// The water being worked out.
    pub fn waiting(&self) -> Option<Waiting<'_>> {
        let running = self.running.as_ref()?;
        (running.about.kind == Kind::Water).then_some(Waiting {
            progress: &running.progress,
            about: None,
            place: self.water_asked,
        })
    }

    /// The tool "Fill with water". The place comes from a click on the map, through `water_place`.
    pub fn show_water(
        &mut self,
        ui: &mut Ui,
        subject: Subject,
        map: Option<&Crs>,
        actions: &mut Vec<Action>,
    ) {
        note(
            ui,
            "Click a hollow on the map. Water from there runs down to its bottom, and fills it until it would run out. It is the water the hollow holds, not a flood: no rain, no flow and no time.",
        );
        note_heights(ui, subject);
        let unit = subject.unit().map(str::to_owned);
        let least_depth = least_depth(ui, &mut self.least_depth, &subject);
        let filled = self.water().cloned();
        let is_of_subject = |filled: &&Arc<Filled>| {
            filled.asked.source == subject.raster.source && filled.asked.band == subject.band
        };
        let mut asked = None;
        if let Some(place) = self.water_place.take() {
            asked = least_depth.map(|least_depth| Asked {
                source: subject.raster.source.clone(),
                band: subject.band,
                place,
                map: map.cloned(),
                least_depth,
                level: None,
            });
        }
        if let Some(filled) = filled.as_ref().filter(is_of_subject) {
            let water = &filled.water;
            // Up to as high again above the spill, and higher when typed.
            let depth = (water.spill.height - water.bottom_height).max(0.0);
            let depth = depth.max(filled.asked.least_depth).max(f64::MIN_POSITIVE);
            let top = water.spill.height.max(water.level) + depth;
            let suffix = unit
                .as_ref()
                .map(|unit| format!(" {unit}"))
                .unwrap_or_default();
            let mut is_chosen = false;
            labelled(ui, "Water at:", |ui, label| {
                let slider = egui::Slider::new(&mut self.water_level, water.bottom_height..=top)
                    .clamping(egui::SliderClamping::Never)
                    .min_decimals(decimals(depth))
                    .suffix(suffix);
                let response = ui.add(slider).labelled_by(label).on_hover_text(
                    "The height of the water. Above the height at which the hollow spills over, it spreads over the ground around as in a bathtub.",
                );
                is_chosen = response.drag_stopped() || response.changed() && !response.dragged();
            });
            let level = self.water_level;
            if is_chosen && level.is_finite() && level != water.level && asked.is_none() {
                asked = Some(Asked {
                    level: Some(level),
                    ..filled.asked.clone()
                });
            }
            ui.horizontal_wrapped(|ui| {
                let zoom = egui::Button::new("Zoom to the water");
                let response = ui.add_enabled(filled.drawn.is_some(), zoom);
                if response.on_hover_text("Shows all of the water").clicked() {
                    actions.push(Action::ZoomToWater);
                }
                let button = egui::Button::new("Make a file");
                let response = ui.add_enabled(filled.drawn.is_some(), button);
                if response
                    .on_hover_text(
                        "Writes the depth of the water into a GeoTIFF file, which becomes a layer",
                    )
                    .clicked()
                {
                    actions.push(Action::WriteDepths(filled.clone()));
                }
            });
        }
        if let Some(asked) = asked {
            self.fill(ui.ctx(), subject, asked);
        }
        self.show_progress(ui, Kind::Water);
    }

    /// Works the water out, while that of before stays until the new one is there.
    fn fill(&mut self, context: &egui::Context, subject: Subject, asked: Asked) {
        if let Some(running) = &self.running {
            running.progress.stop();
        }
        self.water_asked = Some(asked.place);
        let about = subject.about(Kind::Water);
        let open = subject.opener();
        let progress = Progress::default();
        let reported = progress.clone();
        self.problem = None;
        self.running = Some(Running {
            about,
            progress,
            job: Job::start(context, move || {
                let filled = water::fill(asked, open, &reported)?;
                Ok(filled.map(|filled| Found::Water(Arc::new(filled))))
            }),
        });
    }

    /// With all bands, so there is none to choose.
    pub fn show_comparison(&mut self, ui: &mut Ui, first: &Candidate, rasters: &[Candidate]) {
        note(
            ui,
            "Whether two files hold the same, and by how much their values differ.",
        );
        let own = Some(first.layer());
        self.other.choose_layer(ui, "With:", rasters, own);
        let second = self.other.chosen(rasters, own);
        let hint = "How far values may lie apart and still be the same, in their unit";
        field(ui, "Tolerance:", &mut self.tolerance, "0", hint);
        let tolerance = match self.tolerance.trim() {
            "" => Some(0.0),
            text => (text.parse().ok()).filter(|it: &f64| it.is_finite() && *it >= 0.0),
        };
        let missing = match (second, tolerance) {
            (None, _) => Some(NO_OTHER),
            (_, None) => Some("The tolerance is a number, 0 or more"),
            _ => None,
        };
        if self.start_button(ui, Kind::Comparison, missing)
            && let (Some(second), Some(tolerance)) = (second, tolerance)
        {
            let files = [first, second].map(|it| it.source.clone());
            let unit = |raster: &Candidate| raster.info.bands.first()?.unit.clone();
            let about = About {
                kind: Kind::Comparison,
                name: format!("{} and {}", first.name, second.name),
                sources: files.to_vec(),
                names: None,
                own: None,
                unit: unit(first).filter(|_| unit(first) == unit(second)),
                heights: Vec::new(),
                is_drawn: false,
                polygons: None,
            };
            let direction = format!("Differences are {} minus {}.", second.name, first.name);
            self.start(ui.ctx(), about, move |progress| {
                let (_in_use, first) = files[0].file.open()?;
                let (_also_in_use, second) = files[1].file.open()?;
                let found = first.compare(&second, tolerance, &mut |done| progress.report(done));
                Ok(unless_stopped(found)?.map(|it| Found::Comparison(it, direction)))
            });
        }
        self.show_progress(ui, Kind::Comparison);
    }

    /// "Before:", the changes to ignore and the areas, with `after` chosen already. Returns the surveys and the earlier one, once
    /// they are known.
    pub fn show_cut_and_fill<'a, 'b>(
        &mut self,
        ui: &mut Ui,
        after: Subject,
        rasters: &'a [Candidate<'b>],
        around: Around,
        actions: &mut Vec<Action>,
    ) -> Option<(Surveys, Subject<'a, 'b>)> {
        note(
            ui,
            "How much two surveys of the same ground differ: what was lowered is cut, and what was raised is fill.",
        );
        let before = self.choose_other_heights(ui, "Before:", after, rasters);
        self.show_ignored(ui, after);
        const ALL: [Inside; 4] = [
            Inside::Nowhere,
            Inside::LayerPolygons,
            Inside::Polygons,
            Inside::Outline,
        ];
        let without = self.show_inside(ui, Outlined::Change, &ALL, around.polygons, actions);
        note_unit(ui, after);
        let surveys = before
            .ok_or(NO_OTHER)
            .and_then(|before| Ok((self.surveys(after, before)?, before)));
        let missing = surveys.as_ref().err().copied().or(without);
        if self.start_button(ui, Kind::CutAndFill, missing)
            && let Ok((_, before)) = &surveys
        {
            self.measure_change(ui.ctx(), after, *before, around.map);
        }
        self.show_progress(ui, Kind::CutAndFill);
        let (surveys, before) = surveys.ok()?;
        if let Some((
            _,
            Found::CutAndFill {
                shift: Some(_),
                compared,
                ..
            },
        )) = &self.found
            && compared.surveys == surveys
        {
            warning(ui, "The surveys look shifted: see the panel Results.");
        }
        Some((surveys, before))
    }

    /// Areas of cut and fill have been written, and their numbers are shown.
    pub fn areas_written(&mut self, written: AreasWritten) {
        self.problem = None;
        self.found = Some((written.surveys.about(), Found::Areas(Box::new(written))));
    }

    pub fn has_results(&self) -> bool {
        self.found.is_some()
    }

    /// The numbers, in the panel with the results.
    pub fn show_results(&self, ui: &mut Ui, rasters: &[Candidate], actions: &mut Vec<Action>) {
        let Some((about, found)) = &self.found else {
            return;
        };
        let title = match about.kind {
            Kind::Values => about.name.clone(),
            Kind::Zones => format!("Zones of {}", about.name),
            Kind::Volume => format!("Volume of {}", about.name),
            Kind::Comparison => format!("Comparison of {}", about.name),
            Kind::Water => format!("Water in {}", about.name),
            Kind::CutAndFill => match found {
                Found::CutAndFill { compared, .. } => {
                    let (after, before) = &compared.surveys.names;
                    format!("Cut and fill of {after} since {before}")
                }
                Found::Areas(written) => format!(
                    "Areas of cut and fill of {} since {}",
                    written.surveys.names.0, written.surveys.names.1
                ),
                _ => about.name.clone(),
            },
        };
        ui.add(egui::Label::new(egui::RichText::new(title).strong()).truncate());
        match found {
            Found::Values(counted) if counted.values.is_empty() => {
                ui.weak("The band holds no data.");
            }
            Found::Values(counted) => {
                show_counted(ui, counted, &value_names(about.names, rasters));
            }
            Found::Zones(zoned) => {
                let zone_names = value_names(about.names, rasters);
                show_zoned(ui, zoned, &zone_names);
                show_value_areas(ui, zoned, &zone_names, &value_names(about.own, rasters));
            }
            Found::Volumes {
                volumes, density, ..
            } => show_volumes(ui, volumes, about.unit.as_deref(), *density),
            Found::Comparison(found, direction) => {
                show_comparison(ui, found, about.unit.as_deref());
                if !found.is_same() && !found.bands.is_empty() {
                    note(ui, direction);
                }
            }
            Found::CutAndFill {
                totals,
                shift,
                ratio,
                within,
                compared,
            } => {
                let surveys = &compared.surveys;
                show_cut_and_fill(ui, totals, surveys);
                show_change_within(ui, within);
                if let Some(shift) = shift {
                    let text = format!(
                        "The surveys look shifted. {} Slopes then show as cut and fill that is not there: line them up first, with the tool Line up.",
                        describe(&shift_in(sizes::measures(ui.ctx()), shift), false)
                    );
                    warning(ui, &text);
                }
                show_change_button(ui, totals, *ratio, surveys, actions);
            }
            Found::Areas(written) => {
                show_cut_and_fill(ui, &written.areas.totals, &written.surveys);
                show_areas(ui, written, actions);
                show_change_button(
                    ui,
                    &written.areas.totals,
                    written.ratio,
                    &written.surveys,
                    actions,
                );
            }
            Found::Water(filled) => show_water(ui, filled, about.unit.as_deref()),
        }
        for text in &about.heights {
            note(ui, text);
        }
        ui.horizontal_wrapped(|ui| {
            let numbers = match found {
                Found::Areas(_) => "areas",
                _ => about.kind.numbers(),
            };
            if ui.button(format!("Save the {numbers} as CSV")).clicked() {
                actions.extend(self.table());
            }
            if let Found::Volumes {
                report: Some(report),
                ..
            } = found
                && ui.button("Save report").clicked()
            {
                actions.push(Action::SaveReport(report.clone()));
            }
            if let Found::CutAndFill { compared, .. } = found
                && ui.button("Save report").clicked()
            {
                actions.push(Action::SaveReport(compared.clone()));
            }
            if let Found::Zones(zoned) = found
                && zoned.value_table().is_some()
                && ui.button("Save the area of each value as CSV").clicked()
            {
                actions.extend(self.value_table());
            }
            if ui.button("Close the numbers").clicked() {
                actions.push(Action::CloseNumbers);
            }
        });
    }

    /// The report of the piles whose volumes are shown, if they were measured inside outlines.
    #[cfg(test)]
    pub fn report(&self) -> Option<Arc<Reported>> {
        match self.found.as_ref()? {
            (_, Found::Volumes { report, .. }) => report.clone(),
            _ => None,
        }
    }

    /// The area of each value in each zone, to be saved.
    pub fn value_table(&self) -> Option<Action> {
        let (about, Found::Zones(zoned)) = self.found.as_ref()? else {
            return None;
        };
        Some(Action::SaveTable {
            table: Box::new(zoned.value_table()?),
            name: format!("{}-areas-of-values.csv", about.name),
            sources: (about.sources.iter())
                .map(|it| it.file.path().to_owned())
                .collect(),
        })
    }

    /// The numbers, to be saved.
    pub fn table(&self) -> Option<Action> {
        let (about, found) = self.found.as_ref()?;
        let table = match found {
            Found::Values(counted) => counted.table(),
            Found::Zones(zoned) => zoned.table(),
            Found::Volumes { volumes, .. } => volumes.table(),
            Found::Comparison(found, _) => found.table(),
            Found::CutAndFill { totals, within, .. } if within.is_empty() => totals.table(),
            Found::CutAndFill { totals, within, .. } => totals.table_with(within),
            Found::Areas(written) => written.areas.table(),
            Found::Water(filled) => filled.water.table(),
        };
        let numbers = match found {
            Found::Areas(_) => "areas",
            _ => about.kind.numbers(),
        };
        Some(Action::SaveTable {
            table: Box::new(table),
            name: format!("{}-{numbers}.csv", about.name),
            sources: about
                .sources
                .iter()
                .map(|it| it.file.path().to_owned())
                .collect(),
        })
    }
}

/// What the style of a layer calls the values of a band, by the bits of what they stand for.
fn value_names<'a>(
    of: Option<(LayerId, usize)>,
    rasters: &[Candidate<'a>],
) -> HashMap<u64, &'a str> {
    let named = of.and_then(|(layer, band)| {
        let raster = rasters.iter().find(|it| it.layer() == layer)?;
        match &raster.style.colours {
            // A style may be about another band by now.
            Colours::Values(values) if values.band == band => {
                Some((values, conversion(raster.info, band)))
            }
            _ => None,
        }
    });
    let Some((values, (scale, offset))) = named else {
        return HashMap::new();
    };
    (values.values().iter())
        .filter(|value| !value.name.is_empty())
        .map(|value| {
            let shown = value.value() * scale + offset;
            (shown.to_bits(), value.name.as_str())
        })
        .collect()
}

/// Rows below titles. Only those that are seen are made. Tables below each other scroll and fit their columns each on their own.
fn show_table(ui: &mut Ui, titles: &[&str], count: usize, row_of: impl Fn(usize) -> Vec<String>) {
    ui.push_id(titles, |ui| show_rows(ui, titles, count, row_of));
}

fn show_rows(ui: &mut Ui, titles: &[&str], count: usize, row_of: impl Fn(usize) -> Vec<String>) {
    let height = ui.spacing().interact_size.y;
    egui::ScrollArea::both()
        .id_salt("summed up")
        .max_height(height * 16.0)
        .auto_shrink([false, true])
        .show_rows_following(ui, height, count + 1, |ui, rows| {
            let grid = egui::Grid::new("sums").num_columns(titles.len());
            grid.striped(true)
                .min_row_height(height)
                .start_row(rows.start)
                .show(ui, |ui| {
                    for row in rows {
                        match row.checked_sub(1) {
                            None => {
                                for title in titles {
                                    ui.strong(*title);
                                }
                            }
                            Some(row) => {
                                for text in row_of(row) {
                                    ui.label(text);
                                }
                            }
                        }
                        ui.end_row();
                    }
                });
        });
}

/// What is known about one thing, below each other.
fn show_list(ui: &mut Ui, rows: &[(&str, String)]) {
    let grid = egui::Grid::new("sum").num_columns(2).striped(true);
    grid.show(ui, |ui| {
        for (label, value) in rows {
            ui.label(*label);
            ui.label(value);
            ui.end_row();
        }
    });
}

/// Warns when a layer looks like a picture and not like heights, and says so when the heights count in feet though the file does
/// not say it.
pub fn note_heights(ui: &mut Ui, subject: Subject) {
    let bands = &subject.raster.info.bands;
    let shown = (bands.iter()).filter(|band| band.role.as_deref() != Some("Alpha"));
    let count = shown.count();
    if count >= BANDS_OF_PICTURE {
        warning(
            ui,
            &format!(
                "This layer has {count} bands, as a photo or a multispectral image has, so its values are probably no heights. What is worked out from them then says nothing about the ground. Choose a surface or terrain model (DSM or DTM)."
            ),
        );
    }
    if let Some(text) = subject.about_heights() {
        note(ui, &text);
    }
}

/// The same, and when they count as metres.
fn note_unit(ui: &mut Ui, subject: Subject) {
    note_heights(ui, subject);
    if subject.unit().is_none() && subject.raster.info.crs.is_some() {
        note(
            ui,
            "The file does not say what its heights are measured in. They count as metres.",
        );
    }
}

/// The column that names the polygons, where they have any.
fn choose_names(ui: &mut Ui, names: &mut Option<String>, columns: &[String]) {
    if columns.is_empty() {
        return;
    }
    let numbers = "Their numbers";
    let chosen = names.clone();
    choice(ui, "Names:", chosen.as_deref().unwrap_or(numbers), |ui| {
        ui.selectable_value(names, None, numbers);
        for column in columns {
            ui.selectable_value(names, Some(column.clone()), column);
        }
    });
}

/// More digits than these say nothing about a mean.
fn mean_text(value: f64) -> String {
    number_text(format!("{value:.6e}").parse().unwrap_or(value))
}

fn with_name(value: f64, names: &HashMap<u64, &str>) -> String {
    let text = number_text(value);
    match names.get(&value.to_bits()) {
        Some(name) => format!("{text}: {name}"),
        None => text,
    }
}

fn area(measures: Measures, value: f64, in_metres: bool) -> String {
    area_text(measures, Some(Measure { value, in_metres }))
}

fn show_counted(ui: &mut Ui, counted: &Counted, names: &HashMap<u64, &str>) {
    let measures = sizes::measures(ui.ctx());
    let all: u64 = counted.values.iter().map(|value| value.pixels).sum();
    let titles = ["Value", "Pixels", "Share", "Area"];
    show_table(ui, &titles, counted.values.len(), |row| {
        let value = &counted.values[row];
        vec![
            with_name(value.value, names),
            value.pixels.to_string(),
            format!("{:.2} %", value.pixels as f64 / all as f64 * 100.0),
            area(measures, value.area, counted.in_metres),
        ]
    });
}

fn show_zoned(ui: &mut Ui, zoned: &Zoned, names: &HashMap<u64, &str>) {
    let measures = sizes::measures(ui.ctx());
    if let [zone] = &zoned.zones[..] {
        let mut rows = vec![
            ("Pixels", zone.pixels.to_string()),
            ("Area", area(measures, zone.area, zoned.in_metres)),
        ];
        if zone.area_without_data > 0.0 {
            let without = area(measures, zone.area_without_data, zoned.in_metres);
            rows.push(("Without data", without));
        }
        if let Some(values) = &zone.values {
            rows.extend([
                ("Mean", mean_text(values.mean)),
                ("Lowest", number_text(values.lowest)),
                ("Highest", number_text(values.highest)),
                ("Standard deviation", mean_text(values.standard_deviation)),
                ("Sum", number_text(zone.sum)),
            ]);
        }
        if let Some(value) = zone.most_common {
            rows.push(("Most common", number_text(value)));
        }
        return show_list(ui, &rows);
    }
    let titles = ["Zone", "Pixels", "Area", "Mean", "Lowest", "Highest"];
    show_table(ui, &titles, zoned.zones.len(), |row| {
        let zone = &zoned.zones[row];
        let value = |pick: fn(&Values) -> f64, text: fn(f64) -> String| {
            let value = zone.values.as_ref().map(pick);
            value.map_or_else(|| "no data".into(), text)
        };
        vec![
            match &zone.name {
                ZoneName::Text(name) => name.clone(),
                ZoneName::Value(value) => with_name(*value, names),
            },
            zone.pixels.to_string(),
            area(measures, zone.area, zoned.in_metres),
            value(|values| values.mean, mean_text),
            value(|values| values.lowest, number_text),
            value(|values| values.highest, number_text),
        ]
    });
}

/// Below the zones, how much of each zone each value covers, when the band holds whole numbers, such as classes.
fn show_value_areas(
    ui: &mut Ui,
    zoned: &Zoned,
    zone_names: &HashMap<u64, &str>,
    names: &HashMap<u64, &str>,
) {
    let rows: Vec<(&geotiffy_core::Zone, &ValueArea)> = (zoned.zones.iter())
        .flat_map(|zone| (zone.value_areas.iter().flatten()).map(move |it| (zone, it)))
        .collect();
    if rows.is_empty() {
        return;
    }
    let measures = sizes::measures(ui.ctx());
    ui.add_space(4.0);
    ui.strong("Area of each value");
    let titles = ["Zone", "Value", "Area", "Share"];
    show_table(ui, &titles, rows.len(), |row| {
        let (zone, found) = rows[row];
        let share = zone.percent(found.area);
        vec![
            match &zone.name {
                ZoneName::Text(name) => name.clone(),
                ZoneName::Value(value) => with_name(*value, zone_names),
            },
            with_name(found.value, names),
            area(measures, found.area, zoned.in_metres),
            format!("{share:.2} %"),
        ]
    });
}

fn show_comparison(ui: &mut Ui, found: &Comparison, unit: Option<&str>) {
    match found.is_same() {
        true => ui.label("They are the same."),
        false => ui.label("They differ."),
    };
    let unlike = [
        (found.same_size, "Their sizes differ."),
        (found.same_place, "They lie in other places."),
        (found.same_crs, "Their coordinate systems differ."),
        (found.same_number_of_bands, "Their numbers of bands differ."),
    ];
    for (_, text) in unlike.iter().filter(|(is_same, _)| !is_same) {
        note(ui, text);
    }
    if let Some(obstacle) = &found.obstacle {
        warning(ui, &format!("Their values cannot be compared: {obstacle}"));
    }
    if found.is_resampled {
        note(
            ui,
            "Compared where both lie, on the finer pixels of the two.",
        );
    }
    let differ = Differences::new(sizes::measures(ui.ctx()), unit, false);
    let mean = |value: Option<f64>| {
        value.map_or_else(|| "no data".into(), |value| mean_text(differ.of(value)))
    };
    match &found.bands[..] {
        [] => {}
        [band] => {
            let share = band.different as f64 / band.pixels.max(1) as f64 * 100.0;
            let mut rows = vec![
                ("Pixels in both", band.pixels.to_string()),
                ("Different", format!("{} ({share:.2} %)", band.different)),
                ("Only in the first", band.only_first.to_string()),
                ("Only in the second", band.only_second.to_string()),
            ];
            let differences = band.differences.as_ref();
            if let Some((differences, largest)) = differences.and_then(|it| Some((it, it.largest?)))
            {
                let with_unit = |value: f64| differ.shown.after(&mean_text(differ.of(value)));
                rows.extend([
                    ("Mean difference", with_unit(differences.mean)),
                    ("Root mean square", with_unit(differences.root_mean_square)),
                    ("Largest difference", with_unit(largest.difference)),
                    (
                        "It is at",
                        match largest.place {
                            Some((x, y)) => format!("{}, {}", number_text(x), number_text(y)),
                            None => format!("column {}, row {}", largest.column, largest.row),
                        },
                    ),
                ]);
            }
            show_list(ui, &rows);
        }
        bands => {
            let titles = [
                "Band",
                "Different",
                "Only first",
                "Only second",
                "Mean",
                "Largest",
            ];
            show_table(ui, &titles, bands.len(), |row| {
                let band = &bands[row];
                let differences = band.differences.as_ref();
                let largest = differences.map(|it| it.largest.map_or(0.0, |it| it.difference));
                vec![
                    (row + 1).to_string(),
                    band.different.to_string(),
                    band.only_first.to_string(),
                    band.only_second.to_string(),
                    mean(differences.map(|it| it.mean)),
                    mean(largest),
                ]
            });
        }
    }
}

fn show_water(ui: &mut Ui, filled: &Filled, unit: Option<&str>) {
    let water = &filled.water;
    let measures = sizes::measures(ui.ctx());
    let differences = Differences::new(measures, unit, water.in_metres);
    // As fine as the water is deep, or a shallow hollow would have the same height at its bottom as at its spill.
    let places = decimals(water.spill.height - water.bottom_height);
    let depth =
        |value: f64| (differences.shown).after(&format!("{:.places$}", differences.of(value)));
    // Heights are those of the file.
    let unit = unit.map(|unit| format!(" {unit}")).unwrap_or_default();
    let height = |value: f64| format!("{value:.places$}{unit}");
    let way = match water.spill.outlet {
        Outlet::Pass => "over a pass",
        Outlet::Edge => "off the edge of the layer",
        Outlet::NoData => "into ground without data",
    };
    let mut rows = vec![
        ("Water at", height(water.level)),
        (
            "Spills over at",
            format!("{}, {way}", height(water.spill.height)),
        ),
        ("Area", area(measures, water.area, water.in_metres)),
        (
            "Volume",
            volume_text(measures, water.volume, water.in_metres),
        ),
        ("Deepest", depth(water.deepest)),
    ];
    if let Some(mean) = water.mean_depth() {
        rows.push(("Mean depth", depth(mean)));
    }
    rows.push(("Bottom", height(water.bottom_height)));
    rows.push(("Ground at the place", height(water.clicked)));
    show_list(ui, &rows);
    if !water.holds_water {
        warning(
            ui,
            "Water from the place runs on: no hollow holds it there as deep as asked. What is shown is what it fills on its way.",
        );
    }
    if water.level > water.spill.height {
        note(
            ui,
            "The water stands above the height at which the hollow spills over: real water would run out there.",
        );
    }
    if water.reduction > 1 {
        note(
            ui,
            &format!(
                "The water reaches so much ground that it is worked out on cells of {0} x {0} pixels.",
                water.reduction
            ),
        );
    }
    note(
        ui,
        "The water that the hollow holds, not a flood: no rain, no flow and no time.",
    );
}

fn show_volumes(ui: &mut Ui, found: &Volumes, unit: Option<&str>, typed: Option<f64>) {
    let measures = sizes::measures(ui.ctx());
    let cubic = |volume: f64| volume_text(measures, volume, found.in_metres);
    let density = typed.filter(|_| found.in_metres);
    let tonnes = |volume: f64| density.map(|density| weight_text(measures, volume * density));
    if let [volume] = &found.volumes[..] {
        let mut rows = vec![
            ("Above the base", cubic(volume.above)),
            ("Below the base", cubic(volume.below)),
            ("Net", cubic(volume.net())),
        ];
        let in_weight = match measures {
            Measures::Metric => ["Above, in tonnes", "Below, in tonnes", "Net, in tonnes"],
            Measures::Us => ["Above, in tons", "Below, in tons", "Net, in tons"],
        };
        let weighed = [
            (in_weight[0], tonnes(volume.above)),
            (in_weight[1], tonnes(volume.below)),
            (in_weight[2], tonnes(volume.net())),
        ];
        rows.extend(
            weighed
                .into_iter()
                .filter_map(|(label, it)| Some((label, it?))),
        );
        rows.push(("Area", area(measures, volume.area, found.in_metres)));
        if volume.area_without_data > 0.0 {
            let without = area(measures, volume.area_without_data, found.in_metres);
            rows.push(("Without data", without));
        }
        if let Some((low, high)) = volume.base {
            let unit = unit.map(|unit| format!(" {unit}")).unwrap_or_default();
            let base = match low == high {
                true => format!("{low:.2}{unit}"),
                false => format!("{low:.2} to {high:.2}{unit}"),
            };
            rows.push(("Base", base));
        }
        show_list(ui, &rows);
    } else {
        let weight = format!("Above, {}", measures.weight().name);
        let mut titles = vec!["Outline", "Above", "Below", "Net"];
        if density.is_some() {
            titles.push(&weight);
        }
        titles.push("Area");
        show_table(ui, &titles, found.volumes.len(), |row| {
            let volume = &found.volumes[row];
            let mut cells = vec![
                volume.name.clone().unwrap_or_default(),
                cubic(volume.above),
                cubic(volume.below),
                cubic(volume.net()),
            ];
            cells.extend(tonnes(volume.above));
            cells.push(area(measures, volume.area, found.in_metres));
            cells
        });
    }
    if typed.is_some() && !found.in_metres {
        warning(
            ui,
            "The layer does not say how large it is on the ground, so there are no weights.",
        );
    }
    warn_of_gaps(ui, found);
}

/// Says so when a base is uncertain, since parts of an outline have no heights.
fn warn_of_gaps(ui: &mut Ui, found: &Volumes) {
    // Less than half a percent does not matter.
    let has_gaps = |volume: &&Volume| volume.rim_with_data.is_some_and(|share| share < 0.995);
    let gaps: Vec<&Volume> = found.volumes.iter().filter(has_gaps).collect();
    match (&gaps[..], found.volumes.len()) {
        ([], _) => {}
        ([volume], 1) => {
            let share = (volume.rim_with_data.unwrap_or_default() * 100.0).floor();
            let text =
                format!("Only {share} % of the outline has heights, so the base is uncertain.");
            warning(ui, &text);
        }
        (some, all) => {
            let count = some.len();
            let text = format!(
                "Parts of {count} of the {all} outlines have no heights, so their bases are uncertain."
            );
            warning(ui, &text);
        }
    }
}

/// The totals of a change.
fn show_cut_and_fill(ui: &mut Ui, found: &CutAndFill, surveys: &Surveys) {
    let measures = sizes::measures(ui.ctx());
    let cubic = |volume: f64| volume_text(measures, volume, found.in_metres);
    let differences = Differences::new(measures, surveys.unit.as_deref(), found.in_metres);
    let height = |value: f64| differences.text(value, 3);
    let mut rows = vec![
        ("Cut", cubic(found.cut)),
        ("Fill", cubic(found.fill)),
        ("Net", cubic(found.net())),
        (
            "Area of cut",
            area(measures, found.cut_area, found.in_metres),
        ),
        (
            "Area of fill",
            area(measures, found.fill_area, found.in_metres),
        ),
    ];
    if let Some(largest) = found.largest_cut {
        rows.push(("Deepest cut", height(largest)));
    }
    if let Some(largest) = found.largest_fill {
        rows.push(("Highest fill", height(largest)));
    }
    let ignored = area(measures, found.ignored_area, found.in_metres);
    let smaller = format!("Smaller than {}", height(surveys.ignore_below));
    match surveys.ignore_below > 0.0 {
        true => {
            let left_out = format!(
                "{ignored}, with {} of cut and {} of fill",
                cubic(found.ignored_cut),
                cubic(found.ignored_fill)
            );
            rows.push((&smaller, left_out));
        }
        false => rows.push(("Not changed", ignored)),
    }
    if found.area_without_data > 0.0 {
        rows.push((
            "Without data",
            area(measures, found.area_without_data, found.in_metres),
        ));
    }
    show_list(ui, &rows);
    if found.largest_cut.is_none() && found.largest_fill.is_none() {
        note(ui, "Nothing changed by as much as is not ignored.");
    }
}

/// The change inside each area.
fn show_change_within(ui: &mut Ui, within: &[(String, CutAndFill)]) {
    if within.is_empty() {
        return;
    }
    let measures = sizes::measures(ui.ctx());
    show_table(ui, &["Area", "Cut", "Fill", "Net"], within.len(), |row| {
        let (name, change) = &within[row];
        let volumes = [change.cut, change.fill, change.net()];
        let volumes = volumes.map(|it| volume_text(measures, it, change.in_metres));
        std::iter::once(name.clone()).chain(volumes).collect()
    });
}

/// The button that adds the change to the map, as a layer that is worked out while it is drawn.
fn show_change_button(
    ui: &mut Ui,
    found: &CutAndFill,
    ratio: f64,
    surveys: &Surveys,
    actions: &mut Vec<Action>,
) {
    let largest = found
        .largest_cut
        .unwrap_or(0.0)
        .max(found.largest_fill.unwrap_or(0.0));
    let button = egui::Button::new("Show the change on the map");
    let hint = "Adds a layer of the later heights less the earlier ones: cut in red, fill in blue, and the changes that are ignored see-through. No file is written";
    let clicked = ui
        .add_enabled(largest > 0.0, button)
        .on_hover_text(hint)
        .clicked();
    if clicked {
        match surveys.live(ratio) {
            Ok(live) => {
                let name = format!("Change since {}", surveys.names.1);
                let look = Box::new(change_look(largest));
                actions.push(Action::AddLive(Box::new(live), name, Some(look)));
            }
            Err(problem) => warning(ui, &format!("The change cannot be shown: {problem}")),
        }
    }
}

/// The numbered areas, each of which the map goes to when its number is clicked.
fn show_areas(ui: &mut Ui, written: &AreasWritten, actions: &mut Vec<Action>) {
    let found = &written.areas;
    let in_metres = found.totals.in_metres;
    let measures = sizes::measures(ui.ctx());
    let unit = written.surveys.unit.as_deref();
    let differences = Differences::new(measures, unit, in_metres);
    let count = match found.areas.len() {
        1 => "1 area".to_owned(),
        count => format!("{count} areas"),
    };
    note(
        ui,
        &format!(
            "{count} in {}. Click a number to go there.",
            written.file.display()
        ),
    );
    if found.left_out > 0 {
        let text = format!(
            "{} smaller ones are not numbered: {} of cut and {} of fill.",
            found.left_out,
            volume_text(measures, found.left_out_cut, in_metres),
            volume_text(measures, found.left_out_fill, in_metres)
        );
        note(ui, &text);
    }
    let titles = ["Number", "Change", "Area", "Volume", "Largest"];
    let height = ui.spacing().interact_size.y;
    let list = ui.scope_id().with("rows of areas");
    egui::ScrollArea::both()
        .id_salt("changed areas")
        .max_height(height * 16.0)
        .auto_shrink([false, true])
        .show_rows_following(ui, height, found.areas.len() + 1, |ui, rows| {
            let grid = egui::Grid::new("areas").num_columns(titles.len());
            grid.striped(true)
                .min_row_height(height)
                .start_row(rows.start)
                .show(ui, |ui| {
                    for row in rows {
                        let Some(changed) = row.checked_sub(1).and_then(|row| found.areas.get(row))
                        else {
                            for title in titles {
                                ui.strong(title);
                            }
                            ui.end_row();
                            continue;
                        };
                        let number =
                            in_row(ui, list, row, |ui| ui.link(changed.number.to_string()));
                        if number.on_hover_text("Shows this area on the map").clicked() {
                            actions.push(Action::ShowPlace(changed.bounds, written.crs.clone()));
                        }
                        ui.label(if changed.is_cut { "cut" } else { "fill" });
                        ui.label(area(measures, changed.area, in_metres));
                        ui.label(volume_text(measures, changed.volume, in_metres));
                        ui.label(differences.text(changed.largest, 3));
                        ui.end_row();
                    }
                });
        });
}
