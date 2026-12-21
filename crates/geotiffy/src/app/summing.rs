//! The tools that sum up the values of a layer: counted values, zones, volumes and comparisons. They read every pixel, so they work on
//! their own until they are done or stopped. Their numbers are in the panel with the results.

use std::collections::HashMap;
use std::path::Path;

use eframe::egui::{self, Ui};
use geotiffy_core::{
    Base, Colours, Comparison, Counted, Crs, LayerId, Measure, Outlines, Raster, Rim, Shape,
    Values, Volume, Volumes, ZoneName, Zoned, Zones,
};

use super::files::InUse;
use super::jobs::{Job, Progress};
use super::layers::{Action, PolygonsFor, note, warning};
use super::making::{Around, field};
use super::measuring::{Kind as Drawing, Measuring, area_text};
use super::polygon_choice::{PolygonChoice, PolygonLayer, Polygons};
use super::sources::{Candidate, Pick, Source, conversion};
use super::status::number_text;
use super::styling::{band_name, choice};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Values,
    Zones,
    Volume,
    Comparison,
}

impl Kind {
    fn button(self) -> &'static str {
        match self {
            Kind::Values => "Count",
            Kind::Zones => "Sum up",
            Kind::Volume => "Measure",
            Kind::Comparison => "Compare them",
        }
    }

    fn doing(self) -> &'static str {
        match self {
            Kind::Values => "Counting the values of",
            Kind::Zones => "Summing up the zones of",
            Kind::Volume => "Measuring the volume of",
            Kind::Comparison => "Comparing",
        }
    }

    /// What it finds.
    fn numbers(self) -> &'static str {
        match self {
            Kind::Values => "values",
            Kind::Zones => "zones",
            Kind::Volume => "volume",
            Kind::Comparison => "comparison",
        }
    }

    fn problem(self) -> &'static str {
        match self {
            Kind::Values => "It cannot be counted",
            Kind::Zones => "The zones cannot be summed up",
            Kind::Volume => "The volume cannot be measured",
            Kind::Comparison => "They cannot be compared",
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
            Inside::Outline => "A drawn outline",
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

enum Found {
    Values(Counted),
    Zones(Zoned),
    Volumes(Volumes),
    /// With what its differences are.
    Comparison(Comparison, String),
}

/// What the numbers are about.
struct About {
    kind: Kind,
    name: String,
    /// The numbers are gone when one of these changes.
    sources: Vec<Source>,
    /// The layer and the band whose style may name the values.
    names: Option<(LayerId, usize)>,
    unit: Option<String>,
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
    against: Against,
    level: String,
    /// How far values may lie apart and still be the same.
    tolerance: String,
    /// The layer with the zones, or the one to compare with.
    other: Pick,
    polygons: PolygonChoice,
    /// The column with the names of the polygons.
    names: Option<String>,
    /// The outline.
    pub drawing: Option<Measuring>,
    running: Option<Running>,
    found: Option<(About, Found)>,
    problem: Option<(Kind, String)>,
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
            unit: self.unit().map(str::to_owned),
            is_drawn: false,
            polygons: None,
        }
    }

    fn unit(&self) -> Option<&str> {
        let band = self.raster.info.bands.get(self.band - 1);
        band.and_then(|band| band.unit.as_deref())
    }

    fn opener(&self) -> impl FnOnce() -> Result<(InUse, Raster), String> + Send + use<> {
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
            against: Against::Rim(Rim::Plane),
            level: String::new(),
            tolerance: String::new(),
            other: Pick::default(),
            polygons: PolygonChoice::default(),
            names: None,
            drawing: None,
            running: None,
            found: None,
            problem: None,
        }
    }

    /// Whether what is summed up lies inside a drawn outline.
    pub fn takes_outline(&self, kind: Kind) -> bool {
        match kind {
            Kind::Values | Kind::Comparison => false,
            Kind::Zones => self.zones == Inside::Outline,
            Kind::Volume => self.volume == Inside::Outline,
        }
    }

    /// Whether the ground that did not change lies inside a drawn outline.
    pub fn takes_unchanged_outline(&self) -> bool {
        self.unchanged == Inside::Outline
    }

    pub fn draw(&mut self) {
        // The numbers would seem to be about the new outline.
        self.found.take_if(|(about, _)| about.is_drawn);
        self.drawing = Some(Measuring::new(Drawing::Area));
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
            Some(Some(Ok(Some(found)))) => self.found = Some((running.about, found)),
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
                let is_named = !matches!(outlined, Outlined::Unchanged);
                if is_named && !polygons.columns.is_empty() {
                    let numbers = "Their numbers";
                    let chosen = self.names.clone();
                    choice(ui, "Names:", chosen.as_deref().unwrap_or(numbers), |ui| {
                        ui.selectable_value(&mut self.names, None, numbers);
                        for column in &polygons.columns {
                            ui.selectable_value(&mut self.names, Some(column.clone()), column);
                        }
                    });
                }
                None
            }
            Inside::Outline => match &self.drawing {
                Some(drawing) if drawing.is_finished() => {
                    if ui.button("Draw again").clicked() {
                        actions.push(Action::Draw);
                    }
                    if drawing.crosses_itself() {
                        warning(ui, "The outline crosses itself.");
                    }
                    match drawing.shape() {
                        Some(_) => None,
                        None => Some("An outline takes three corners or more"),
                    }
                }
                Some(_) => {
                    Some("Click around it on the map, and double-click or press Enter to finish.")
                }
                None => {
                    if ui.button("Draw an outline").clicked() || before != inside {
                        actions.push(Action::Draw);
                    }
                    Some("Draw an outline on the map first")
                }
            },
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
            Inside::Outline => match self.drawing.as_ref()?.shape()? {
                Shape::Polygons(polygons) => {
                    let polygon = polygons.into_iter().next()?;
                    Some(Shapes::Drawn(Outlines::one(polygon, map.cloned())))
                }
                Shape::Area(_) => None,
            },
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
        let other = self.choose_other(ui, "Line up with:", subject, rasters);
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
        let other = other.ok_or("There is no other layer")?;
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

    /// The band of another layer, for zones or as a base.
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
                None => missing = Some("There is no other layer"),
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
        choice(ui, "Base:", self.against.name(), |ui| {
            for against in Against::ALL {
                ui.selectable_value(&mut self.against, against, against.name());
            }
        });
        note(ui, self.against.about());
        let mut missing = None;
        let mut level = 0.0;
        let mut other = None;
        // Without an outline there are no heights along it.
        let mut all = &ALL[..];
        match self.against {
            Against::Rim(_) => {
                all = &ALL[..3];
                if self.volume == Inside::Everything {
                    self.volume = Inside::Outline;
                }
            }
            Against::Level => {
                let unit = subject.unit().map(|unit| format!(", in {unit}"));
                let hint = format!("As the heights of the layer{}", unit.unwrap_or_default());
                field(ui, "Height:", &mut self.level, "", &hint);
                let typed = self.level.trim().parse().ok();
                match typed.filter(|level: &f64| level.is_finite()) {
                    Some(typed) => level = typed,
                    None => missing = Some("Type the height of the base"),
                }
            }
            Against::Layer => {
                other = self.choose_other(ui, "Base layer:", subject, rasters);
                if other.is_none() {
                    missing = Some("There is no other layer");
                }
            }
        }
        let without = self.show_inside(ui, Outlined::Volume, all, around.polygons, actions);
        if subject.unit().is_none() && subject.raster.info.crs.is_some() {
            note(
                ui,
                "The file does not say what its heights are measured in. They count as metres.",
            );
        }
        if self.start_button(ui, Kind::Volume, without.or(missing)) {
            let shapes = self.shapes(self.volume, around.map);
            let band = subject.band;
            let mut about = subject.about(Kind::Volume);
            about.is_drawn = self.volume == Inside::Outline;
            about.polygons = self.polygons_of(self.volume);
            let other_source = other.map(|it| it.raster.source.clone());
            about.sources.extend(other_source);
            let (open, against) = (subject.opener(), self.against);
            let other = other.map(|other| (other.opener(), other.band));
            self.start(ui.ctx(), about, move |progress| {
                let outlines = shapes.map(Shapes::outlines).transpose()?;
                let (_in_use, other) = match other {
                    Some((open, band)) => {
                        let (in_use, raster) = open()?;
                        (Some(in_use), Some((raster, band)))
                    }
                    None => (None, None),
                };
                let base = match (against, &other) {
                    (Against::Rim(rim), _) => Base::Rim(rim),
                    (_, Some((raster, band))) => Base::Raster {
                        raster,
                        band: *band,
                    },
                    _ => Base::Level(level),
                };
                let (_in_use, raster) = open()?;
                let found = raster.volumes(band, outlines.as_ref(), &base, &mut |done| {
                    progress.report(done)
                });
                Ok(unless_stopped(found)?.map(Found::Volumes))
            });
        }
        self.show_progress(ui, Kind::Volume);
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
            (None, _) => Some("There is no other layer"),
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
                unit: unit(first).filter(|_| unit(first) == unit(second)),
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
        };
        ui.add(egui::Label::new(egui::RichText::new(title).strong()).truncate());
        match found {
            Found::Values(counted) if counted.values.is_empty() => {
                ui.weak("The band holds no data.");
            }
            Found::Values(counted) => {
                show_counted(ui, counted, &value_names(about.names, rasters));
            }
            Found::Zones(zoned) => show_zoned(ui, zoned, &value_names(about.names, rasters)),
            Found::Volumes(volumes) => show_volumes(ui, volumes, about.unit.as_deref()),
            Found::Comparison(found, direction) => {
                show_comparison(ui, found, about.unit.as_deref());
                if !found.is_same() && !found.bands.is_empty() {
                    note(ui, direction);
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            let text = format!("Save the {} as CSV", about.kind.numbers());
            if ui.button(text).clicked() {
                actions.extend(self.table());
            }
            if ui.button("Close the numbers").clicked() {
                actions.push(Action::CloseNumbers);
            }
        });
    }

    /// The numbers, to be saved.
    pub fn table(&self) -> Option<Action> {
        let (about, found) = self.found.as_ref()?;
        let table = match found {
            Found::Values(counted) => counted.table(),
            Found::Zones(zoned) => zoned.table(),
            Found::Volumes(volumes) => volumes.table(),
            Found::Comparison(found, _) => found.table(),
        };
        Some(Action::SaveTable {
            table: Box::new(table),
            name: format!("{}-{}.csv", about.name, about.kind.numbers()),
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

/// Rows below titles. Only those that are seen are made.
fn show_table(ui: &mut Ui, titles: &[&str], count: usize, row_of: impl Fn(usize) -> Vec<String>) {
    let height = ui.spacing().interact_size.y;
    egui::ScrollArea::both()
        .id_salt("summed up")
        .max_height(height * 16.0)
        .auto_shrink([false, true])
        .show_rows(ui, height, count + 1, |ui, rows| {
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

fn area(value: f64, in_metres: bool) -> String {
    area_text(Some(Measure { value, in_metres }))
}

fn show_counted(ui: &mut Ui, counted: &Counted, names: &HashMap<u64, &str>) {
    let all: u64 = counted.values.iter().map(|value| value.pixels).sum();
    let titles = ["Value", "Pixels", "Share", "Area"];
    show_table(ui, &titles, counted.values.len(), |row| {
        let value = &counted.values[row];
        vec![
            with_name(value.value, names),
            value.pixels.to_string(),
            format!("{:.2} %", value.pixels as f64 / all as f64 * 100.0),
            area(value.area, counted.in_metres),
        ]
    });
}

fn show_zoned(ui: &mut Ui, zoned: &Zoned, names: &HashMap<u64, &str>) {
    if let [zone] = &zoned.zones[..] {
        let mut rows = vec![
            ("Pixels", zone.pixels.to_string()),
            ("Area", area(zone.area, zoned.in_metres)),
        ];
        if zone.area_without_data > 0.0 {
            let without = area(zone.area_without_data, zoned.in_metres);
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
            area(zone.area, zoned.in_metres),
            value(|values| values.mean, mean_text),
            value(|values| values.lowest, number_text),
            value(|values| values.highest, number_text),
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
    let mean = |value: Option<f64>| value.map_or_else(|| "no data".into(), mean_text);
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
                let unit = unit.map(|unit| format!(" {unit}")).unwrap_or_default();
                let with_unit = |value: f64| format!("{}{unit}", mean_text(value));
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

/// In cubic metres, or in cubic units of a file that does not say enough for that.
pub fn volume_text(volume: f64, in_metres: bool) -> String {
    // Nobody knows a large one to the litre.
    let decimals = if volume.abs() < 1e5 { 2 } else { 0 };
    match in_metres {
        true => format!("{volume:.decimals$} m³"),
        false => format!("{volume:.decimals$} cubic units"),
    }
}

fn show_volumes(ui: &mut Ui, found: &Volumes, unit: Option<&str>) {
    let cubic = |volume: f64| volume_text(volume, found.in_metres);
    if let [volume] = &found.volumes[..] {
        let mut rows = vec![
            ("Above the base", cubic(volume.above)),
            ("Below the base", cubic(volume.below)),
            ("Net", cubic(volume.net())),
            ("Area", area(volume.area, found.in_metres)),
        ];
        if volume.area_without_data > 0.0 {
            let without = area(volume.area_without_data, found.in_metres);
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
        let titles = ["Outline", "Above", "Below", "Net", "Area"];
        show_table(ui, &titles, found.volumes.len(), |row| {
            let volume = &found.volumes[row];
            vec![
                volume.name.clone().unwrap_or_default(),
                cubic(volume.above),
                cubic(volume.below),
                cubic(volume.net()),
                area(volume.area, found.in_metres),
            ]
        });
    }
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
