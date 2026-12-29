//! The pictures of the items of a layout on the page "Layouts", each printed by the engine on its own in a job, at the
//! resolution the zoom asks for. A picture is kept by what it was printed from, so an item that only moves keeps it, and one
//! that changes shows its old picture stretched until the new one comes.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use eframe::egui;
use geotiffy_core::{
    Area, AtlasPage, AtlasPages, ItemContent, PREVIEW_DOTS_PER_INCH, PageItem, Printing, Project,
    ProjectLayout, Service,
};

use super::super::downloads::SharedWeb;
use super::super::jobs::Job;

/// The resolutions previews are printed at, so that a turn of the wheel does not print them all again.
const STEPS: [u32; 12] = [10, 15, 20, 30, 45, 72, 100, 150, 200, 300, 450, 600];
/// The most pixels of a preview, and of its longer side.
const MOST_PIXELS: usize = 16 * 1024 * 1024;
const LONGEST_SIDE: usize = 8192;
/// The most pixels of the pictures kept that no item on the page shows, which are 256 MiB of the graphics card.
const MOST_KEPT: usize = 64 * 1024 * 1024;
/// The most of them, for each item of the page: those of its other pages and zooms.
const KEPT_PER_ITEM: usize = 4;
/// The most items printed at once.
const AT_ONCE: usize = 3;

type Printed = Result<PrintedAt, String>;

/// The pages of an atlas, and the one to print.
pub type OnPage = Option<(Arc<AtlasPages>, usize)>;

/// An item as it was printed.
pub struct Preview {
    pub texture: Option<egui::TextureHandle>,
    /// Where its picture lies, in millimetres from the top left of its item, and how large it is.
    pub at: (f64, f64),
    pub size: (f64, f64),
    /// Why it cannot be drawn.
    pub problem: Option<String>,
    /// What it left out.
    pub notes: Vec<String>,
    /// What a map item shows of the earth.
    pub area: Option<Area>,
    /// The size of its item when it was printed, in millimetres.
    pub item: (f64, f64),
}

/// What the engine prints with, besides the project.
#[derive(Clone)]
pub struct Printer {
    pub web: SharedWeb,
    pub own: Vec<Service>,
    pub card: Option<Arc<geotiffy_scene::Card>>,
    pub date: String,
    pub project: String,
}

#[derive(Default)]
pub struct Previews {
    kept: HashMap<u64, Preview>,
    /// When each was last shown, by the number of the frame.
    shown: HashMap<u64, u64>,
    frame: u64,
    /// The jobs, by the place of their item, with what they print.
    jobs: HashMap<usize, (u64, Job<Printed>)>,
    /// What each item showed last, by its place, which stands in while it is printed again.
    last: HashMap<usize, u64>,
}

/// The resolution of the previews at this many pixels of the screen to a millimetre of the page.
pub fn dots_per_inch(pixels_per_mm: f64) -> u32 {
    let wanted = pixels_per_mm * 25.4;
    (STEPS.into_iter())
        .find(|&dots| f64::from(dots) >= wanted)
        .unwrap_or(*PREVIEW_DOTS_PER_INCH.end())
}

/// Coarser where the item would be too large a picture.
fn within_bounds(dots: u32, item: &PageItem<usize>) -> u32 {
    let fits = |dots: u32| {
        let pixels = |mm: f64| (mm / 25.4 * f64::from(dots)).ceil() as usize;
        let (width, height) = (pixels(item.width), pixels(item.height));
        width.max(height) <= LONGEST_SIDE && width.saturating_mul(height) <= MOST_PIXELS
    };
    (STEPS.into_iter().rev())
        .filter(|&step| step <= dots)
        .find(|&step| fits(step))
        .unwrap_or(STEPS[0])
}

impl Previews {
    pub fn is_idle(&self) -> bool {
        self.jobs.is_empty()
    }

    /// Forgets every picture: the layout or the map is another one.
    pub fn forget(&mut self) {
        self.kept.clear();
        self.shown.clear();
        self.last.clear();
    }

    /// The preview of each item of `layout`, printed from `project` at `dots` per inch, or what stands in for it while it is
    /// printed. `map` tells the map apart from another: what it shows, and how. Of an atlas, of the page `page` says, with a
    /// number `made` that tells its pages from any made before.
    pub fn of(
        &mut self,
        context: &egui::Context,
        (project, map): (&Arc<Project>, u64),
        (layout, page, made): (&ProjectLayout, &OnPage, u64),
        dots: u32,
        printer: &Printer,
    ) -> Vec<Option<&Preview>> {
        self.receive(context);
        let (page_width, page_height) = layout.page.size();
        let first_map = layout.items.iter().find_map(|item| match &item.content {
            ItemContent::Map(map) => Some(map),
            _ => None,
        });
        let mut keys = Vec::new();
        for (place, item) in layout.items.iter().enumerate() {
            let dots = within_bounds(dots, item);
            let mut hasher = DefaultHasher::new();
            (map, dots).hash(&mut hasher);
            // Each page of an atlas is printed apart, and so are pages made anew.
            if let Some((_, page)) = page {
                (made, page).hash(&mut hasher);
            }
            // Where it lies only matters where the page cuts it.
            let is_cut = item.x < 0.0
                || item.y < 0.0
                || item.x + item.width > page_width
                || item.y + item.height > page_height;
            let at = |item: &PageItem<usize>| PageItem {
                x: if is_cut { item.x } else { 0.0 },
                y: if is_cut { item.y } else { 0.0 },
                ..item.clone()
            };
            serde_json::to_string(&at(item))
                .unwrap_or_default()
                .hash(&mut hasher);
            let named = match &item.content {
                ItemContent::Text(text) => {
                    text.map.as_deref().or(first_map.map(|it| it.name.as_str()))
                }
                content => content.map(),
            };
            let of_map = (layout.items.iter()).find(|other| {
                matches!(&other.content, ItemContent::Map(map) if Some(map.name.as_str()) == named)
            });
            if let Some(other) = of_map {
                let other = PageItem {
                    x: 0.0,
                    y: 0.0,
                    ..other.clone()
                };
                serde_json::to_string(&other)
                    .unwrap_or_default()
                    .hash(&mut hasher);
            }
            let key = hasher.finish();
            keys.push(key);
            if self.kept.contains_key(&key) {
                self.last.insert(place, key);
                continue;
            }
            let is_busy = self.jobs.contains_key(&place);
            if is_busy || self.jobs.len() >= AT_ONCE {
                continue;
            }
            let (project, layout, printer) = (project.clone(), layout.clone(), printer.clone());
            let page = page.clone();
            let job = Job::start(context, move || {
                print(&project, &layout, place, dots, &printer, &page)
            });
            self.jobs.insert(place, (key, job));
        }
        self.let_go(&keys);
        (keys.iter().enumerate())
            .map(|(place, key)| {
                (self.kept.get(key))
                    .or_else(|| self.last.get(&place).and_then(|last| self.kept.get(last)))
            })
            .collect()
    }

    /// Lets go of the pictures shown the longest ago, once there are too many of them or they are too large together. Those
    /// of the page stay, as do those that stand in for one that is being printed.
    fn let_go(&mut self, keys: &[u64]) {
        self.frame += 1;
        let mut on_page: HashSet<u64> = keys.iter().copied().collect();
        on_page.extend((0..keys.len()).filter_map(|place| self.last.get(&place)));
        for &key in &on_page {
            self.shown.insert(key, self.frame);
        }
        let others = (self.kept.iter())
            .filter(|(key, _)| !on_page.contains(key))
            .map(|(key, preview)| {
                let size =
                    (preview.texture.as_ref()).map_or([0, 0], egui::TextureHandle::resolution);
                let shown = self.shown.get(key).copied().unwrap_or(0);
                (*key, shown, size[0] * size[1])
            });
        for key in too_many(
            others.collect(),
            KEPT_PER_ITEM * keys.len().max(16),
            MOST_KEPT,
        ) {
            self.kept.remove(&key);
        }
        self.shown
            .retain(|key, _| self.kept.contains_key(key) || on_page.contains(key));
    }

    /// What the item at `place` showed last.
    pub fn last_of(&self, place: usize) -> Option<&Preview> {
        self.last.get(&place).and_then(|key| self.kept.get(key))
    }

    /// What the map item at `place` showed of the earth, as last printed.
    pub fn area_of(&self, place: usize) -> Option<Area> {
        self.last_of(place).and_then(|preview| preview.area)
    }

    fn receive(&mut self, context: &egui::Context) {
        let mut done = Vec::new();
        for (place, (key, job)) in &self.jobs {
            if let Some(result) = job.result() {
                done.push((*place, *key, result));
            }
        }
        for (place, key, result) in done {
            self.jobs.remove(&place);
            let printed = result.unwrap_or_else(|| Err("it could not be printed".to_owned()));
            let preview = match printed {
                Ok(printed) => {
                    let picture = &printed.picture.drawing.picture;
                    let dots = f64::from(printed.dots_per_inch);
                    let mm = |pixels: usize| pixels as f64 / dots * 25.4;
                    let texture = (picture.width > 0 && picture.height > 0).then(|| {
                        let image = egui::ColorImage::from_rgba_unmultiplied(
                            [picture.width, picture.height],
                            &picture.rgba,
                        );
                        context.load_texture(
                            format!("item {key}"),
                            image,
                            egui::TextureOptions::LINEAR,
                        )
                    });
                    Preview {
                        texture,
                        at: (
                            mm(printed.left) - printed.item.0,
                            mm(printed.top) - printed.item.1,
                        ),
                        size: (mm(picture.width), mm(picture.height)),
                        problem: None,
                        notes: printed.picture.notes,
                        area: printed.area,
                        item: printed.size,
                    }
                }
                Err(problem) => Preview {
                    texture: None,
                    at: (0.0, 0.0),
                    size: (0.0, 0.0),
                    problem: Some(problem),
                    notes: Vec::new(),
                    area: None,
                    item: (0.0, 0.0),
                },
            };
            self.kept.insert(key, preview);
            self.last.insert(place, key);
        }
    }
}

/// Which pictures go, of these with when each was last shown and how many pixels it has: the ones shown the longest ago, until
/// there are at most so many, of at most so many pixels together.
fn too_many(mut kept: Vec<(u64, u64, usize)>, most: usize, most_pixels: usize) -> Vec<u64> {
    kept.sort_unstable_by_key(|&(key, shown, _)| (std::cmp::Reverse(shown), key));
    let mut pixels = 0;
    let stay = kept.iter().take(most).take_while(|(_, _, size)| {
        pixels += size;
        pixels <= most_pixels
    });
    let stay = stay.count();
    kept[stay..].iter().map(|&(key, ..)| key).collect()
}

/// What the engine printed, with the resolution and the place of its item in millimetres.
struct PrintedAt {
    picture: geotiffy_core::MapPicture,
    left: usize,
    top: usize,
    area: Option<Area>,
    dots_per_inch: u32,
    /// Where its item was, and how large, in millimetres.
    item: (f64, f64),
    size: (f64, f64),
}

fn print(
    project: &Project,
    layout: &ProjectLayout,
    place: usize,
    dots: u32,
    printer: &Printer,
    page: &OnPage,
) -> Result<PrintedAt, String> {
    let web = printer.web.get();
    let own = &printer.own[..];
    let card = printer.card.clone();
    let in_3d =
        move |project: &Project, scene: &_, size, on_progress: geotiffy_core::OnProgress| {
            let made;
            let card = match &card {
                Some(card) => &**card,
                None => {
                    made = geotiffy_scene::card(false)?;
                    &made
                }
            };
            geotiffy_scene::picture_on(card, project, scene, size, web, own, on_progress)
        };
    let printing = Printing {
        dots_per_inch: dots,
        date: printer.date.clone(),
        project: printer.project.clone(),
        web,
        own,
        in_3d: Some(&in_3d),
        jpeg: None,
        page: (page.as_ref()).map(|(pages, page)| AtlasPage { pages, page: *page }),
    };
    let go_on = &mut |_| std::ops::ControlFlow::Continue(());
    let printed = (project.print_item(layout, place, &printing, go_on)).map_err(|error| {
        // The layout and the item are plain to see: what is wrong with it is what matters.
        let text = error.to_string();
        let prefix = format!("cannot print the layout {}: ", layout.name);
        text.strip_prefix(&prefix)
            .map_or(text.clone(), str::to_owned)
    })?;
    let item = &layout.items[place];
    Ok(PrintedAt {
        picture: printed.picture,
        left: printed.left,
        top: printed.top,
        area: printed.area,
        dots_per_inch: dots,
        item: (item.x, item.y),
        size: (item.width, item.height),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pictures_shown_the_longest_ago_go_when_they_are_too_many_or_too_large_together() {
        let kept = vec![(1, 5, 10), (2, 9, 10), (3, 7, 10), (4, 8, 10)];
        assert!(too_many(kept.clone(), 4, 40).is_empty());
        assert_eq!(too_many(kept.clone(), 3, 40), [1]);
        assert_eq!(too_many(kept.clone(), 4, 25), [3, 1]);
        assert_eq!(too_many(kept, 4, 5), [2, 4, 3, 1]);
    }
}
