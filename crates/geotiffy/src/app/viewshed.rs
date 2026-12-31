//! The tool "Viewshed": what an eye above the ground sees. While the tool is open, what is seen follows the pointer over the
//! map, worked out on cells as large as the pixels that the map shows; a click fixes the eye there and works it out at full
//! detail. It is drawn over the map, and over the ground in 3D.

use std::sync::Arc;

use eframe::egui::{self, Color32, Ui};
use geotiffy_core::{
    Corner3d, Crs, EYE_HEIGHT, LayerId, PlacedRaster, PointShape, Ramp, Raster, Seeing, SeenGrid,
    Shapes3d, Sighting, Viewshed,
};

use super::files::InUse;
use super::jobs::{Job, Progress};
use super::layers::{Action, note, warning};
use super::making::length_drag;
use super::overlay::{Grid, Overlay};
use super::sizes::{self, area_text, metres_of};
use super::sources::Source;
use super::styling::choice;
use super::summing::{Subject, note_heights};
use super::waiting::Waiting;

/// The most cells of the picture over the map along a side, and of the surface in 3D.
const PICTURE: usize = 1024;
const SURFACE: usize = 256;
/// How much the picture hides of what lies below it: on the map, and in 3D.
const ON_MAP: u8 = 160;
const IN_3D: u8 = 200;
/// How far above the ground the surface in 3D lies, as a share of the span of the heights, so that the ground does not show
/// through it.
const ABOVE: f64 = 0.002;

/// What is shown of what the eye sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Show {
    #[default]
    Seen,
    HeightNeeded,
}

impl Show {
    const ALL: [Show; 2] = [Show::Seen, Show::HeightNeeded];

    fn name(self) -> &'static str {
        match self {
            Show::Seen => "Seen and unseen",
            Show::HeightNeeded => "How high a thing must be to be seen",
        }
    }

    fn sighting(self) -> Sighting {
        match self {
            Show::Seen => Sighting::Seen,
            Show::HeightNeeded => Sighting::HeightNeeded,
        }
    }
}

/// What the eye sees is worked out from.
#[derive(Clone, PartialEq)]
pub struct Asked {
    pub source: Source,
    pub band: usize,
    /// Of the eye, on the map.
    pub place: (f64, f64),
    pub map: Option<Crs>,
    pub seeing: Seeing,
    /// How much of the map one pixel of the window shows, while it follows the pointer: its cells are that large. `None` at
    /// full detail.
    pub scale: Option<f64>,
}

/// What an eye sees, and what is drawn of it.
pub struct Looked {
    pub viewshed: Viewshed,
    pub asked: Asked,
    /// For each way of showing it.
    seen: Drawn,
    needed: Drawn,
}

impl Looked {
    pub fn drawn(&self, show: Show) -> &Drawn {
        match show {
            Show::Seen => &self.seen,
            Show::HeightNeeded => &self.needed,
        }
    }

    /// Whether it is at full detail, from a place clicked.
    pub fn is_fixed(&self) -> bool {
        self.asked.scale.is_none()
    }
}

pub struct Drawn {
    pub picture: Overlay,
    pub surface: Arc<Shapes3d>,
}

/// Works out what the eye sees. `None` when it was stopped.
pub fn look(
    asked: Asked,
    open: impl FnOnce() -> Result<(InUse, Raster), String>,
    progress: &Progress,
) -> Result<Option<Looked>, String> {
    let (_in_use, raster) = open()?;
    let placed =
        PlacedRaster::new(raster, asked.map.as_ref()).map_err(|error| error.to_string())?;
    let mut seeing = asked.seeing;
    if let Some(scale) = asked.scale {
        let side = placed.shorter_side();
        seeing.pixels_per_cell = match side > 0.0 && scale.is_finite() {
            true => (scale / side).clamp(1.0, 1e6) as usize,
            false => 1,
        };
    }
    let found = placed.viewshed(asked.band, asked.place, &seeing, &mut |done| {
        progress.report(done)
    });
    let viewshed = match found {
        Ok(viewshed) => viewshed,
        Err(error) if error.is_cancelled() => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    let (fine, coarse) = (viewshed.grid(PICTURE), viewshed.grid(SURFACE));
    let map = asked.map.as_ref();
    let tallest = tallest(&fine);
    let [seen, needed] = Show::ALL.map(|show| -> Result<Drawn, String> {
        let pixels =
            (0..fine.needed.len()).map(|index| match colour(&fine, index, show, tallest) {
                Some([red, green, blue]) => {
                    Color32::from_rgba_unmultiplied(red, green, blue, ON_MAP)
                }
                None => Color32::TRANSPARENT,
            });
        let picture = Overlay::new("viewshed", &grid(&fine), pixels.collect(), map)?;
        let surface = surface(&coarse, show, tallest, map)?;
        Ok(Drawn {
            picture,
            surface: Arc::new(surface),
        })
    });
    Ok(Some(Looked {
        viewshed,
        asked,
        seen: seen?,
        needed: needed?,
    }))
}

fn grid(seen: &SeenGrid) -> Grid<'_> {
    Grid {
        width: seen.width,
        height: seen.height,
        transform: seen.transform,
        crs: seen.crs.as_ref(),
    }
}

/// The height that the darkest colour stands for: most of the heights needed are below it, so that a few far away do not make
/// all others look alike.
fn tallest(seen: &SeenGrid) -> f64 {
    let mut needed: Vec<f32> = (seen.needed.iter().copied())
        .filter(|needed| needed.is_finite() && *needed > 0.0)
        .collect();
    if needed.is_empty() {
        return 1.0;
    }
    let at = (needed.len() * 95 / 100).min(needed.len() - 1);
    let (_, &mut most, _) = needed.select_nth_unstable_by(at, f32::total_cmp);
    f64::from(most).max(f64::EPSILON)
}

/// Light where it is seen, dark where it is not, in the colours of Lajolla: by how high a thing must be to be seen there for
/// `Show::HeightNeeded`. `None` where the eye does not look.
fn colour(seen: &SeenGrid, index: usize, show: Show, tallest: f64) -> Option<[u8; 3]> {
    let colours = Ramp::Lajolla.colours();
    let is_seen = seen.is_seen(index)?;
    let share = match show {
        Show::Seen if is_seen => 0.0,
        Show::Seen => 1.0,
        Show::HeightNeeded => (f64::from(seen.needed[index]) / tallest).clamp(0.0, 1.0),
    };
    Some(colours[(245.0 - share * 215.0).round() as usize])
}

/// A surface just over the ground where the eye looks, in the same colours: each corner as high as the highest ground of the
/// cells around it, so that it never lies below the ground.
fn surface(
    grid_of: &SeenGrid,
    show: Show,
    tallest: f64,
    map: Option<&Crs>,
) -> Result<Shapes3d, String> {
    let (width, height) = (grid_of.width, grid_of.height);
    let places = grid(grid_of).corners_on_map(map)?;
    let origin = places.iter().flatten().next().copied().unwrap_or_default();
    let ground = |column: usize, row: usize| -> Option<f32> {
        let around = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(left, up)| {
            let (column, row) = (column.checked_sub(left)?, row.checked_sub(up)?);
            (column < width && row < height)
                .then(|| grid_of.heights[row * width + column])
                .filter(|height| !height.is_nan())
        });
        around.into_iter().flatten().reduce(f32::max)
    };
    let heights: Vec<Option<f32>> = (0..=height)
        .flat_map(|row| (0..=width).map(move |column| (column, row)))
        .map(|(column, row)| ground(column, row))
        .collect();
    let (lowest, highest) = (heights.iter().flatten())
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), &it| {
            (low.min(it), high.max(it))
        });
    let lift = (f64::from(highest - lowest) * ABOVE).max(0.05) as f32;
    let mut triangles = Vec::new();
    for index in 0..grid_of.needed.len() {
        let Some([red, green, blue]) = colour(grid_of, index, show, tallest) else {
            continue;
        };
        let (column, row) = (index % width, index / width);
        let at = |column: usize, row: usize| {
            let corner = row * (width + 1) + column;
            Some((places[corner]?, heights[corner]?))
        };
        let square = [
            at(column, row),
            at(column + 1, row),
            at(column + 1, row + 1),
            at(column, row + 1),
        ];
        let Some(square) = square.into_iter().collect::<Option<Vec<_>>>() else {
            continue;
        };
        let corner = |((x, y), height): ((f64, f64), f32)| Corner3d {
            at: [(x - origin.0) as f32, (y - origin.1) as f32, height + lift],
            colour: [red, green, blue, IN_3D],
        };
        for index in [0, 1, 2, 0, 2, 3] {
            triangles.push(corner(square[index]));
        }
    }
    let span = (lowest.is_finite()).then(|| (f64::from(lowest), f64::from(highest + lift)));
    Ok(Shapes3d {
        origin,
        triangles,
        opaque: 0,
        pieces: Vec::new(),
        points: Vec::new(),
        shape: PointShape::default(),
        lifted: Vec::new(),
        anchors: Vec::new(),
        heights: span,
    })
}

struct Running {
    asked: Asked,
    progress: Progress,
    /// Nothing when it was stopped.
    job: Job<Result<Option<Looked>, String>>,
}

/// The tool, and what it has found.
pub struct Viewing {
    eye_height: f64,
    target_height: f64,
    /// How far the eye looks, in metres, when it does not look over the whole layer.
    as_far_as: f64,
    is_near: bool,
    pub show: Show,
    /// Where the pointer is over the map, with how much of the map a pixel of the window shows: set by the map each frame.
    pub pointer: Option<((f64, f64), f64)>,
    /// A place clicked on the map, until the panel has seen it.
    pub clicked: Option<(f64, f64)>,
    /// Where the eye stays, once clicked.
    fixed: Option<(f64, f64)>,
    running: Option<Running>,
    looked: Option<Arc<Looked>>,
    problem: Option<String>,
    /// What could not be worked out, so that it is not tried again and again.
    failed: Option<Asked>,
}

impl Viewing {
    pub fn new() -> Self {
        Viewing {
            eye_height: EYE_HEIGHT,
            target_height: 0.0,
            as_far_as: 1000.0,
            is_near: false,
            show: Show::default(),
            pointer: None,
            clicked: None,
            fixed: None,
            running: None,
            looked: None,
            problem: None,
            failed: None,
        }
    }

    /// What is shown on the map.
    pub fn looked(&self) -> Option<&Arc<Looked>> {
        self.looked.as_ref()
    }

    /// What is being worked out for the map.
    pub fn waiting(&self) -> Option<Waiting<'_>> {
        self.running.as_ref().map(|it| Waiting {
            progress: &it.progress,
            about: None,
            place: self.fixed,
        })
    }

    /// The tool is no longer in use: what follows the pointer stops, and what was clicked stays.
    pub fn rest(&mut self) {
        self.pointer = None;
        if let Some(running) = &self.running
            && running.asked.scale.is_some()
        {
            running.progress.stop();
        }
        self.looked.take_if(|looked| !looked.is_fixed());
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

    /// The file of a layer has changed, or the layer is gone.
    pub fn forget(&mut self, layer: LayerId) {
        let is_about = |asked: &Asked| asked.source.layer == layer;
        if let Some(running) = self.running.as_ref().filter(|it| is_about(&it.asked)) {
            running.progress.stop();
        }
        self.looked.take_if(|looked| is_about(&looked.asked));
    }

    fn receive(&mut self) {
        let Some(running) = self.running.take() else {
            return;
        };
        match running.job.result() {
            None => self.running = Some(running),
            Some(Some(Ok(Some(looked)))) => {
                self.looked = Some(Arc::new(looked));
                self.problem = None;
            }
            // Stopped.
            Some(Some(Ok(None))) => {}
            Some(Some(Err(problem))) => {
                self.failed = Some(running.asked.clone());
                // While it follows the pointer, a place without heights is no problem worth telling.
                if running.asked.scale.is_none() {
                    self.problem = Some(problem);
                }
                self.looked.take_if(|looked| !looked.is_fixed());
            }
            Some(None) => {
                self.failed = Some(running.asked);
                self.problem = Some("This stopped unexpectedly".into());
            }
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        subject: Subject,
        map: Option<&Crs>,
        actions: &mut Vec<Action>,
    ) {
        self.receive();
        note(
            ui,
            "What an eye above the ground sees: move the pointer over the map, and click to keep the eye there. It follows the curvature of the earth.",
        );
        note_heights(ui, subject);
        heights(ui, &mut self.eye_height, &mut self.target_height);
        let far = match self.is_near {
            true => "A distance",
            false => "The whole layer",
        };
        choice(ui, "As far as:", far, |ui| {
            ui.selectable_value(&mut self.is_near, false, "The whole layer");
            ui.selectable_value(&mut self.is_near, true, "A distance");
        });
        if self.is_near {
            let hint = "How far the eye looks, on the ground";
            length_drag(ui, "Distance:", &mut self.as_far_as, 1.0..=1e7, 10.0, hint);
        }
        choice(ui, "Show:", self.show.name(), |ui| {
            for show in Show::ALL {
                ui.selectable_value(&mut self.show, show, show.name());
            }
        });
        if let Some(place) = self.clicked.take() {
            self.fixed = Some(place);
        }
        // The engine takes them in the unit of the heights.
        let metres = metres_of(subject.unit());
        let seeing = Seeing {
            eye_height: self.eye_height / metres,
            target_height: self.target_height / metres,
            as_far_as: self.is_near.then_some(self.as_far_as),
            pixels_per_cell: 1,
        };
        let asked = |place: (f64, f64), scale: Option<f64>| Asked {
            source: subject.raster.source.clone(),
            band: subject.band,
            place,
            map: map.cloned(),
            seeing,
            scale,
        };
        let wanted = match (self.fixed, self.pointer) {
            (Some(place), _) => Some(asked(place, None)),
            (None, Some((place, scale))) => Some(asked(place, Some(scale))),
            (None, None) => None,
        };
        self.want(ui.ctx(), wanted, &subject);
        if self.fixed.is_some() {
            ui.horizontal(|ui| {
                if ui
                    .button("Follow the pointer")
                    .on_hover_text("The eye goes where the pointer is again")
                    .clicked()
                {
                    self.fixed = None;
                }
                let can_write = (self.looked.as_ref()).is_some_and(|looked| looked.is_fixed());
                let button = egui::Button::new("Make a file");
                let hint = match self.show {
                    Show::Seen => "Writes 1 where it is seen and 0 where not into a GeoTIFF file, which becomes a layer",
                    Show::HeightNeeded => "Writes how high a thing must be to be seen into a GeoTIFF file, which becomes a layer",
                };
                if ui.add_enabled(can_write, button).on_hover_text(hint).clicked()
                    && let Some(looked) = &self.looked
                {
                    actions.push(Action::WriteSeen(looked.clone(), self.show.sighting()));
                }
            });
        }
        if let Some(running) = &self.running {
            ui.horizontal(|ui| {
                ui.add(egui::ProgressBar::new(running.progress.done()).desired_width(160.0));
                if running.asked.scale.is_none() && ui.button("Stop").clicked() {
                    running.progress.stop();
                    // The eye follows the pointer again, or the same would start anew.
                    self.fixed = None;
                }
            });
        }
        if let Some(problem) = &self.problem {
            warning(ui, problem);
        }
        if let Some(looked) = &self.looked {
            show_numbers(ui, looked, subject.unit().unwrap_or("m"));
        }
    }

    /// Starts on what is wanted once the work before is done, or at once when a click asks for it: what follows the pointer
    /// only ever works out its newest place.
    fn want(&mut self, context: &egui::Context, wanted: Option<Asked>, subject: &Subject) {
        let Some(wanted) = wanted else {
            return;
        };
        let is_known = |asked: &Asked| *asked == wanted;
        if self
            .looked
            .as_ref()
            .is_some_and(|looked| is_known(&looked.asked))
            || self.failed.as_ref().is_some_and(is_known)
        {
            return;
        }
        if let Some(running) = &self.running {
            if running.asked == wanted {
                return;
            }
            // A click comes before what follows the pointer, and settings changed before what they changed.
            if wanted.scale.is_none() || running.asked.scale.is_none() {
                running.progress.stop();
            }
            context.request_repaint_after(std::time::Duration::from_millis(50));
            return;
        }
        let progress = Progress::default();
        let reported = progress.clone();
        let open = subject.opener();
        let asked = wanted.clone();
        self.running = Some(Running {
            asked: wanted,
            progress,
            job: Job::start(context, move || look(asked, open, &reported)),
        });
    }
}

/// The fields "Eye height:" and "Target height:", of this tool and of the line of sight along a profile.
/// Both are in metres.
pub fn heights(ui: &mut Ui, eye_height: &mut f64, target_height: &mut f64) {
    let hint = "How high the eye is above the ground";
    length_drag(ui, "Eye height:", eye_height, 0.0..=1e5, 0.1, hint);
    let hint = "How high what is looked at stands above the ground: the ground counts as seen where a thing that high is seen";
    length_drag(ui, "Target height:", target_height, 0.0..=1e5, 0.1, hint);
}

fn show_numbers(ui: &mut Ui, looked: &Looked, unit: &str) {
    let viewshed = &looked.viewshed;
    let measures = sizes::measures(ui.ctx());
    let looked_over = viewshed.seen_area + viewshed.unseen_area;
    let share = |area: f64| match looked_over > 0.0 {
        true => format!(" ({:.0}%)", area / looked_over * 100.0),
        false => String::new(),
    };
    let area = |area: f64| {
        let area = geotiffy_core::Measure {
            value: area,
            in_metres: viewshed.in_metres,
        };
        let text = area_text(measures, Some(area));
        format!("{text}{}", share(area.value))
    };
    egui::Grid::new("viewshed numbers").show(ui, |ui| {
        for (label, value) in [
            ("Seen", area(viewshed.seen_area)),
            ("Not seen", area(viewshed.unseen_area)),
            (
                "Ground at the eye",
                format!("{:.2} {unit}", viewshed.ground),
            ),
        ] {
            ui.label(label);
            ui.label(value);
            ui.end_row();
        }
    });
    if viewshed.reduction > 1 {
        let text = match looked.is_fixed() {
            true => format!(
                "The eye looks over so much ground that it is worked out on cells of {0} x {0} pixels.",
                viewshed.reduction
            ),
            false => format!(
                "Worked out on cells of {0} x {0} pixels, as the map shows them. A click works it out at full detail.",
                viewshed.reduction
            ),
        };
        note(ui, &text);
    }
}
