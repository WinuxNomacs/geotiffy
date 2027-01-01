//! Projects in the window: one opens in place of the map, the map is saved as one, and the window tells whether it has
//! changed since.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{self, Id, Key, Modifiers, Rect, Ui, ViewportCommand};
use geotiffy_core::{
    Area, Arranged, BasemapLayer, Layer, LayerContent, LayerData, LayerId, Listed, LiveOf, Map,
    MissingLayer, MissingLook, PROJECT_ENDING, Project, ProjectGroup, ProjectLayer, ProjectRow,
    ProjectScene, ProjectSplit, ProjectTheme, ProjectViews, RowAt, SecondView, Shade, Style, Theme,
    ThemeLayer,
};

use super::feature_editing::FeatureEdits;
use super::jobs::{self, Job};
use super::view::View;
use super::views::Split;
use super::{App, LayerFile, Leaving, MapView, open_dialog, saving};

/// A project that is about to replace the map.
pub struct Next {
    pub file: PathBuf,
    pub project: Project,
    /// Other computers that its files lie on.
    pub computers: Vec<String>,
    /// Whether the user is being asked about them.
    pub is_asking: bool,
}

/// The project that the map was opened from or saved as.
pub struct Current {
    pub file: PathBuf,
    /// As it was saved, or as its file says, with the styles that the layers really opened in.
    pub saved: Project,
    /// Its file names no coordinate system, so the map takes that of its layers while they open.
    pub follows_layers: bool,
}

/// A layer of a project that waits to be opened.
pub struct Queued {
    pub layer: ProjectLayer,
    /// Why its file is not opened, if it is not.
    pub left_out: Option<String>,
    /// The layer whose place it takes: one whose file was missing.
    pub replaces: Option<LayerId>,
    /// Its place in the project that is being opened, from the top.
    pub place: Option<usize>,
    /// What a live layer is worked out from on the map, once that is known.
    pub live: Option<LiveOf>,
}

/// What saving a project ends in: the file and what was saved, or `None` when no file was chosen.
type Saved = Result<Option<(PathBuf, Project)>, String>;

pub struct Saving {
    pub job: Job<Saved>,
    /// The user has chosen a file, and it is being written.
    pub is_writing: Arc<AtomicBool>,
    /// The map that is saved. Another one may have taken its place since.
    pub map_number: u64,
    /// What to do once it is saved.
    pub then: Option<Leaving>,
}

impl App {
    /// Reads a project, to open it in place of the map once that is allowed.
    pub(super) fn load_project(&mut self, file: PathBuf, context: &egui::Context) {
        let path = file.clone();
        let job = Job::start(context, move || {
            Project::load(&path).map_err(|error| error.to_string())
        });
        self.loading_project = Some((file, job));
    }

    pub(super) fn receive_projects(&mut self, context: &egui::Context) {
        if let Some((file, job)) = self.loading_project.take() {
            match job.result() {
                None => self.loading_project = Some((file, job)),
                Some(Some(Ok(project))) => {
                    self.opened(&file);
                    let computers = project.other_computers(&file);
                    self.next_project = Some(Next {
                        file,
                        project,
                        computers,
                        is_asking: false,
                    });
                    self.leave(Leaving::OpenProject, context);
                }
                Some(Some(Err(message))) => {
                    self.forget(&file);
                    self.messages.push(message);
                }
                Some(None) => {
                    (self.messages).push(format!("Opening {} stopped unexpectedly", file.display()))
                }
            }
        }
        if let Some(saving) = self.saving_project.take() {
            match saving.job.result() {
                None => self.saving_project = Some(saving),
                Some(Some(Ok(Some((file, project))))) => {
                    self.messages.push(self.saved_text(&file));
                    self.opened(&file);
                    let is_same = saving.map_number == self.map_number;
                    if is_same {
                        let saved = project;
                        let follows_layers = false;
                        let current = Current {
                            file,
                            saved,
                            follows_layers,
                        };
                        self.set_project(Some(current), context);
                    }
                    match saving.then {
                        Some(leaving) if is_same => self.leave_at_once(leaving, context),
                        Some(leaving) => self.leave(leaving, context),
                        None => {}
                    }
                }
                Some(Some(Ok(None))) => {}
                Some(Some(Err(message))) => self.messages.push(message),
                Some(None) => {
                    (self.messages).push("Saving the project stopped unexpectedly".into())
                }
            }
        }
    }

    /// A project that nobody is asked about any more, since the user has changed their mind or something could not be saved,
    /// would keep every other file from being opened.
    pub(super) fn give_up_unwanted_project(&mut self) {
        let is_asking = self
            .next_project
            .as_ref()
            .is_some_and(|next| next.is_asking);
        let saving = self.saving_project.as_ref().and_then(|saving| saving.then);
        let pending = [
            self.question,
            self.project_question,
            self.after_saving,
            saving,
        ];
        if !is_asking && !pending.contains(&Some(Leaving::OpenProject)) {
            self.next_project = None;
        }
    }

    /// Whether layers of a project are still to come.
    pub(super) fn is_opening_project(&self) -> bool {
        self.opening_layer.is_some()
            || !self.project_layers.is_empty()
            || !self.waiting_live.is_empty()
    }

    /// Opens the next layer of a project: the one at the bottom first, since each new layer goes on top.
    pub(super) fn open_queued(&mut self, queued: Queued, context: &egui::Context) {
        if let Some(reason) = &queued.left_out {
            let reason = reason.clone();
            self.add_missing(queued, reason);
            return;
        }
        let (path, style, named, tiles) = match &queued.layer.content {
            LayerContent::File {
                file,
                style,
                layer,
                tiles,
            } => (file.clone(), style.clone(), layer.clone(), tiles.clone()),
            LayerContent::Basemap(service) => {
                let data = LayerData::Basemap(Box::new(BasemapLayer {
                    service: service.clone(),
                }));
                let id = self.map.add(queued.layer.name.clone(), data);
                return self.opened_queued(queued, Some(id));
            }
            LayerContent::Vector {
                file,
                style,
                assumed,
                table,
                layer,
            } => {
                let look = Some((style.clone(), assumed.clone()));
                self.open_vector(file.clone(), look, table.clone(), layer.clone(), context);
                self.opening_layer = Some(queued);
                return;
            }
            LayerContent::Live { style, .. } => {
                let style = style.clone();
                return self.open_queued_live(queued, style, context);
            }
        };
        let map = self.crs_for_a_raster();
        let opened = path.clone();
        let job = Job::start(context, move || {
            let file = match tiles {
                Some(tiles) => super::LayerFile::of_tiles(&tiles)?,
                None => super::LayerFile::of(opened, named),
            };
            jobs::open(&file, map.as_ref(), Some(&style))
        });
        self.opening = Some((path, job));
        self.opening_layer = Some(queued);
    }

    /// A live layer of a project is worked out once the layers that it reads are open, and one that cannot be stays in its
    /// place.
    fn open_queued_live(&mut self, mut queued: Queued, style: Style, context: &egui::Context) {
        let live = match queued.live.take().or_else(|| self.live_of_queued(&queued)) {
            Some(live) => live,
            None => return self.waiting_live.push(queued),
        };
        queued.live = Some(live.clone());
        let files = live.sources.iter().map(|(name, source)| {
            let shown = self
                .shown
                .get(source)
                .filter(|shown| shown.position.is_ok());
            shown.map(|shown| shown.file.clone()).ok_or(name)
        });
        let files = match files.collect::<Result<Vec<LayerFile>, &String>>() {
            Ok(files) => files,
            Err(name) => {
                let reason = format!("{name}, which it is worked out from, cannot be shown");
                return self.not_opened(queued, reason);
            }
        };
        let map = self.crs_for_a_raster();
        let name = queued.layer.name.clone();
        let job = Job::start(context, move || {
            jobs::open_live(&live, &name, files, map.as_ref(), Some(&style))
        });
        self.opening = Some((PathBuf::from(&queued.layer.name), job));
        self.opening_layer = Some(queued);
    }

    /// What a live layer of the project being opened reads on the map, once all of it is there.
    fn live_of_queued(&self, queued: &Queued) -> Option<LiveOf> {
        let LayerContent::Live {
            recipe, sources, ..
        } = &queued.layer.content
        else {
            return None;
        };
        let sources = sources.iter().map(|(name, place)| {
            let id = self.project_places.get(place)?;
            Some((name.clone(), *id))
        });
        Some(LiveOf {
            recipe: recipe.clone(),
            sources: sources.collect::<Option<_>>()?,
        })
    }

    /// Live layers that wait for what can no longer come are kept in their places.
    pub(super) fn give_up_waiting_live(&mut self) {
        for queued in std::mem::take(&mut self.waiting_live) {
            let reason = "A layer that it is worked out from is not on the map".to_owned();
            self.add_missing(queued, reason);
        }
    }

    /// Gives a layer that has just been added what the project says about it.
    pub(super) fn opened_queued(&mut self, queued: Queued, added: Option<LayerId>) {
        let id = match added {
            Some(id) => id,
            None => return,
        };
        if let Some(layer) = self.map.layer_mut(id) {
            layer.name.clone_from(&queued.layer.name);
            layer.is_visible = queued.layer.is_visible;
            layer.opacity = queued.layer.opacity;
            layer.scales = queued.layer.scales;
            layer.heights_from = queued.layer.heights_from;
            if let (LayerData::Raster(raster), Some(live)) = (&mut layer.data, &queued.live) {
                raster.live = Some(live.clone());
            }
        }
        if let Some(live) = &queued.live {
            let followed = self.versions_of(live);
            if let Some(shown) = self.shown.get_mut(&id) {
                shown.followed = followed;
            }
        }
        if let Some(missing) = queued.replaces {
            // In its place, in its group.
            let above = geotiffy_core::MoveTo::Above(Listed::Layer(missing));
            self.map.move_row(Listed::Layer(id), above);
            let shade = self.map.layer(missing).and_then(|it| it.shade);
            if let Some(layer) = self.map.layer_mut(id) {
                layer.shade = shade;
            }
            for (waiting, ..) in &mut self.waiting_shades {
                if *waiting == missing {
                    *waiting = id;
                }
            }
            // Live layers read the one that takes its place, and those that could not be worked out try again. What it shaded
            // is shaded by the other, before removing it lets go of that.
            self.map.replace_source(missing, id);
            // The layouts, for their atlases and for what their legends leave out.
            let replace = |layer| Some(if layer == missing { id } else { layer });
            for layout in &mut self.layouts {
                *layout = layout.clone().with_layers(replace);
            }
            self.designer.replace_layer(replace);
            self.map.remove(missing);
            for kept in self.project_places.values_mut() {
                if *kept == missing {
                    *kept = id;
                }
            }
            self.work_out_missing_live();
        } else if let Some(place) = queued.place {
            // Below those of the project above it that are open already, as a live layer that waited is.
            let above = (self.project_places.iter())
                .filter(|&(other, layer)| *other < place && self.map.layer(*layer).is_some())
                .count();
            self.map.move_to(id, above);
            self.project_places.insert(place, id);
            self.arrange_as_project();
            if let Some((heights, shade)) = queued.layer.shade {
                self.waiting_shades.push((id, heights, shade));
            }
            self.shade_waiting();
            let (ready, waiting): (Vec<Queued>, Vec<Queued>) =
                std::mem::take(&mut self.waiting_live)
                    .into_iter()
                    .partition(|queued| self.live_of_queued(queued).is_some());
            self.waiting_live = waiting;
            for queued in ready {
                self.project_layers.push_front(queued);
            }
        }
        // Its style may have been replaced, which is no change by the user.
        let content = self.map.layer(id).and_then(content);
        if let (Some(place), Some((content, _)), Some(current)) =
            (queued.place, content, &mut self.project)
            && let Some(layer) = current.saved.layers.get_mut(place)
        {
            match (content, &mut layer.content) {
                // What it reads stays as the project says.
                (LayerContent::Live { style, .. }, LayerContent::Live { style: kept, .. }) => {
                    *kept = style;
                }
                (content, kept) => *kept = content,
            }
            let crs = &mut current.saved.crs;
            // A project that names no coordinate system has that of its layers, which is settled once all are open: a
            // raster replaces what a vector layer below it set.
            if current.follows_layers {
                *crs = self.map.crs().cloned();
            }
        }
    }

    /// The ground of a project that is being opened, once it is on the map.
    pub(super) fn take_waiting_ground(&mut self) {
        let Some(place) = self.waiting_ground else {
            return;
        };
        let layer = self.project_places.get(&place).copied();
        if layer.is_some() || !self.is_opening_project() {
            self.waiting_ground = None;
            self.ground.say(layer);
        }
    }

    /// The map of a project is seen in 3D, as it was saved, once the layer of the heights is on it. Without a graphics card,
    /// or when that layer cannot be opened, it stays flat.
    pub(super) fn start_waiting_scene(&mut self) {
        self.start_waiting_scene_here();
        if self.second.is_none() {
            self.waiting_other_scene = None;
        }
        if self.waiting_other_scene.is_some() {
            // The second view's, as `here`.
            self.swap_views();
            std::mem::swap(&mut self.waiting_scene, &mut self.waiting_other_scene);
            self.start_waiting_scene_here();
            std::mem::swap(&mut self.waiting_scene, &mut self.waiting_other_scene);
            self.swap_views();
        }
    }

    fn start_waiting_scene_here(&mut self) {
        let Some(waiting) = self.waiting_scene else {
            return;
        };
        let layer = self.project_places.get(&waiting.heights).copied();
        let is_ready = layer.is_some_and(|layer| self.height_layers().contains(&layer));
        if !is_ready && self.is_opening_project() {
            return;
        }
        self.waiting_scene = None;
        let reason = match (layer, is_ready, self.scene_card.is_some()) {
            (Some(layer), true, true) => {
                self.start_scene(layer);
                self.ground.keep(layer);
                if let Some(scene) = &mut self.here.scene {
                    scene.place_camera(waiting.camera);
                    scene.ground.exaggeration = waiting.exaggeration;
                    scene.is_lit = waiting.is_lit;
                }
                return;
            }
            (_, _, false) => "needs a graphics card that Geotiffy draws with",
            _ => "takes its heights from a layer that cannot be shown",
        };
        (self.messages).push(format!("The project opens in 2D: its 3D view {reason}."));
    }

    /// Layers of the project are shaded once their heights are on the map.
    fn shade_waiting(&mut self) {
        let places = &self.project_places;
        let (ready, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waiting_shades)
            .into_iter()
            .partition(|(_, heights, _)| places.contains_key(heights));
        self.waiting_shades = waiting;
        for (layer, heights, shade) in ready {
            let heights = self.project_places[&heights];
            if let Some(layer) = self.map.layer_mut(layer) {
                layer.shade = Some((heights, shade));
            }
        }
    }

    /// Live layers that could not be worked out are tried again once all that they read is shown.
    fn work_out_missing_live(&mut self) {
        let lives = self
            .map
            .layers()
            .iter()
            .filter_map(|layer| match &layer.data {
                LayerData::Missing(missing) => match &missing.look {
                    MissingLook::Live { live, style } => Some((layer, live, style)),
                    _ => None,
                },
                _ => None,
            });
        let is_shown = |source: &LayerId| {
            self.shown
                .get(source)
                .is_some_and(|shown| shown.position.is_ok())
        };
        let queued: Vec<LayerId> = (self.project_layers.iter().chain(&self.opening_layer))
            .filter_map(|queued| queued.replaces)
            .collect();
        let ready = lives.filter(|(layer, live, _)| {
            !queued.contains(&layer.id()) && live.sources.iter().all(|(_, source)| is_shown(source))
        });
        let ready: Vec<Queued> = ready
            .map(|(layer, live, style)| Queued {
                layer: ProjectLayer {
                    scales: layer.scales,
                    heights_from: layer.heights_from,
                    shade: None,
                    name: layer.name.clone(),
                    is_visible: layer.is_visible,
                    opacity: layer.opacity,
                    content: LayerContent::Live {
                        recipe: live.recipe.clone(),
                        sources: Vec::new(),
                        style: style.clone(),
                    },
                },
                left_out: None,
                replaces: Some(layer.id()),
                place: None,
                live: Some(live.clone()),
            })
            .collect();
        self.project_layers.extend(ready);
    }

    /// A layer of a project whose file could not be opened stays in its place as a missing one. A file that was chosen
    /// for a missing layer and is not what the layer shows leaves that layer as it was, with the name it had.
    pub(super) fn not_opened(&mut self, queued: Queued, reason: String) {
        match queued.replaces {
            Some(_) => self.messages.push(reason),
            None => self.add_missing(queued, reason),
        }
    }

    /// Keeps a layer whose file cannot be opened in its place, with its style, until its file is found.
    pub(super) fn add_missing(&mut self, queued: Queued, reason: String) {
        let data = match &queued.layer.content {
            LayerContent::File {
                file,
                style,
                layer,
                tiles,
            } => LayerData::Missing(Box::new(MissingLayer {
                file: file.clone(),
                look: MissingLook::Raster {
                    style: style.clone(),
                    layer: layer.clone(),
                    tiles: tiles.clone(),
                },
                reason,
            })),
            LayerContent::Vector {
                file,
                style,
                assumed,
                table,
                layer,
            } => LayerData::Missing(Box::new(MissingLayer {
                file: file.clone(),
                look: MissingLook::Vector {
                    style: style.clone(),
                    assumed: assumed.clone(),
                    table: table.clone(),
                    layer: layer.clone(),
                },
                reason,
            })),
            LayerContent::Basemap(service) => LayerData::Basemap(Box::new(BasemapLayer {
                service: service.clone(),
            })),
            LayerContent::Live { style, .. } => {
                let Some(live) = queued.live.clone().or_else(|| self.live_of_queued(&queued))
                else {
                    let name = &queued.layer.name;
                    return (self.messages).push(format!("{name} cannot be shown: {reason}."));
                };
                LayerData::Missing(Box::new(MissingLayer {
                    file: PathBuf::new(),
                    look: MissingLook::Live {
                        live,
                        style: style.clone(),
                    },
                    reason,
                }))
            }
        };
        let id = self.map.add(queued.layer.name.clone(), data);
        self.opened_queued(queued, Some(id));
    }

    /// Asks for the file of a layer that is missing.
    pub(super) fn find_file(
        &mut self,
        layer: LayerId,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let is_vector = |layer: &Layer| match &layer.data {
            LayerData::Missing(missing) => matches!(missing.look, MissingLook::Vector { .. }),
            _ => false,
        };
        let is_folder = (self.map.layer(layer)).is_some_and(|layer| match &layer.data {
            LayerData::Missing(missing) => is_folder_of_tiles(&missing.look),
            _ => false,
        });
        let (kind, endings) = match self.map.layer(layer).is_some_and(is_vector) {
            true => ("Vector files", vector_endings()),
            false => ("Rasters", raster_endings()),
        };
        let mut dialog = rfd::FileDialog::new()
            .add_filter(kind, &endings)
            .add_filter("All files", &["*"]);
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let folders = self.folders.clone();
        self.find_file_with(layer, context, move || {
            if is_folder {
                return open_dialog::ask_for_folder(dialog, "Find the folder", &folders);
            }
            Ok(open_dialog::ask(dialog, "Find the file", &folders)?
                .into_iter()
                .next())
        });
    }

    /// `ask` gives the file that the user chose, or `None`.
    pub(super) fn find_file_with(
        &mut self,
        layer: LayerId,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        self.finding_file = Some((layer, Job::start(context, ask)));
    }

    pub(super) fn receive_found_file(&mut self) {
        let Some((layer, job)) = self.finding_file.take() else {
            return;
        };
        let file = match job.result() {
            None => return self.finding_file = Some((layer, job)),
            Some(Some(Ok(Some(file)))) => file,
            Some(Some(Ok(None))) => return,
            Some(Some(Err(message))) => return self.messages.push(message),
            Some(None) => {
                return self
                    .messages
                    .push("The file dialog stopped unexpectedly".into());
            }
        };
        let Some(found) = self.map.layer(layer) else {
            return;
        };
        let LayerData::Missing(missing) = &found.data else {
            return;
        };
        if matches!(missing.look, MissingLook::Live { .. }) {
            return;
        }
        let queued = Queued {
            layer: ProjectLayer {
                scales: found.scales,
                heights_from: found.heights_from,
                shade: None,
                name: found.name.clone(),
                is_visible: found.is_visible,
                opacity: found.opacity,
                content: match &missing.look {
                    MissingLook::Raster {
                        style,
                        layer,
                        tiles,
                    } => LayerContent::File {
                        // The same names, in the folder that was found.
                        tiles: tiles.as_ref().map(|tiles| {
                            let names = tiles
                                .iter()
                                .map(|it| it.strip_prefix(&missing.file).unwrap_or(it));
                            names.map(|name| file.join(name)).collect()
                        }),
                        file,
                        style: style.clone(),
                        layer: layer.clone(),
                    },
                    MissingLook::Vector {
                        style,
                        assumed,
                        table,
                        layer,
                    } => LayerContent::Vector {
                        file,
                        style: style.clone(),
                        assumed: assumed.clone(),
                        table: table.clone(),
                        layer: layer.clone(),
                    },
                    MissingLook::Live { .. } => return,
                },
            },
            left_out: None,
            replaces: Some(layer),
            place: None,
            live: None,
        };
        self.project_layers.push_front(queued);
    }

    /// The map as a project. A live layer is kept with all that it reads.
    pub(super) fn current_project(&self) -> Project {
        let mut entries: Vec<Entry> = Vec::new();
        // Those that are still to come go on top, the last one uppermost.
        let coming = (self.project_layers.iter().rev())
            .chain(&self.opening_layer)
            .chain(&self.waiting_live);
        for queued in coming.filter(|queued| queued.replaces.is_none()) {
            let reads = match (&queued.live, &queued.layer.content) {
                (Some(live), _) => Some(on_the_map(live)),
                (None, LayerContent::Live { sources, .. }) => Some(
                    (sources.iter())
                        .map(|(name, place)| (name.clone(), Read::Place(*place)))
                        .collect(),
                ),
                _ => None,
            };
            entries.push(Entry {
                id: None,
                place: queued.place,
                layer: queued.layer.clone(),
                reads,
                shade: (queued.layer.shade).map(|(place, shade)| (Read::Place(place), shade)),
            });
        }
        let layers = self.map.layers().iter();
        for layer in layers.filter(|it| !self.guide.is_marks(it.id())) {
            let Some((mut content, live)) = content(layer) else {
                continue;
            };
            let id = layer.id();
            if let (LayerContent::File { tiles, .. }, Some(shown)) =
                (&mut content, self.shown.get(&id))
            {
                *tiles = shown.file.tiles();
            }
            entries.push(Entry {
                id: Some(id),
                place: (self.project_places.iter())
                    .find_map(|(place, other)| (*other == id).then_some(*place)),
                layer: ProjectLayer {
                    scales: layer.scales,
                    heights_from: layer.heights_from,
                    shade: None,
                    name: layer.name.clone(),
                    is_visible: layer.is_visible,
                    opacity: layer.opacity,
                    content,
                },
                reads: live.map(on_the_map),
                shade: layer
                    .shade
                    .map(|(heights, shade)| (Read::Layer(heights), shade)),
            });
        }
        // A live layer that waited for those above it is opened after them.
        if self.is_opening_project() && entries.iter().all(|entry| entry.place.is_some()) {
            entries.sort_by_key(|entry| entry.place);
        }
        let find = |entries: &[Entry], read: &Read| {
            entries.iter().position(|entry| match read {
                Read::Layer(id) => entry.id == Some(*id),
                Read::Place(place) => entry.place == Some(*place),
            })
        };
        while let Some(unread) = entries.iter().position(|entry| {
            (entry.reads.iter().flatten()).any(|(_, read)| find(&entries, read).is_none())
        }) {
            entries.remove(unread);
        }
        let places: Vec<Option<Vec<(String, usize)>>> = (entries.iter())
            .map(|entry| {
                let reads = entry.reads.as_ref()?.iter();
                let places = reads.map(|(name, read)| {
                    (name.clone(), find(&entries, read).expect("each is found"))
                });
                Some(places.collect())
            })
            .collect();
        // Those whose heights are not kept are kept unshaded.
        let shades: Vec<Option<(usize, Shade)>> = (entries.iter())
            .map(|entry| {
                let (heights, shade) = entry.shade.as_ref()?;
                Some((find(&entries, heights)?, *shade))
            })
            .collect();
        // The 3D view of each, or that of the project while it opens, with the place its heights have now.
        let (first, second) = self.views_in_order();
        let other_is_here = second.is_some_and(|second| std::ptr::eq(second, &self.here));
        let (waiting, other_waiting) = match other_is_here {
            true => (&self.waiting_other_scene, &self.waiting_scene),
            false => (&self.waiting_scene, &self.waiting_other_scene),
        };
        let scene_of = |view: &MapView, waiting: &Option<ProjectScene>| match (&view.scene, waiting)
        {
            (Some(scene), _) => {
                (find(&entries, &Read::Layer(scene.layer))).map(|heights| ProjectScene {
                    heights,
                    camera: scene.camera,
                    exaggeration: scene.ground.exaggeration,
                    is_lit: scene.is_lit,
                })
            }
            (None, Some(waiting)) => {
                (find(&entries, &Read::Place(waiting.heights))).map(|heights| ProjectScene {
                    heights,
                    ..*waiting
                })
            }
            (None, None) => None,
        };
        let scene = scene_of(first, waiting);
        let place = |view: &MapView| view.view.map(|it| it.area(view.canvas));
        let views = ProjectViews {
            theme: first.theme.clone().filter(|_| second.is_some()),
            second: (self.second.as_ref())
                .zip(second)
                .map(|(split, other)| SecondView {
                    split: match split.split {
                        Split::Beside => ProjectSplit::Beside,
                        Split::Below => ProjectSplit::Below,
                    },
                    share: split.share,
                    follows: split.follows,
                    view: place(other),
                    scene: scene_of(other, other_waiting),
                    theme: other.theme.clone(),
                }),
        };
        let mut arranged = match self.is_opening_project() {
            // Its groups and themes name the layers by their places in it.
            true => (self.project.as_ref())
                .filter(|current| current.saved.layers.len() == entries.len())
                .map(|current| current.saved.arranged.clone())
                .unwrap_or_default(),
            false => arranged_of(&self.map, &self.layouts, &entries),
        };
        if !self.is_opening_project() {
            let said = self.ground.said();
            arranged.ground = said.and_then(|layer| find(&entries, &Read::Layer(layer)));
        }
        arranged.bookmarks = self.bookmarks.clone();
        arranged.findings = self.findings.file().map(Path::to_owned);
        arranged.decorations = self.decorating.decorations.clone();
        let layers = entries.into_iter().zip(places).zip(shades);
        let layers = layers.map(|((entry, places), shade)| {
            let mut layer = entry.layer;
            layer.shade = shade;
            if let (LayerContent::Live { sources, .. }, Some(places)) = (&mut layer.content, places)
            {
                *sources = places;
            }
            layer
        });
        Project {
            arranged,
            scene,
            crs: self.map.crs().cloned(),
            view: place(first),
            layers: layers.collect(),
            views,
        }
    }

    /// The first view, on the left or at the top, and the second, if any.
    pub(super) fn views_in_order(&self) -> (&MapView, Option<&MapView>) {
        match &self.second {
            Some(second) if second.first != self.here.number => (&second.other, Some(&self.here)),
            Some(second) => (&self.here, Some(&second.other)),
            None => (&self.here, None),
        }
    }

    /// The views of a project that opens: the first one is `here`, which shows the project's place.
    fn open_views(&mut self, views: &ProjectViews, place: Option<Area>) {
        let Some(saved) = &views.second else {
            return;
        };
        let window = self.here.canvas;
        self.split(match saved.split {
            ProjectSplit::Beside => Split::Beside,
            ProjectSplit::Below => Split::Below,
        });
        let Some(second) = &mut self.second else {
            return;
        };
        second.share = saved.share;
        second.follows = saved.follows;
        let places = second.places(window);
        let view_in = |area: Area, place: Rect| View {
            centre: area.centre(),
            scale: (area.width() / f64::from(place.width().max(1.0)))
                .max(area.height() / f64::from(place.height().max(1.0))),
        };
        second.other.view = saved.view.map(|area| view_in(area, places[1]));
        second.other.theme = saved.theme.clone();
        self.here.view = place.map(|area| view_in(area, places[0]));
        self.here.theme = views.theme.clone();
        self.waiting_other_scene = saved.scene;
    }

    /// Whether the map differs from the project it was opened from or saved as. Moving the view is no change, and neither
    /// are ranges found again for what the map shows.
    pub(super) fn project_has_changes(&self) -> bool {
        let Some(Current { saved, .. }) = &self.project else {
            return false;
        };
        let now = self.current_project();
        let is_same = |(one, other): (&ProjectLayer, &ProjectLayer)| {
            let is_same_content = match (&one.content, &other.content) {
                (
                    LayerContent::File { file, style, .. },
                    LayerContent::File {
                        file: other_file,
                        style: other_style,
                        ..
                    },
                ) => file == other_file && looks_alike(style, other_style),
                // With another key it is still the same service.
                (LayerContent::Basemap(one), LayerContent::Basemap(other)) => one.is_same(other),
                (LayerContent::Vector { .. }, LayerContent::Vector { .. }) => {
                    one.content == other.content
                }
                (
                    LayerContent::Live {
                        recipe,
                        sources,
                        style,
                    },
                    LayerContent::Live {
                        recipe: other_recipe,
                        sources: other_sources,
                        style: other_style,
                    },
                ) => {
                    recipe == other_recipe
                        && sources == other_sources
                        && looks_alike(style, other_style)
                }
                _ => false,
            };
            is_same_content
                && one.shade == other.shade
                && one.name == other.name
                && one.is_visible == other.is_visible
                && one.opacity == other.opacity
                && one.scales == other.scales
                && one.heights_from == other.heights_from
        };
        // Folding a group is no change, as moving the view is not.
        let unfolded = |arranged: &Arranged| {
            let mut arranged = arranged.clone();
            arranged
                .groups
                .iter_mut()
                .for_each(|group| group.is_open = true);
            arranged
        };
        now.crs != saved.crs
            || unfolded(&now.arranged) != unfolded(&saved.arranged)
            || now.layers.len() != saved.layers.len()
            || !now.layers.iter().zip(&saved.layers).all(is_same)
    }

    /// Saves the map as its project, or asks where to when it has none.
    pub(super) fn can_save_project(&self) -> bool {
        !self.map.layers().is_empty() && self.saving_project.is_none() && !self.is_opening_project()
    }

    /// Saves the project when these keys are pressed, unless a page over the window waits for an answer.
    pub(super) fn save_project_by_key(
        &mut self,
        is_new: bool,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let keys = match is_new {
            true => Modifiers::COMMAND | Modifiers::SHIFT,
            false => Modifiers::COMMAND,
        };
        let is_covered = context.memory(|memory| memory.top_modal_layer().is_some());
        if !is_covered
            && context.input_mut(|input| input.consume_key(keys, Key::S))
            && self.can_save_project()
        {
            self.save_project(is_new, None, context, frame);
        }
    }

    pub(super) fn save_project(
        &mut self,
        is_new: bool,
        then: Option<Leaving>,
        context: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        if let (false, Some(current)) = (is_new, &self.project) {
            let file = current.file.clone();
            return self.save_project_with(then, context, move || Ok(Some((file, true))));
        }
        let name = self.suggested_project_name();
        let mut dialog = rfd::FileDialog::new()
            .add_filter("Projects", &[PROJECT_ENDING])
            .set_file_name(name);
        if let Some(frame) = frame {
            dialog = dialog.set_parent(frame);
        }
        let folders = self.folders.clone();
        self.save_project_with(then, context, move || {
            let chosen = open_dialog::ask_where_to_save(dialog, "Save the project", &folders)?;
            Ok(chosen.map(saving::project_name))
        });
    }

    /// The name it has, or else that of the raster at the bottom.
    pub(super) fn suggested_project_name(&self) -> String {
        let name = match &self.project {
            Some(current) => (current.file.file_name()).map(|it| it.to_string_lossy().into_owned()),
            None => {
                let is_file = |data: &LayerData| !matches!(data, LayerData::Basemap(_));
                let mut layers = self.map.layers().iter().rev();
                let lowest = layers.find(|layer| is_file(&layer.data));
                lowest.map(|layer| saving::possible_name(&layer.name))
            }
        };
        name.unwrap_or_else(|| "map".into())
    }

    /// `ask` gives the file to save in and whether it may replace one, or `None` when the user chose none.
    pub(super) fn save_project_with(
        &mut self,
        then: Option<Leaving>,
        context: &egui::Context,
        ask: impl FnOnce() -> Result<Option<(PathBuf, bool)>, String> + Send + 'static,
    ) {
        if self.saving_project.is_some() || self.is_opening_project() {
            return;
        }
        let project = self.current_project();
        let is_writing = Arc::new(AtomicBool::new(false));
        let writing = is_writing.clone();
        let job = Job::start(context, move || {
            let Some((file, overwrite)) = ask()? else {
                return Ok(None);
            };
            writing.store(true, Ordering::Relaxed);
            project
                .save(&file, overwrite)
                .map_err(|error| error.to_string())?;
            Ok(Some((file, project)))
        });
        self.saving_project = Some(Saving {
            job,
            is_writing,
            map_number: self.map_number,
            then,
        });
    }

    /// Whether a layer has edits that its file does not hold, also when another file does.
    pub(super) fn is_ahead_of_its_file(&self, layer: LayerId) -> bool {
        let edits = || self.vectors.get(&layer)?.edits.as_ref();
        self.editing.mark(layer).is_some() || edits().is_some_and(FeatureEdits::has_unsaved)
    }

    /// What is made from the files of the map, as "Pages" are, lacks these edits. `None` when there are none.
    pub(super) fn lacking_edits(&self, what: &str) -> Option<String> {
        let edited: Vec<&str> = (self.map.layers().iter())
            .filter(|layer| !self.guide.is_marks(layer.id()))
            .filter(|layer| self.is_ahead_of_its_file(layer.id()))
            .map(|layer| layer.name.as_str())
            .collect();
        (!edited.is_empty()).then(|| {
            format!(
                "{what} show the files as they are saved. Not in them yet: the edits of {}.",
                edited.join(", ")
            )
        })
    }

    fn saved_text(&self, file: &Path) -> String {
        let edited: Vec<&str> = (self.map.layers().iter())
            .filter(|layer| !self.guide.is_marks(layer.id()))
            .filter(|layer| {
                self.editing.is_at_risk(layer.id()) || self.features_at_risk(layer.id())
            })
            .map(|layer| layer.name.as_str())
            .collect();
        let saved = format!("Saved the project {}.", file.display());
        match &edited[..] {
            [] => saved,
            [name] => format!(
                "{saved} The edits of {name} are not saved: the project names its file as it is on the disk."
            ),
            names => format!(
                "{saved} The edits of {} are not saved: the project names their files as they are on the disk.",
                names.join(", ")
            ),
        }
    }

    /// Empties the map, and forgets the project.
    pub(super) fn new_map(&mut self, context: &egui::Context) {
        self.project_layers.clear();
        self.waiting_live.clear();
        self.making_live.clear();
        self.project_places.clear();
        self.waiting_shades.clear();
        self.waiting_scene = None;
        self.waiting_other_scene = None;
        self.waiting_ground = None;
        self.findings.close();
        self.here.scene = None;
        // A new map starts in one view.
        if let Some(other) = self.second.as_ref().map(|second| second.other.number) {
            self.close_view(other, context);
        }
        self.layers_waiting.clear();
        self.is_whole_view_waiting = false;
        self.basemaps.forget_question();
        self.opening = None;
        self.give_up_vector();
        self.opening_layer = None;
        self.moving = None;
        self.map_number += 1;
        let layers: Vec<LayerId> = self.map.layers().iter().map(|layer| layer.id()).collect();
        for layer in layers {
            self.remove(layer);
        }
        let groups: Vec<_> = self.map.groups().map(|group| group.id()).collect();
        for group in groups {
            self.map.remove_group(group);
        }
        self.project_groups.clear();
        self.map.set_themes(Vec::new());
        self.bookmarks.clear();
        self.bookmark_renaming = None;
        self.layouts.clear();
        self.designer.forget();
        self.decorating.set(Default::default());
        self.set_project(None, context);
    }

    /// Opens the project in place of the map. Files on other computers are left out unless `may_connect`.
    pub(super) fn replace_map(&mut self, next: Next, may_connect: bool, context: &egui::Context) {
        self.new_map(context);
        self.map.set_crs(next.project.crs.clone());
        self.ask_about_basemaps_of(&next.project);
        let size = self.here.canvas.size();
        self.here.view = (next.project.view).map(|area| {
            let across = area.width() / f64::from(size.x.max(1.0));
            let down = area.height() / f64::from(size.y.max(1.0));
            View {
                centre: area.centre(),
                scale: across.max(down),
            }
        });
        let computers: Vec<String> = match may_connect {
            true => Vec::new(),
            false => next
                .computers
                .iter()
                .map(|name| name.to_lowercase())
                .collect(),
        };
        let saved = next.project.clone();
        self.bookmarks = saved.arranged.bookmarks.clone();
        self.decorating.set(saved.arranged.decorations.clone());
        self.waiting_scene = next.project.scene;
        self.waiting_ground = saved.arranged.ground;
        if let Some(file) = &saved.arranged.findings {
            self.findings.open(file);
            self.panels[super::FINDINGS].is_open = true;
        }
        self.open_views(&saved.views, saved.view);
        // Empty at first: the layers go into them as they open.
        for group in &saved.arranged.groups {
            let id = self.map.add_group(group.name.clone());
            if let Some(made) = self.map.group_mut(id) {
                made.is_open = group.is_open;
            }
            self.map.show_group(id, group.is_visible);
            self.project_groups.push(id);
        }
        for (place, layer) in next.project.layers.into_iter().enumerate().rev() {
            let is_far =
                (layer.computer()).is_some_and(|name| computers.contains(&name.to_lowercase()));
            let left_out =
                is_far.then(|| "It lies on another computer, and was left out.".to_owned());
            self.project_layers.push_back(Queued {
                layer,
                left_out,
                replaces: None,
                place: Some(place),
                live: None,
            });
        }
        let file = next.file;
        let follows_layers = saved.crs.is_none();
        let current = Current {
            file,
            saved,
            follows_layers,
        };
        self.set_project(Some(current), context);
        self.arrange_as_project();
    }

    /// Groups the layers of the project being opened as it does, those that are open so far, below any others.
    fn arrange_as_project(&mut self) {
        self.themes_as_project();
        self.layouts_as_project();
        let Some(current) = &self.project else {
            return;
        };
        if self.project_groups.is_empty() {
            return;
        }
        let mut rows = Vec::new();
        for row in &current.saved.arranged.rows {
            let listed = match row.is_group {
                true => (self.project_groups.get(row.place))
                    .filter(|id| self.map.group(**id).is_some())
                    .map(|id| Listed::Group(*id)),
                false => (self.project_places.get(&row.place))
                    .filter(|id| self.map.layer(**id).is_some())
                    .map(|id| Listed::Layer(*id)),
            };
            if let Some(listed) = listed {
                rows.push(RowAt {
                    row: listed,
                    depth: row.depth,
                });
            }
        }
        let others = (self.map.rows().iter())
            .filter(|at| !rows.iter().any(|row| row.row == at.row))
            .map(|at| RowAt {
                row: at.row,
                depth: 0,
            });
        let rows: Vec<RowAt> = others.collect::<Vec<_>>().into_iter().chain(rows).collect();
        self.map.set_rows(rows);
    }

    /// The map themes of the project being opened, with its layers and groups that are open so far.
    fn themes_as_project(&mut self) {
        let Some(current) = &self.project else {
            return;
        };
        let themes = current.saved.arranged.themes.iter().map(|theme| {
            let layers = theme.layers.iter().filter_map(|kept| {
                Some(ThemeLayer {
                    layer: *self.project_places.get(&kept.layer)?,
                    is_visible: kept.is_visible,
                    opacity: kept.opacity,
                    style: kept.style.clone(),
                })
            });
            let groups = (theme.groups.iter())
                .filter_map(|(group, shown)| Some((*self.project_groups.get(*group)?, *shown)));
            Theme {
                name: theme.name.clone(),
                layers: layers.collect(),
                groups: groups.collect(),
            }
        });
        let themes = themes.collect();
        self.map.set_themes(themes);
    }

    /// The layouts of the project being opened, whose legends leave out those of its layers that are open so far.
    fn layouts_as_project(&mut self) {
        let Some(current) = &self.project else {
            return;
        };
        let places = &self.project_places;
        let layouts = (current.saved.arranged.layouts.iter()).map(|layout| {
            layout
                .clone()
                .with_layers(|place| places.get(&place).copied())
        });
        self.layouts = layouts.collect();
        self.designer.forget();
    }

    fn set_project(&mut self, project: Option<Current>, context: &egui::Context) {
        let title = match &project {
            Some(current) => {
                let name = current.file.file_stem().unwrap_or_default();
                format!("{} - Geotiffy", name.to_string_lossy())
            }
            None => "Geotiffy".into(),
        };
        context.send_viewport_cmd(ViewportCommand::Title(title));
        self.project = project;
    }

    /// The questions about a project: whether to save its changes, and whether to open files on other computers.
    pub(super) fn ask_about_project(&mut self, context: &egui::Context) {
        if let Some(leaving) = self.project_question {
            self.ask_to_save_project(leaving, context);
        }
        let Some(next) = self.next_project.as_mut().filter(|next| next.is_asking) else {
            return;
        };
        let text = format!(
            "This project names files on other computers: {}. When a file there is opened, Windows offers that computer \
             your login. Open the files on them only if you trust the project.",
            next.computers.join(", ")
        );
        let modal = egui::Modal::new(Id::unique("other computers")).show(context, |ui| {
            ui.set_width(360.0);
            ui.add(egui::Label::new(text).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Open them").clicked() {
                    Some(true)
                } else if ui.button("Leave them out").clicked() {
                    Some(false)
                } else {
                    None
                }
            })
            .inner
        });
        let answer = match modal.inner {
            Some(answer) => answer,
            // As if the user chose to leave them out: nothing connects without a yes.
            None if modal.should_close() => false,
            None => return,
        };
        if let Some(next) = self.next_project.take() {
            self.replace_map(next, answer, context);
        }
    }

    fn ask_to_save_project(&mut self, leaving: Leaving, context: &egui::Context) {
        let name = (self.project.as_ref())
            .and_then(|current| current.file.file_stem())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let without = match leaving {
            Leaving::Close => "Close without saving",
            Leaving::New => "Empty the map without saving",
            _ => "Open without saving",
        };
        let can_save = self.saving_project.is_none() && !self.is_opening_project();
        let text = format!("The project {name} has changes that are not saved.");
        let modal = egui::Modal::new(Id::unique("unsaved project")).show(context, |ui| {
            ui.set_width(340.0);
            ui.add(egui::Label::new(text).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui: &mut Ui| {
                if ui
                    .add_enabled(can_save, egui::Button::new("Save the project"))
                    .on_disabled_hover_text("Not possible while it is being saved or opened")
                    .clicked()
                {
                    Some(true)
                } else if ui.button(without).clicked() {
                    Some(false)
                } else {
                    if ui.button("Cancel").clicked() {
                        ui.close();
                    }
                    None
                }
            })
            .inner
        });
        match modal.inner {
            Some(true) => {
                self.project_question = None;
                self.save_project(false, Some(leaving), context, None);
            }
            Some(false) => {
                self.project_question = None;
                self.finish_leaving(leaving, context);
            }
            None if modal.should_close() => self.project_question = None,
            None => {}
        }
    }

    /// Empties the map, opens a project or closes the window, once nothing is lost with it or the user agrees.
    pub(super) fn finish_leaving(&mut self, leaving: Leaving, context: &egui::Context) {
        match leaving {
            Leaving::Close => {
                self.may_close = true;
                context.send_viewport_cmd(ViewportCommand::Close);
            }
            Leaving::New => self.new_map(context),
            Leaving::OpenProject => {
                let Some(next) = self.next_project.as_mut() else {
                    return;
                };
                if next.computers.is_empty() {
                    if let Some(next) = self.next_project.take() {
                        self.replace_map(next, false, context);
                    }
                } else {
                    next.is_asking = true;
                }
            }
            Leaving::Remove(_) | Leaving::RemoveGroup(_) | Leaving::Reload(_) => {}
        }
    }
}

/// A layer of the map as a project has it, with what a live layer reads, by the places of those layers in the project.
struct Entry {
    /// On the map.
    id: Option<LayerId>,
    /// In the project being opened, or that was opened last.
    place: Option<usize>,
    layer: ProjectLayer,
    reads: Option<Vec<(String, Read)>>,
    /// The layer whose heights shade it.
    shade: Option<(Read, Shade)>,
}

/// A layer that a live one reads.
enum Read {
    Layer(LayerId),
    /// In the project being opened, for a layer that is still to come.
    Place(usize),
}

fn on_the_map(live: &LiveOf) -> Vec<(String, Read)> {
    (live.sources.iter())
        .map(|(name, source)| (name.clone(), Read::Layer(*source)))
        .collect()
}

/// Whether a layer that cannot be shown is made of the tiles of a folder.
pub(super) fn is_folder_of_tiles(look: &MissingLook) -> bool {
    matches!(look, MissingLook::Raster { tiles: Some(_), .. })
}

/// What a project says about the data of a layer, with what a live layer reads. Its sources are left to the caller, who
/// knows their places.
fn content(layer: &Layer) -> Option<(LayerContent, Option<&LiveOf>)> {
    let file = |file: &Path, style: &Style, layer: &Option<String>| LayerContent::File {
        tiles: None,
        file: file.to_owned(),
        style: style.clone(),
        layer: layer.clone(),
    };
    let live = |live: &LiveOf, style: &Style| LayerContent::Live {
        recipe: live.recipe.clone(),
        sources: Vec::new(),
        style: style.clone(),
    };
    let content = match &layer.data {
        LayerData::Raster(raster) => match &raster.live {
            Some(of) => return Some((live(of, &raster.style), Some(of))),
            None => file(&raster.info.path, &raster.style, &raster.info.layer),
        },
        LayerData::Missing(missing) => match &missing.look {
            MissingLook::Live { live: of, style } => return Some((live(of, style), Some(of))),
            MissingLook::Raster {
                style,
                layer,
                tiles,
            } => {
                let mut content = file(&missing.file, style, layer);
                if let LayerContent::File { tiles: named, .. } = &mut content {
                    named.clone_from(tiles);
                }
                content
            }
            MissingLook::Vector {
                style,
                assumed,
                table,
                layer,
            } => LayerContent::Vector {
                file: missing.file.clone(),
                style: style.clone(),
                assumed: assumed.clone(),
                table: table.clone(),
                layer: layer.clone(),
            },
        },
        LayerData::Basemap(basemap) => LayerContent::Basemap(basemap.service.clone()),
        LayerData::Vector(vector) => LayerContent::Vector {
            file: vector.info.path.clone(),
            style: vector.style.clone(),
            assumed: vector.assumed.clone(),
            table: vector.table.clone(),
            layer: vector.info.layer.clone(),
        },
        _ => return None,
    };
    Some((content, None))
}

/// Two styles alike, also when the ranges of one have been found again since.
fn looks_alike(one: &Style, other: &Style) -> bool {
    let mut other = other.clone();
    other.take_ranges(one);
    one.looks_like(&other)
}

/// The endings of rasters, in both cases, since Linux tells them apart.
/// What the names of files with points, lines and polygons end in, in small and in capital letters.
pub fn vector_endings() -> Vec<String> {
    (geotiffy_core::Features::endings())
        .chain(geotiffy_core::PointTable::endings())
        .flat_map(|ending| [ending.to_owned(), ending.to_uppercase()])
        .collect()
}

pub fn raster_endings() -> Vec<String> {
    (geotiffy_core::Raster::endings())
        .flat_map(|ending| [ending.to_owned(), ending.to_uppercase()])
        .collect()
}

/// How the layers of a map are grouped, its map themes and the layouts, for a project of these entries.
fn arranged_of(map: &Map, layouts: &[geotiffy_core::PrintLayout], entries: &[Entry]) -> Arranged {
    let place_of = |id: LayerId| entries.iter().position(|entry| entry.id == Some(id));
    let groups: Vec<geotiffy_core::GroupId> = map.groups().map(|group| group.id()).collect();
    let themes = map.themes().iter().map(|theme| {
        let layers = theme.layers.iter().filter_map(|kept| {
            Some(ThemeLayer {
                layer: place_of(kept.layer)?,
                is_visible: kept.is_visible,
                opacity: kept.opacity,
                style: kept.style.clone(),
            })
        });
        let shown = (theme.groups.iter())
            .filter_map(|(group, shown)| Some((groups.iter().position(|it| it == group)?, *shown)));
        ProjectTheme {
            name: theme.name.clone(),
            layers: layers.collect(),
            groups: shown.collect(),
        }
    });
    let layouts = (layouts.iter()).map(|layout| layout.clone().with_layers(place_of));
    let mut arranged = Arranged {
        themes: themes.collect(),
        layouts: layouts.collect(),
        ..Arranged::default()
    };
    if groups.is_empty() {
        return arranged;
    }
    for at in map.rows() {
        match at.row {
            Listed::Layer(id) => {
                if let Some(place) = place_of(id) {
                    arranged.rows.push(ProjectRow {
                        is_group: false,
                        place,
                        depth: at.depth,
                    });
                }
            }
            Listed::Group(id) => {
                let Some(group) = map.group(id) else {
                    continue;
                };
                arranged.rows.push(ProjectRow {
                    is_group: true,
                    place: arranged.groups.len(),
                    depth: at.depth,
                });
                arranged.groups.push(ProjectGroup {
                    name: group.name.clone(),
                    is_visible: group.is_visible(),
                    is_open: group.is_open,
                });
            }
        }
    }
    arranged
}
