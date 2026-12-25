//! Layers of points, lines and polygons, as the window knows them. Their features are in memory whole, so no file is open
//! while they are drawn.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui;
use geotiffy_core::{
    Area, Crs, Features, Label, LayerData, LayerId, PlacedFeatures, TableReading, VectorLayer,
    VectorStyle,
};

use super::jobs::{Job, Progress};
use super::reader::{Look, Source, Version, What};
use super::{App, PLACING, VIEWS, basemaps};

/// The features that tiles leave out, by their number, if any.
pub type LeftOut = Option<Arc<Vec<bool>>>;

/// What the window knows about a vector layer of the map.
pub struct VectorShown {
    pub features: Arc<Features>,
    /// On the map, or the reason why it has no place there.
    pub placed: Result<Arc<PlacedFeatures>, String>,
    /// Of the source that the reader has now.
    pub version: Version,
    /// Why what is shown may be old, or cannot be drawn.
    pub problem: Option<String>,
    /// Why the style kept beside the file is not the one that shows it.
    pub style_problem: Option<String>,
    /// The look in which it would have opened with nothing kept and nothing chosen.
    pub first: VectorStyle,
    /// The features that the tiles of each 3D view leave out, by their number: those that it shows at their heights. By the
    /// number of the view.
    pub left_out: [LeftOut; VIEWS],
    pub selected: super::table::Selected,
    /// What is drawn around the selected features.
    pub outlined: Option<super::table::Outlined>,
    /// The edits to the values and columns of the features, from "Edit" on. The features above are as they make them.
    pub edits: Option<super::feature_editing::FeatureEdits>,
}

/// A style that was asked for, or `None` when no file was chosen.
pub type FetchedLook = Result<Option<VectorStyle>, String>;

/// A vector file as it has just been read, or placed again.
pub struct OpenedVector {
    pub features: Arc<Features>,
    pub placed: Result<PlacedFeatures, String>,
    /// The coordinate system of the map that it was placed on.
    pub map: Option<Crs>,
    /// The style kept beside the file, when it has just been read and has one.
    pub saved: Option<Result<VectorStyle, String>>,
}

/// A vector file that is being read to become a layer.
pub struct Opening {
    pub file: PathBuf,
    /// Reading a large file takes a while, and can be stopped.
    pub progress: Progress,
    pub job: Job<Result<OpenedVector, String>>,
    /// How a project says the layer looks, and what its numbers are taken to be in.
    pub look: Option<(VectorStyle, Option<Crs>)>,
    /// How a table of text is read.
    pub table: Option<TableReading>,
    /// What this program wrote the file in, for a file that cannot say so itself.
    pub written_in: Option<Crs>,
}

/// Reads a file whole and places it on a map. Not for the thread of the window.
pub fn open(
    file: &Path,
    layer: Option<&str>,
    table: Option<&TableReading>,
    assumed: Option<&Crs>,
    map: Option<&Crs>,
    progress: &Progress,
) -> Result<OpenedVector, String> {
    let features = Features::open_as(file, layer, table, &mut |done| progress.report(done));
    let features = features.map_err(|error| error.to_string())?;
    let saved = VectorStyle::kept_beside_layer(file, features.info().layer.as_deref());
    let saved = saved.map(|style| style.map_err(|error| error.to_string()));
    Ok(OpenedVector {
        saved,
        ..place(Arc::new(features), assumed, map)
    })
}

/// Places features that are in memory already. Converting millions of corners is not for the thread of the window either.
pub fn place(features: Arc<Features>, assumed: Option<&Crs>, map: Option<&Crs>) -> OpenedVector {
    let placed = PlacedFeatures::new(features.clone(), assumed, map);
    OpenedVector {
        features,
        placed: placed.map_err(|error| error.to_string()),
        map: map.cloned(),
        saved: None,
    }
}

/// A job that reads the file of a layer again, or only places its features again.
pub struct VectorJob {
    pub layer: LayerId,
    pub is_reload: bool,
    pub job: Job<Result<OpenedVector, String>>,
}

/// The look of a layer as a tile is drawn in. The window counts widths and sizes in points, a tile has the pixels of the
/// screen, and is shown at between half its size and all of it: so that a line is as wide as asked in the middle of that.
pub fn for_tiles(style: VectorStyle, pixels_per_point: f32) -> VectorStyle {
    in_pixels(style, pixels_per_point * std::f32::consts::SQRT_2)
}

/// The look of a layer in a picture that has so many pixels to a point.
pub fn in_pixels(style: VectorStyle, pixels_per_point: f32) -> VectorStyle {
    let label = style.label.map(|label| Label {
        size: label.size * pixels_per_point,
        ..label
    });
    VectorStyle {
        width: style.width * pixels_per_point,
        size: style.size * pixels_per_point,
        label,
        look_scale: style.look_scale * pixels_per_point,
        ..style
    }
}

impl App {
    /// Starts reading a vector file, to add it as a layer.
    pub(super) fn open_vector(
        &mut self,
        file: PathBuf,
        look: Option<(VectorStyle, Option<Crs>)>,
        table: Option<TableReading>,
        layer: Option<String>,
        context: &egui::Context,
    ) {
        let progress = Progress::default();
        let (path, map, watched) = (file.clone(), self.map.crs().cloned(), progress.clone());
        let written_in = (self.written_in.iter())
            .find(|(written, _)| look.is_none() && *written == file)
            .map(|(_, crs)| crs.clone());
        // A file that was just written may have a look of its own, as areas of cut and fill do.
        let waiting = (self.vector_looks_waiting.remove(&file)).filter(|_| look.is_none());
        let look = look.or_else(|| waiting.map(|style| (style, written_in.clone())));
        let assumed = match &look {
            Some(look) => look.1.clone(),
            None => written_in.clone(),
        };
        let read_as = table.clone();
        let job = Job::start(context, move || {
            open(
                &path,
                layer.as_deref(),
                read_as.as_ref(),
                assumed.as_ref(),
                map.as_ref(),
                &watched,
            )
        });
        self.opening_vector = Some(Opening {
            file,
            progress,
            job,
            look,
            table,
            written_in,
        });
    }

    /// Takes in a vector file that has been read, as [`App::receive`] does with a raster.
    pub(super) fn receive_opened_vector(&mut self, context: &egui::Context) {
        let Some(opening) = self.opening_vector.take() else {
            return;
        };
        let failed = match opening.job.result() {
            None => return self.opening_vector = Some(opening),
            Some(Some(Ok(opened))) => {
                let added = self.add_vector(
                    opened,
                    opening.look,
                    opening.table,
                    opening.written_in,
                    context,
                );
                match self.opening_layer.take() {
                    Some(queued) => self.opened_queued(queued, Some(added)),
                    None => self.opened(&opening.file),
                }
                return;
            }
            Some(Some(Err(message))) => message,
            Some(None) => format!("Opening {} stopped unexpectedly", opening.file.display()),
        };
        match self.opening_layer.take() {
            // A layer of a project keeps its place.
            Some(queued) => self.not_opened(queued, failed),
            None => {
                self.forget(&opening.file);
                self.messages.push(failed);
            }
        }
    }

    /// Gives up the vector file that is being read. Says whether there was one.
    pub(super) fn give_up_vector(&mut self) -> bool {
        match self.opening_vector.take() {
            Some(opening) => {
                opening.progress.stop();
                true
            }
            None => false,
        }
    }

    /// Adds a vector file that has been read as a layer.
    fn add_vector(
        &mut self,
        mut opened: OpenedVector,
        look: Option<(VectorStyle, Option<Crs>)>,
        table: Option<TableReading>,
        written_in: Option<Crs>,
        context: &egui::Context,
    ) -> LayerId {
        let info = opened.features.info().clone();
        let path = info.path.clone();
        // A layer of a file that holds several has its own name.
        let name = match &info.layer {
            Some(layer) => layer.clone(),
            None => {
                let name = info.path.file_stem().unwrap_or_default();
                name.to_string_lossy().into_owned()
            }
        };
        // As with a raster: what was seen of a map that held only basemaps has no meaning in the system this layer sets.
        if self.map.crs().is_none() && basemaps::is_bare(&self.map) && self.opening_layer.is_none()
        {
            self.start_over();
        }
        let is_vector = |layer: &&geotiffy_core::Layer| matches!(layer.data, LayerData::Vector(_));
        let others = self.map.layers().iter().filter(is_vector).count();
        // A file that names its coordinate system needs no other.
        let written_in = written_in.filter(|_| info.crs.is_none());
        let mut first = VectorStyle::nth(others);
        // A file that gives its features looks of their own, as a KML does with its styles, starts with them.
        if info.styled > 0 {
            first.colours = geotiffy_core::ColourBy::File;
        }
        // A project says how its layers look. Otherwise the style kept beside the file does.
        let mut style_problem = None;
        let (style, assumed) = match (look, opened.saved.take()) {
            (Some(look), _) => look,
            (None, Some(Ok(saved))) => (saved, written_in),
            (None, Some(Err(problem))) => {
                style_problem = Some(problem);
                (first.clone(), written_in)
            }
            (None, None) => (first.clone(), written_in),
        };
        let data = LayerData::Vector(Box::new(VectorLayer {
            info,
            style,
            assumed,
            table,
        }));
        let layer = self.map.add(name, data);
        let shown = VectorShown {
            features: opened.features.clone(),
            placed: Err(PLACING.into()),
            version: Version { file: 0, style: 0 },
            problem: None,
            style_problem,
            first,
            left_out: Default::default(),
            selected: Default::default(),
            outlined: None,
            edits: None,
        };
        self.vectors.insert(layer, shown);
        self.refresh_vector(layer, opened, true, context);
        let is_new = |file: &PathBuf| super::selection::is_same_file(file, &path);
        if let Some(at) = self.edit_when_opened.iter().position(is_new) {
            self.edit_when_opened.remove(at);
            self.show_editor_of(layer);
        }
        layer
    }

    /// Shows a vector layer as its file has just been read, or as it has just been placed.
    /// `is_read` says that the file was read, and not only placed again: then what was wrong with it is over.
    fn refresh_vector(
        &mut self,
        layer: LayerId,
        opened: OpenedVector,
        is_read: bool,
        context: &egui::Context,
    ) {
        let Some(LayerData::Vector(vector)) = self.map.layer_mut(layer).map(|it| &mut it.data)
        else {
            return;
        };
        vector.info = opened.features.info().clone();
        let own = vector.crs().cloned();
        // A file that names a coordinate system only now gives it to a map that has none, as a first layer does.
        self.map.follow(layer);
        let map = self.map.crs().cloned();
        // A layer that set the system of the map was placed before the map had one, at its own numbers, which are those of
        // the map now.
        let is_placed_here = opened.map == map || (opened.map.is_none() && own == map);
        if is_read {
            // What is summed up inside its polygons stops, as for a raster that is read again.
            self.analysing.forget(layer);
        }
        let Some(shown) = self.vectors.get_mut(&layer) else {
            return;
        };
        shown.features = opened.features;
        if is_read {
            shown.problem = None;
            // The file may hold other features now.
            shown.selected.clear();
            shown.edits = None;
        }
        shown.placed = match is_placed_here {
            true => opened.placed.map(Arc::new),
            // The map has got another system while the file was being read.
            false => Err(PLACING.into()),
        };
        self.last_number += 1;
        shown.version.file = self.last_number;
        if !is_placed_here {
            self.place_vector_again(layer, context);
        }
        self.draw_vector_anew(layer);
        // What lies at the clicked place may be different now, or lie elsewhere on the map.
        if let Some(identified) = &self.identified {
            self.identify(identified.place(), identified.scale(), context);
        }
        context.request_repaint();
    }

    fn look(&self, layer: LayerId) -> Option<(&VectorStyle, &geotiffy_core::VectorInfo)> {
        match &self.map.layer(layer)?.data {
            LayerData::Vector(vector) => Some((&vector.style, &vector.info)),
            _ => None,
        }
    }

    /// Writes the style of a vector layer beside its file, where it is ours to replace. Says whether it is such a layer.
    pub(super) fn save_look(&mut self, layer: LayerId, context: &egui::Context) -> bool {
        let Some((style, info)) = self.look(layer) else {
            return false;
        };
        let (style, source, named) = (style.clone(), info.path.clone(), info.layer.clone());
        if let Some(shown) = self.vectors.get_mut(&layer) {
            shown.style_problem = None;
        }
        let job = Job::start(context, move || {
            let file = VectorStyle::beside_layer(&source, named.as_deref());
            let saved = file.and_then(|file| {
                style.save(&file, &[&source], true)?;
                Ok(file)
            });
            match saved {
                Ok(file) => Ok(Some(format!(
                    "Saved {}. The file opens in this style from now on.",
                    file.display()
                ))),
                Err(error) => Err(format!(
                    "{error}. The layer keeps its style until the window closes. To keep it, choose \"Save as\" and another folder."
                )),
            }
        });
        self.keep_saving(job, true);
        true
    }

    /// Writes the style of a vector layer where the user says. Says whether it is such a layer.
    pub(super) fn save_look_as(
        &mut self,
        layer: LayerId,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) -> bool {
        let Some((style, file)) = self.look(layer).map(|(style, info)| (style, &info.path)) else {
            return false;
        };
        let style = style.clone();
        let name = file.file_stem().unwrap_or_default().to_string_lossy();
        let dialog = super::style_dialog(frame)
            .set_file_name(format!("{name}{}", geotiffy_core::STYLE_SUFFIX));
        let folders = self.folders.clone();
        let ask = move || super::open_dialog::ask_where_to_save(dialog, "Save the style", &folders);
        let save = move |file: &Path, sources: &[&Path], overwrite| {
            style
                .save(file, sources, overwrite)
                .map_err(|it| it.to_string())
        };
        self.write_style(save, context, ask);
        true
    }

    /// Writes a style where the user says. `ask` finds that out, and `save` writes, both in the thread that does the
    /// work. The file of no layer is replaced: a style may be called `.json`, which a GeoJSON file may be too.
    pub(super) fn write_style(
        &mut self,
        save: impl FnOnce(&Path, &[&Path], bool) -> Result<(), String> + Send + 'static,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let rasters = self
            .shown
            .values()
            .map(|shown| shown.file.path().to_owned());
        let sources: Vec<PathBuf> = rasters
            .chain(self.vector_files().map(|(_, file)| file))
            .collect();
        let is_writing = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let writing = is_writing.clone();
        let job = Job::start(context, move || {
            let Some(chosen) = ask()? else {
                return Ok(None);
            };
            writing.store(true, std::sync::atomic::Ordering::Relaxed);
            let (file, overwrite) = super::saving::style_name(chosen);
            let sources: Vec<&Path> = sources.iter().map(PathBuf::as_path).collect();
            save(&file, &sources, overwrite)?;
            Ok(Some(format!("Saved {}.", file.display())))
        });
        self.saving_files.push(super::Saving { job, is_writing });
    }

    fn keep_saving(&mut self, job: Job<Result<Option<String>, String>>, is_writing: bool) {
        let is_writing = Arc::new(std::sync::atomic::AtomicBool::new(is_writing));
        self.saving_files.push(super::Saving { job, is_writing });
    }

    /// Asks for a style file and gives its style to a vector layer. Says whether it is such a layer.
    pub(super) fn load_look(
        &mut self,
        layer: LayerId,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) -> bool {
        if self.look(layer).is_none() {
            return false;
        }
        let dialog = super::style_dialog(frame);
        let folders = self.folders.clone();
        let ask = move || {
            let chosen = super::open_dialog::ask(dialog, "Load a style", &folders)?;
            Ok(chosen.into_iter().next())
        };
        self.fetch_look(layer, context, ask);
        true
    }

    /// `ask` finds out which file to read, in the thread that does the work.
    pub(super) fn fetch_look(
        &mut self,
        layer: LayerId,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let job = Job::start(context, move || match ask()? {
            Some(file) => VectorStyle::load(&file)
                .map(Some)
                .map_err(|error| error.to_string()),
            None => Ok(None),
        });
        self.fetching_looks.push((layer, job));
    }

    /// Shows a vector layer as if nothing had been chosen or kept. Says whether it is such a layer.
    pub(super) fn first_look(&mut self, layer: LayerId, context: &egui::Context) -> bool {
        let Some(first) = self.vectors.get(&layer).map(|shown| shown.first.clone()) else {
            return false;
        };
        self.change_vector_style(layer, first, context);
        true
    }

    /// Takes in the styles that were asked for.
    pub(super) fn receive_looks(&mut self, context: &egui::Context) {
        let mut fetched = Vec::new();
        self.fetching_looks
            .retain(|(layer, job)| match job.result() {
                None => true,
                Some(result) => {
                    let stopped = || Err("Loading the style stopped unexpectedly".into());
                    fetched.push((*layer, result.unwrap_or_else(stopped)));
                    false
                }
            });
        for (layer, result) in fetched {
            match result {
                Ok(Some(style)) => self.change_vector_style(layer, style, context),
                Ok(None) => {}
                Err(message) => self.messages.push(message),
            }
        }
    }

    /// Gives a layer another look, and draws it in that.
    pub(super) fn change_vector_style(
        &mut self,
        layer: LayerId,
        style: VectorStyle,
        context: &egui::Context,
    ) {
        let Some(LayerData::Vector(vector)) = self.map.layer_mut(layer).map(|it| &mut it.data)
        else {
            return;
        };
        if vector.style == style || !style.is_possible() {
            return;
        }
        // What lies near enough to a clicked place follows from how large points and how wide lines are.
        let reaches = (vector.style.size, vector.style.width) != (style.size, style.width);
        vector.style = style;
        // The style that could not be used is no longer why the layer looks as it does.
        if let Some(shown) = self.vectors.get_mut(&layer)
            && shown.first != vector.style
        {
            shown.style_problem = None;
        }
        self.draw_vector_anew(layer);
        if reaches {
            self.identify_again(context);
        }
    }

    /// Has the reader draw a vector layer again, as it looks and lies now.
    pub(super) fn draw_vector_anew(&mut self, layer: LayerId) {
        let Some(LayerData::Vector(vector)) = self.map.layer(layer).map(|it| &it.data) else {
            return;
        };
        let style = vector.style.clone();
        let Some(shown) = self.vectors.get_mut(&layer) else {
            return;
        };
        self.last_number += 1;
        shown.version.style = self.last_number;
        let style = for_tiles(style, self.pixels_per_point);
        let source = |left_out: Option<Arc<Vec<bool>>>| {
            let features = shown.placed.as_ref().ok()?;
            Some(Source {
                version: shown.version,
                what: What::Vector {
                    features: features.clone(),
                    style: style.clone(),
                    left_out,
                },
            })
        };
        self.reader.set_source(layer, source(None));
        for (number, left_out) in shown.left_out.iter().enumerate() {
            let look = left_out
                .as_ref()
                .and_then(|left_out| source(Some(left_out.clone())));
            self.reader.set_look(layer, Look::View(number), look);
        }
    }

    /// Leaves out of the tiles of each vector layer in a 3D view the features that the view shows at their heights, and puts
    /// back those it no longer shows so.
    pub(super) fn follow_lifted(&mut self) {
        let layers: Vec<LayerId> = self.vectors.keys().copied().collect();
        for layer in layers {
            let wanted: [LeftOut; VIEWS] = std::array::from_fn(|number| {
                let scene = self.scenes().find(|scene| scene.number == number)?;
                scene.left_out(layer)
            });
            let Some(shown) = self.vectors.get_mut(&layer) else {
                continue;
            };
            let is_same = |(before, now): (&LeftOut, &LeftOut)| match (before, now) {
                (None, None) => true,
                (Some(before), Some(now)) => Arc::ptr_eq(before, now),
                _ => false,
            };
            if !shown.left_out.iter().zip(&wanted).all(is_same) {
                shown.left_out = wanted;
                self.draw_vector_anew(layer);
            }
        }
    }

    fn assumed(&self, layer: LayerId) -> Option<Crs> {
        match &self.map.layer(layer)?.data {
            LayerData::Vector(vector) => vector.assumed.clone(),
            _ => None,
        }
    }

    /// Places a vector layer on the map as it is now, from the features that are in memory.
    pub(super) fn place_vector_again(&mut self, layer: LayerId, context: &egui::Context) {
        // A file that is being read again is read once more, and placed on the map as it is now: placing alone would end
        // the reading without a word.
        let is_reloading = |job: &VectorJob| job.layer == layer && job.is_reload;
        if self.vector_jobs.iter().any(is_reloading) {
            return self.reload_vector(layer, context);
        }
        let Some(shown) = self.vectors.get(&layer) else {
            return;
        };
        let (features, assumed) = (shown.features.clone(), self.assumed(layer));
        let map = self.map.crs().cloned();
        let job = Job::start(context, move || {
            Ok(place(features, assumed.as_ref(), map.as_ref()))
        });
        self.vector_jobs.retain(|other| other.layer != layer);
        self.vector_jobs.push(VectorJob {
            layer,
            is_reload: false,
            job,
        });
    }

    /// Places every vector layer again, after the map has got another coordinate system. Until then they are not shown.
    pub(super) fn place_vectors_again(&mut self, context: &egui::Context) {
        let layers: Vec<LayerId> = self.vectors.keys().copied().collect();
        for layer in layers {
            if let Some(shown) = self.vectors.get_mut(&layer) {
                shown.placed = Err(PLACING.into());
                self.last_number += 1;
                shown.version.file = self.last_number;
            }
            self.draw_vector_anew(layer);
            self.place_vector_again(layer, context);
        }
    }

    /// Reads the file of a vector layer again.
    pub(super) fn reload_vector(&mut self, layer: LayerId, context: &egui::Context) {
        let Some(shown) = self.vectors.get(&layer) else {
            return;
        };
        let file = shown.features.info().path.clone();
        let (assumed, map) = (self.assumed(layer), self.map.crs().cloned());
        // As it was read before.
        let (table, named) = match self.map.layer(layer).map(|layer| &layer.data) {
            Some(LayerData::Vector(vector)) => (vector.table.clone(), vector.info.layer.clone()),
            _ => (None, None),
        };
        let job = Job::start(context, move || {
            let progress = Progress::default();
            open(
                &file,
                named.as_deref(),
                table.as_ref(),
                assumed.as_ref(),
                map.as_ref(),
                &progress,
            )
        });
        self.vector_jobs.retain(|other| other.layer != layer);
        self.vector_jobs.push(VectorJob {
            layer,
            is_reload: true,
            job,
        });
    }

    pub(super) fn receive_vector_jobs(&mut self, context: &egui::Context) {
        let mut finished = Vec::new();
        self.vector_jobs.retain(|job| match job.job.result() {
            None => true,
            Some(result) => {
                finished.push((job.layer, job.is_reload, result));
                false
            }
        });
        for (layer, is_reload, result) in finished {
            match result.unwrap_or_else(|| Err("Reading it stopped unexpectedly".into())) {
                Ok(opened) => self.refresh_vector(layer, opened, is_reload, context),
                Err(message) => {
                    let Some(shown) = self.vectors.get_mut(&layer) else {
                        continue;
                    };
                    shown.problem = Some(message);
                    // The reading took the place of a job that was placing the layer. What is in memory still has to
                    // get its place.
                    if is_reload && shown.placed.is_err() {
                        self.place_vector_again(layer, context);
                    }
                }
            }
        }
    }

    /// Forgets a vector layer, with all its features.
    pub(super) fn forget_vector(&mut self, layer: LayerId) {
        self.vectors.remove(&layer);
        self.vector_jobs.retain(|other| other.layer != layer);
    }

    /// Where the features of a vector layer lie on the map. `None` when it has no place there, or holds nothing to show.
    pub(super) fn vector_extent(&self, layer: LayerId) -> Option<Area> {
        let placed = self.vectors.get(&layer)?.placed.as_ref().ok()?;
        placed.extent().map(Area::with_a_size)
    }

    /// The part of the map that holds every vector layer.
    pub(super) fn everything_of_vectors(&self) -> Option<Area> {
        (self.vectors.keys())
            .filter_map(|layer| self.vector_extent(*layer))
            .reduce(|all, extent| all.with(&extent))
    }

    /// The files of the vector layers, with the names of their layers.
    pub(super) fn vector_files(&self) -> impl Iterator<Item = (String, PathBuf)> {
        self.map
            .layers()
            .iter()
            .filter_map(|layer| match &layer.data {
                LayerData::Vector(vector) => Some((layer.name.clone(), vector.info.path.clone())),
                _ => None,
            })
    }
}

impl App {
    /// Has every tile laid out and drawn anew. The tiles of vector layers alone begin where their features do; once a
    /// raster has a place they begin where it does, so that its pixels are shown as they are.
    pub(super) fn lay_tiles_anew(&mut self) {
        self.tiles.clear();
        self.division = None;
        // What is asked for names tiles of the old layout, and what is drawn of it must not be taken in.
        self.reader.want_nothing();
        let layers: Vec<LayerId> = self.vectors.keys().copied().collect();
        for layer in layers {
            if let Some(shown) = self.vectors.get_mut(&layer) {
                self.last_number += 1;
                shown.version.file = self.last_number;
            }
            self.draw_vector_anew(layer);
        }
    }

    /// Draws the vector layers anew when the screen has got more or fewer pixels to a point.
    pub(super) fn follow_pixels(&mut self, pixels_per_point: f32) {
        if self.pixels_per_point == pixels_per_point {
            return;
        }
        self.pixels_per_point = pixels_per_point;
        let layers: Vec<LayerId> = self.vectors.keys().copied().collect();
        for layer in layers {
            self.draw_vector_anew(layer);
        }
    }
}
