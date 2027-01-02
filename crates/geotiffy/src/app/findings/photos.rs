//! The photos of findings in the panel "Findings": small pictures of those of the chosen finding, one of them large, photos
//! added to a finding, and photos of a visit offered to the findings nearest to where they were taken. Photos are read and
//! copied in threads of their own, since one can be tens of megabytes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, Painter, Pos2, Rect, RichText, Stroke, TextureHandle, Ui, vec2};
use geotiffy_core::{
    Crs, Finding, LONGEST_PHOTO_PICTURE, PhotoFacts, convert_points, keep_photo, marked_picture,
    photo_facts, photo_folder, photo_marks, photo_picture, save_marked,
};

use super::super::decorating::name_list;
use super::super::jobs::Job;
use super::super::keyboard::Following;
use super::super::layers::{Action, note, warning};
use super::super::panels::name;
use super::super::view::Placing;
use super::Listing;
use super::marking::{Marking, Read};

/// A photo taken no farther than this from a finding, in metres, is offered to it. Phones are a few metres off.
const NEAR: f64 = 15.0;

/// The most photos that are taken at once.
pub const MOST_AT_ONCE: usize = 500;

/// The longest side of a small picture of a photo, and of the large one, in pixels.
const SMALL: usize = 192;
const LARGE: usize = 2048;

/// How many small pictures are kept before they are made anew.
const MOST_KEPT: usize = 200;

/// A photo that was chosen, with what it says about itself, or why it cannot be read.
pub struct Taken {
    pub photo: PathBuf,
    pub facts: Result<PhotoFacts, String>,
}

/// Where a photo goes.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Goes {
    /// To a finding, counted from 0.
    To(usize),
    /// To a new finding at its place.
    New,
    Out,
}

/// A photo of a visit, and where it is offered to go.
struct Offer {
    taken: Taken,
    /// The nearest finding, and how far it is in metres.
    near: Option<(usize, f64)>,
    goes: Goes,
}

impl Photos {
    /// A finding is deleted: what waits to go to it has nowhere to go, and those after it count one less.
    pub fn forget_finding(&mut self, deleted: usize) {
        let after = |index: usize| match index.cmp(&deleted) {
            std::cmp::Ordering::Less => Some(index),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(index - 1),
        };
        self.asked_for = self.asked_for.and_then(after);
        for offer in self.offered.iter_mut().flatten() {
            offer.near = (offer.near).and_then(|(index, away)| Some((after(index)?, away)));
            if let Goes::To(index) = offer.goes {
                offer.goes = after(index).map_or(Goes::Out, Goes::To);
            }
        }
    }
}

/// A photo that was copied, or why it was not.
struct Copied {
    taken: Taken,
    goes: Goes,
    name: Result<String, String>,
}

enum Small {
    Reading(Job<Result<(geotiffy_core::Picture, PhotoFacts), String>>),
    Read(TextureHandle, PhotoFacts),
    Failed(String),
}

struct Large {
    photo: PathBuf,
    reading: Option<Job<Result<Read, String>>>,
    /// The photo with the tools that draw on it, or why it cannot be read.
    picture: Option<Result<Marking, String>>,
}

/// Places of photos on the map, for these places in degrees and this coordinate system.
type OnMap = (Option<Crs>, Vec<(f64, f64)>, Vec<Option<(f64, f64)>>);

/// The dialog for photos, and the reading of what was chosen in it.
type Asking = Job<Result<Vec<Taken>, String>>;

#[derive(Default)]
pub struct Photos {
    small: HashMap<PathBuf, Small>,
    large: Option<Large>,
    /// The dialog for photos, and whether they are offered by their place.
    asking: Option<(bool, Asking)>,
    /// The finding that was chosen when photos were asked for it: another may be chosen by the time the dialog closes.
    asked_for: Option<usize>,
    offered: Option<Vec<Offer>>,
    /// The version of the findings that the copies are for.
    copying: Option<(u64, Job<Vec<Copied>>)>,
    /// What came of the last photos.
    said: Option<String>,
    on_map: Option<OnMap>,
}

fn name_of(photo: &Path) -> String {
    let name = photo.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

pub(super) fn texture(context: &egui::Context, picture: &geotiffy_core::Picture) -> TextureHandle {
    let size = [picture.width, picture.height];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, &picture.rgba);
    context.load_texture("photo", image, egui::TextureOptions::LINEAR)
}

fn count(count: usize, one: &str, several: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        count => format!("{count} {several}"),
    }
}

impl Photos {
    pub fn is_busy(&self) -> bool {
        self.asking.is_some() || self.copying.is_some()
    }

    /// Whether every small and large picture that was asked for is read.
    #[cfg(test)]
    pub fn is_read(&self) -> bool {
        let small = self.small.values();
        small.into_iter().all(|it| !matches!(it, Small::Reading(_)))
            && (self.large.as_ref()).is_none_or(|large| {
                let is_saving =
                    matches!(&large.picture, Some(Ok(marking)) if marking.saving.is_some());
                large.reading.is_none() && !is_saving
            })
    }

    fn small(&mut self, context: &egui::Context, photo: &Path) -> &Small {
        if self.small.len() > MOST_KEPT && !self.small.contains_key(photo) {
            self.small.clear();
        }
        let small = self.small.entry(photo.to_owned()).or_insert_with(|| {
            let photo = photo.to_owned();
            Small::Reading(Job::start(context, move || {
                // With what is drawn on it. Marks that cannot be read are said where the photo is seen large.
                let picture = marked_picture(&photo, SMALL)
                    .or_else(|_| photo_picture(&photo, SMALL))
                    .map_err(|error| error.to_string())?;
                let facts = photo_facts(&photo).map_err(|error| error.to_string())?;
                Ok((picture, facts))
            }))
        });
        if let Small::Reading(job) = small
            && let Some(result) = job.result()
        {
            *small = match result {
                Some(Ok((picture, facts))) => Small::Read(texture(context, &picture), facts),
                Some(Err(problem)) => Small::Failed(problem),
                None => Small::Failed("It could not be read.".to_owned()),
            };
        }
        small
    }

    fn look_at(&mut self, context: &egui::Context, photo: &Path) {
        let file = photo.to_owned();
        self.large = Some(Large {
            photo: photo.to_owned(),
            reading: Some(Job::start(context, move || {
                let picture = photo_picture(&file, LARGE).map_err(|error| error.to_string())?;
                Ok((
                    picture,
                    photo_marks(&file).map_err(|error| error.to_string()),
                ))
            })),
            picture: None,
        });
    }

    /// Saves the photo that is looked at, with its marks, as a picture of its own. `ask` finds out where, in the thread
    /// that does the work.
    pub fn save_marked(
        &mut self,
        context: &egui::Context,
        photo: PathBuf,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let Some(Large {
            photo: looked_at,
            picture: Some(Ok(marking)),
            ..
        }) = &mut self.large
        else {
            return;
        };
        if *looked_at != photo || marking.saving.is_some() {
            return;
        }
        marking.saving = Some(Job::start(context, move || {
            let Some(chosen) = ask()? else {
                return Ok(None);
            };
            let (file, overwrite) = super::super::saving::photo_name(chosen);
            match save_marked(&photo, &file, LONGEST_PHOTO_PICTURE, overwrite) {
                Ok(()) => Ok(Some(format!("Saved {}.", file.display()))),
                Err(error) => Err(format!("{error}.")),
            }
        }));
    }

    /// The photo that is looked at, in a window of its own over the map, with the tools that draw on it.
    fn show_large(&mut self, context: &egui::Context, actions: &mut Vec<Action>) {
        let Some(large) = &mut self.large else {
            return;
        };
        if let Some(result) = large.reading.as_ref().and_then(Job::result) {
            large.reading = None;
            large.picture = Some(match result {
                Some(Ok(read)) => Ok(Marking::new(context, read)),
                Some(Err(problem)) => Err(problem),
                None => Err("It could not be read.".to_owned()),
            });
        }
        let mut is_open = true;
        let screen = context.content_rect().size();
        let title = name_of(&large.photo);
        // The heading is ours: the bar that egui gives a window is a stop for Tab without a name.
        egui::Window::new("Photo of a finding")
            .id(egui::Id::unique("photo of a finding"))
            .title_bar(false)
            .default_size(screen * 0.6)
            .max_size(screen * 0.9)
            .show(context, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(&title);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let close = ui.button("Close");
                        name(&close, "Close the photo");
                        is_open = !close.clicked();
                    });
                });
                match &mut large.picture {
                    None => note(ui, "Reading the photo…"),
                    Some(Err(problem)) => warning(ui, problem),
                    Some(Ok(marking)) => {
                        // The small picture shows the marks too: it is read anew.
                        if marking.show(ui, &large.photo, actions) {
                            self.small.remove(&large.photo);
                        }
                    }
                }
            });
        if !is_open {
            self.large = None;
        }
    }

    /// Where these places in degrees are on the map.
    fn on_map(&mut self, degrees: &[(f64, f64)], map: Option<&Crs>) -> Vec<Option<(f64, f64)>> {
        let is_current = (self.on_map.as_ref())
            .is_some_and(|(of, places, _)| of.as_ref() == map && places == degrees);
        if !is_current {
            let converted = (map.zip(Crs::from_epsg(4326).ok()))
                .and_then(|(map, wgs)| convert_points(&wgs, map, degrees).ok())
                .unwrap_or_else(|| vec![None; degrees.len()]);
            self.on_map = Some((map.cloned(), degrees.to_vec(), converted));
        }
        self.on_map.as_ref().expect("just made").2.clone()
    }
}

/// A photo on the map: a dot where it was taken, and a wedge to where the camera looked.
fn draw_mark(painter: &Painter, at: Pos2, direction: Option<f64>) {
    let dark = Color32::from_rgb(25, 25, 25);
    if let Some(direction) = direction {
        let to = |degrees: f64, far: f32| {
            let angle = degrees.to_radians();
            at + vec2(angle.sin() as f32, -angle.cos() as f32) * far
        };
        let wedge = vec![at, to(direction - 22.0, 26.0), to(direction + 22.0, 26.0)];
        let fill = Color32::from_rgba_unmultiplied(255, 255, 255, 120);
        painter.add(egui::Shape::convex_polygon(
            wedge,
            fill,
            Stroke::new(1.0, dark),
        ));
    }
    painter.circle(at, 5.0, Color32::WHITE, Stroke::new(1.5, dark));
    painter.circle_filled(at, 2.0, dark);
}

impl Listing {
    fn photo_file(&self, name: &str) -> Option<PathBuf> {
        let kept = self.kept.as_ref()?;
        Some(photo_folder(&kept.file).join(name))
    }

    /// Saves the photo that is looked at large, with its marks, as a picture of its own.
    pub fn save_marked_photo(
        &mut self,
        context: &egui::Context,
        photo: PathBuf,
        ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        self.photos.save_marked(context, photo, ask);
    }

    /// Asks for photos, in a thread of its own: for the chosen finding, or of a visit, to be offered by their places.
    pub fn ask_for_photos(
        &mut self,
        context: &egui::Context,
        by_place: bool,
        ask: impl FnOnce() -> Result<Vec<PathBuf>, String> + Send + 'static,
    ) {
        if self.photos.is_busy() || self.kept.is_none() {
            return;
        }
        self.photos.said = None;
        self.photos.asked_for = self.chosen;
        let job = Job::start(context, move || {
            let photos = ask()?;
            if photos.len() > MOST_AT_ONCE {
                return Err(format!(
                    "Those are {} photos: take {MOST_AT_ONCE} at most at once.",
                    photos.len()
                ));
            }
            let taken = photos.into_iter().map(|photo| Taken {
                facts: photo_facts(&photo).map_err(|error| error.to_string()),
                photo,
            });
            Ok(taken.collect())
        });
        self.photos.asking = Some((by_place, job));
    }

    /// Takes what the threads for photos have done.
    pub fn receive_photos(&mut self, context: &egui::Context) {
        let asked = (self.photos.asking.as_ref())
            .and_then(|(by_place, job)| Some((*by_place, job.result()?)));
        if let Some((by_place, result)) = asked {
            self.photos.asking = None;
            match result {
                Some(Ok(taken)) if taken.is_empty() => {}
                Some(Ok(taken)) if by_place => self.offer(taken),
                Some(Ok(taken)) => match self.photos.asked_for {
                    Some(index) => {
                        let goes = taken.into_iter().map(|taken| (taken, Goes::To(index)));
                        self.copy(context, goes.collect());
                    }
                    None => self.problem = Some("No finding is chosen for the photos.".to_owned()),
                },
                Some(Err(problem)) => self.problem = Some(problem),
                None => {}
            }
        }
        let copied = (self.photos.copying.as_ref())
            .and_then(|(version, job)| Some((*version, job.result()?)));
        if let Some((version, result)) = copied {
            self.photos.copying = None;
            match result {
                // The panel takes no change while photos are copied, so the findings are those that the copies are for.
                Some(copied) if version == self.version => self.take(copied),
                Some(_) => {
                    self.problem = Some(
                        "The findings changed while the photos were copied: add them again."
                            .to_owned(),
                    )
                }
                None => self.problem = Some("The photos could not be copied.".to_owned()),
            }
        }
    }

    /// Offers each photo of a visit to the finding nearest to where it was taken.
    fn offer(&mut self, taken: Vec<Taken>) {
        let Some(kept) = &self.kept else {
            return;
        };
        let chosen = self.chosen;
        let offers = taken.into_iter().map(|taken| {
            let place = taken.facts.as_ref().ok().and_then(|facts| facts.place);
            let near = place.and_then(|place| kept.findings.nearest(place).ok().flatten());
            let goes = match (&taken.facts, place, near) {
                (Err(_), ..) => Goes::Out,
                (_, Some(_), Some((index, away))) if away <= NEAR => Goes::To(index),
                (_, Some(_), _) => Goes::New,
                (_, None, _) => chosen.map_or(Goes::Out, Goes::To),
            };
            Offer { taken, near, goes }
        });
        self.photos.offered = Some(offers.collect());
    }

    /// Copies photos beside the file of findings, in a thread of its own.
    fn copy(&mut self, context: &egui::Context, photos: Vec<(Taken, Goes)>) {
        let Some(kept) = &self.kept else {
            return;
        };
        let file = kept.file.clone();
        let job = Job::start(context, move || {
            let copied = photos.into_iter().map(|(taken, goes)| Copied {
                name: match (&taken.facts, goes) {
                    (_, Goes::Out) => Err(String::new()),
                    (Err(problem), _) => Err(problem.clone()),
                    (Ok(_), _) => {
                        keep_photo(&file, &taken.photo).map_err(|error| error.to_string())
                    }
                },
                taken,
                goes,
            });
            copied.collect()
        });
        self.photos.copying = Some((self.version, job));
    }

    /// Gives the copies to their findings, and makes the findings that photos asked for.
    fn take(&mut self, copied: Vec<Copied>) {
        let Some(kept) = &mut self.kept else {
            return;
        };
        let (mut given, mut made, mut left) = (0, 0, Vec::new());
        let mut last = None;
        for copy in copied {
            let name = match copy.name {
                Ok(name) => name,
                Err(problem) if problem.is_empty() => continue,
                Err(problem) => {
                    left.push(problem);
                    continue;
                }
            };
            let facts = copy.taken.facts.unwrap_or_default();
            let done = match copy.goes {
                Goes::Out => continue,
                Goes::To(index) => (kept.findings.all().get(index).cloned())
                    .ok_or_else(|| "its finding is gone".to_owned())
                    .and_then(|mut finding| {
                        if !finding.photos.contains(&name) {
                            finding.photos.push(name.clone());
                        }
                        let changed = kept.findings.change(index, finding);
                        changed.map(|()| index).map_err(|error| error.to_string())
                    }),
                Goes::New => {
                    let degrees = facts.place.unwrap_or_default();
                    let place = match kept.findings.crs() {
                        Some(own) => (Crs::from_epsg(4326).ok())
                            .and_then(|wgs| convert_points(&wgs, own, &[degrees]).ok())
                            .and_then(|converted| converted[0]),
                        None => Some(degrees),
                    };
                    let title = Path::new(&name).file_stem().unwrap_or_default();
                    let day = facts.taken.split(' ').next().unwrap_or_default();
                    let finding = place.map(|place| Finding {
                        place,
                        title: title.to_string_lossy().into_owned(),
                        found: match day.is_empty() {
                            true => geotiffy_core::today(),
                            false => day.to_owned(),
                        },
                        photos: vec![name.clone()],
                        ..Finding::default()
                    });
                    (finding.ok_or_else(|| {
                        "its place has no coordinates in the system of the file of findings"
                            .to_owned()
                    }))
                    .and_then(|finding| {
                        kept.findings
                            .add(finding)
                            .map_err(|error| error.to_string())
                    })
                    .inspect(|_| made += 1)
                }
            };
            match done {
                Ok(index) => {
                    given += 1;
                    last = Some(index);
                }
                Err(problem) => left.push(format!("{name}: {problem}")),
            }
        }
        let mut said = Vec::new();
        if given > 0 {
            let mut text = format!("Added {}", count(given, "photo", "photos"));
            if made > 0 {
                text += &format!(", {made} of them as new findings");
            }
            said.push(text + ".");
        }
        if !left.is_empty() {
            said.push(format!("Not added: {}.", left.join("; ")));
        }
        self.photos.said = (!said.is_empty()).then(|| said.join(" "));
        if given > 0 {
            if self.chosen.is_none() || made > 0 {
                self.chosen = last;
            }
            self.typing = None;
            self.changed();
            self.save_now();
        }
    }

    fn remove_photo(&mut self, index: usize, name: &str) {
        let Some(kept) = &mut self.kept else {
            return;
        };
        match kept.findings.remove_photo(index, name) {
            Ok(()) => {
                self.typing = None;
                self.problem = None;
                self.changed();
                self.save_now();
            }
            Err(error) => self.problem = Some(format!("{error}.")),
        }
    }

    /// The buttons for photos of a visit, and what came of the last photos.
    pub(super) fn show_photo_tools(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        if self.photos.asking.is_some() {
            note(ui, "Choose the photos in the dialog.");
        }
        if self.photos.copying.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                note(ui, "Copying the photos…");
            });
        }
        if let Some(said) = &self.photos.said {
            note(ui, said);
        }
        if self.photos.offered.is_some() {
            self.show_offer(ui);
            return;
        }
        let hint = "Photos of a visit, such as those of a phone: each goes to the finding nearest to where it was taken, or makes a \
                    new one. You choose before anything is added";
        if ui
            .button("Add photos by their place")
            .on_hover_text(hint)
            .clicked()
        {
            actions.push(Action::AddPhotos(true));
        }
    }

    /// The photos of a visit, each with where it goes, to change before they are added.
    fn show_offer(&mut self, ui: &mut Ui) {
        let chosen = self.chosen;
        let Some(offers) = &mut self.photos.offered else {
            return;
        };
        ui.separator();
        ui.strong(count(offers.len(), "photo", "photos"));
        let finding = |index: usize| format!("Finding {}", index + 1);
        let height = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical()
            .id_salt("photos offered")
            .max_height(height * 9.0)
            .auto_shrink([false, true])
            .show_following(ui, |ui| {
                for (row, offer) in offers.iter_mut().enumerate() {
                    let name = name_of(&offer.taken.photo);
                    ui.push_id(row, |ui| {
                        ui.add(egui::Label::new(&name).truncate());
                        let facts = match &offer.taken.facts {
                            Ok(facts) => facts,
                            Err(problem) => {
                                warning(ui, problem);
                                return;
                            }
                        };
                        let about = match (facts.place, offer.near) {
                            (None, _) => "It does not say where it was taken.".to_owned(),
                            (Some(_), None) => "No finding to be near to.".to_owned(),
                            (Some(_), Some((index, away))) => {
                                format!("{:.0} m from finding {}", away, index + 1)
                            }
                        };
                        ui.horizontal(|ui| {
                            let text = match offer.goes {
                                Goes::To(index) => finding(index),
                                Goes::New => "A new finding".to_owned(),
                                Goes::Out => "Left out".to_owned(),
                            };
                            let list = egui::ComboBox::from_id_salt("goes")
                                .selected_text(text)
                                .show_ui(ui, |ui| {
                                    let near = offer.near.map(|(index, _)| index);
                                    for index in [near, chosen.filter(|it| Some(*it) != near)]
                                        .into_iter()
                                        .flatten()
                                    {
                                        ui.selectable_value(
                                            &mut offer.goes,
                                            Goes::To(index),
                                            finding(index),
                                        );
                                    }
                                    if facts.place.is_some() {
                                        ui.selectable_value(
                                            &mut offer.goes,
                                            Goes::New,
                                            "A new finding",
                                        );
                                    }
                                    ui.selectable_value(&mut offer.goes, Goes::Out, "Left out");
                                });
                            name_list(&list.response, &format!("Where {name} goes"));
                            ui.add(
                                egui::Label::new(RichText::new(about).weak().small()).truncate(),
                            );
                        });
                    });
                }
            });
        let some = offers.iter().any(|offer| offer.goes != Goes::Out);
        let mut done = None;
        ui.horizontal(|ui| {
            let add = ui.add_enabled(some, egui::Button::new("Add them"));
            if add
                .on_hover_text(
                    "Copies them beside the file of findings, and gives each to its finding",
                )
                .clicked()
            {
                done = Some(true);
            }
            if ui.button("Give up").clicked() {
                done = Some(false);
            }
        });
        match done {
            Some(true) => {
                let offers = self.photos.offered.take().unwrap_or_default();
                let photos = offers.into_iter().map(|offer| (offer.taken, offer.goes));
                let context = ui.ctx().clone();
                self.copy(&context, photos.collect());
            }
            Some(false) => self.photos.offered = None,
            None => {}
        }
    }

    /// The photos of the chosen finding: small, to click for a large one, and to take away.
    pub(super) fn show_photos(&mut self, ui: &mut Ui, index: usize, actions: &mut Vec<Action>) {
        let Some(finding) = self.findings().and_then(|it| it.all().get(index)) else {
            return;
        };
        let names = finding.photos.clone();
        ui.label(match names.len() {
            0 => "Photos: none".to_owned(),
            count => format!("Photos: {count}"),
        });
        let context = ui.ctx().clone();
        let (mut looked_at, mut removed) = (None, None);
        ui.horizontal_wrapped(|ui| {
            for photo in &names {
                let Some(file) = self.photo_file(photo) else {
                    continue;
                };
                ui.push_id(photo, |ui| {
                    ui.vertical(|ui| {
                        match file.is_file().then(|| self.photos.small(&context, &file)) {
                            None => warning(ui, &format!("{photo} (gone)")),
                            Some(Small::Reading(_)) => {
                                ui.spinner();
                            }
                            Some(Small::Failed(problem)) => warning(ui, &format!("{photo}: {problem}")),
                            Some(Small::Read(picture, facts)) => {
                                let size = picture.resolution_vec2() * (72.0 / picture.resolution_vec2().y);
                                let image = egui::Image::new((picture.id(), size));
                                let mut about = photo.clone();
                                if !facts.taken.is_empty() {
                                    about += &format!("\nTaken {}", facts.taken);
                                }
                                if facts.place.is_none() {
                                    about += "\nIt does not say where it was taken.";
                                }
                                let button = ui.add(egui::Button::image(image)).on_hover_text(about);
                                name(&button, &format!("Photo {photo}"));
                                if button.clicked() {
                                    looked_at = Some(file.clone());
                                }
                            }
                        }
                        let away = ui.small_button("Take away").on_hover_text(
                            "Takes the photo from this finding. Its copy stays in the folder beside the file of findings",
                        );
                        name(&away, &format!("Take the photo {photo} away"));
                        if away.clicked() {
                            removed = Some(photo.clone());
                        }
                    });
                });
            }
        });
        let add = ui.button("Add photos").on_hover_text(
            "JPEG or PNG pictures of this finding. Each is copied into a folder beside the file of findings, and the original stays as it is",
        );
        if add.clicked() {
            actions.push(Action::AddPhotos(false));
        }
        if let Some(file) = looked_at {
            self.photos.look_at(&context, &file);
        }
        if let Some(photo) = removed {
            self.remove_photo(index, &photo);
        }
        self.photos.show_large(&context, actions);
    }

    /// Where the photos of the chosen finding were taken, or those of a visit that are offered, in the coordinates of the map,
    /// each with where its camera looked.
    pub fn photo_marks(&mut self, map: Option<&Crs>) -> Vec<((f64, f64), Option<f64>)> {
        let mut taken_at: Vec<((f64, f64), Option<f64>)> = Vec::new();
        if let Some(offers) = &self.photos.offered {
            let facts = offers
                .iter()
                .filter_map(|offer| offer.taken.facts.as_ref().ok());
            taken_at.extend(facts.filter_map(|facts| Some((facts.place?, facts.direction))));
        } else if let Some(finding) =
            (self.chosen).and_then(|index| self.findings()?.all().get(index))
        {
            for photo in &finding.photos {
                let file = self.photo_file(photo);
                if let Some(Small::Read(_, facts)) =
                    file.and_then(|file| self.photos.small.get(&file))
                    && let Some(place) = facts.place
                {
                    taken_at.push((place, facts.direction));
                }
            }
        }
        if taken_at.is_empty() {
            return Vec::new();
        }
        let degrees: Vec<(f64, f64)> = taken_at.iter().map(|it| it.0).collect();
        let places = self.photos.on_map(&degrees, map);
        let marks = places.into_iter().zip(taken_at);
        marks
            .filter_map(|(place, (_, direction))| Some((place?, direction)))
            .collect()
    }

    pub(super) fn draw_photos(
        &mut self,
        painter: &Painter,
        window: Rect,
        placing: &Placing,
        map: Option<&Crs>,
    ) {
        for (place, direction) in self.photo_marks(map) {
            if let Some(at) = placing.to_window(window, place)
                && window.expand(30.0).contains(at)
            {
                draw_mark(painter, at, direction);
            }
        }
    }
}
