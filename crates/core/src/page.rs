//! A layout printed as a picture: its page white, and each item drawn in its rectangle, the first at the bottom.

use std::collections::HashMap;
use std::path::Path;

use gdal::GdalOpenFlags;
use gdal::raster::ResampleAlg;

use crate::atlas::{AtlasPage, AtlasPages};
use crate::basemap::Service;
use crate::crs::{Crs, OnEarth};
use crate::decorations::{Decorations, Mark, Sketch, north_arrow_within, scale_bar_within};
use crate::engine;
use crate::error::{Error, Result};
use crate::job::OnProgress;
use crate::layout::{
    Align, DOTS_PER_INCH, ItemContent, LegendItem, MapItem, MapPlace, Marks, POINTS_PER_MM,
    PREVIEW_DOTS_PER_INCH, PageItem, ProjectLayout, TextItem,
};
use crate::legend::{LegendKey, Symbol};
use crate::map_picture::MOST_PIXELS;
use crate::new_file::NewFile;
use crate::pdf::{About, Ops, Pdf, PdfFile};
use crate::picture::Picture;
use crate::placed::Area;
use crate::placed_features::PointShape;
use crate::project::{ItemFrame, MapPicture, Project, ProjectScene, ShownKey};
use crate::ruler::{PAPER_POINTS_PER_METRE, POINTS_PER_METRE, Ruler};
use crate::text::Writer;
use crate::web::Web;

/// Draws a map item seen in 3D: the project as the item draws it, its 3D view, and the width and height in pixels. It gives
/// the picture, with the credits of its tiles and what could not be drawn, or why it cannot.
pub type DrawIn3d<'a> = dyn Fn(
        &Project,
        &ProjectScene,
        (usize, usize),
        OnProgress,
    ) -> std::result::Result<MapPicture, String>
    + 'a;

/// How a layout is printed.
#[derive(Clone)]
pub struct Printing<'a> {
    /// Within [`DOTS_PER_INCH`].
    pub dots_per_inch: u32,
    /// What `{date}` becomes, such as 2026-12-25.
    pub date: String,
    /// What `{project}` becomes: the name of the project's file without its ending.
    pub project: String,
    /// What basemaps are downloaded through, as for [`Project::draw`].
    pub web: &'a Web,
    /// The services this computer knows, as for [`Project::draw`].
    pub own: &'a [Service],
    /// Without it, a map item seen in 3D cannot be printed.
    pub in_3d: Option<&'a DrawIn3d<'a>>,
    /// Only for a PDF: the quality from 1 to 100 of the pictures of its maps as JPEG, which are lossless without it. Picture
    /// items keep their pixels, and what is see-through stays lossless.
    pub jpeg: Option<u8>,
    /// Of a layout with an atlas, the page to print. Without one, a picture or an item alone is of the first page, and a
    /// PDF of all of them.
    pub page: Option<AtlasPage<'a>>,
}

/// The pages of the atlas of `layout` to print: the one that `printing` asks for, or else all of them, or only the first
/// unless `all`, with the pages in `made` when they are made here. A layout without an atlas has one page, `None`.
pub(crate) fn pages_to_print<'a>(
    project: &Project,
    layout: &ProjectLayout,
    printing: &Printing<'a>,
    made: &'a mut Option<AtlasPages>,
    all: bool,
    on_progress: OnProgress,
) -> Result<Vec<Option<AtlasPage<'a>>>> {
    let (pages, chosen) = match (&layout.atlas, printing.page) {
        (None, _) => return Ok(vec![None]),
        (Some(_), Some(page)) => (page.pages, Some(page.page)),
        (Some(_), None) => match project.atlas_pages(layout, on_progress)? {
            Some(pages) => (&*made.insert(pages), None),
            None => return Ok(vec![None]),
        },
    };
    if pages.is_empty() {
        return Err(Error::new(
            "its atlas has no pages: no feature of its layer with a place was chosen",
        ));
    }
    let page = |page| Some(AtlasPage { pages, page });
    match chosen {
        Some(chosen) if chosen >= pages.len() => Err(Error::new(format!(
            "its atlas has {} pages, and no page {}",
            pages.len(),
            chosen + 1
        ))),
        Some(chosen) => Ok(vec![page(chosen)]),
        None if all => Ok((0..pages.len()).map(page).collect()),
        None => Ok(vec![page(0)]),
    }
}

/// Pages by their numbers, as people read them: "page 2", "pages 2, 5 and 7".
fn pages_text(pages: &[usize]) -> String {
    const MOST: usize = 10;
    let mut named: Vec<String> = pages.iter().take(MOST).map(usize::to_string).collect();
    if pages.len() > MOST {
        named.push(format!("{} more", pages.len() - MOST));
    }
    match named.split_last() {
        Some((last, [])) => format!("page {last}"),
        Some((last, rest)) => format!("pages {} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// The notes of the pages, each once: one that is not on every page says on which.
pub(crate) fn notes_of_pages(noted: Vec<(String, Vec<usize>)>, count: usize) -> Vec<String> {
    (noted.into_iter())
        .map(|(note, on)| match on.len() == count {
            true => note,
            false => format!("{}: {note}", pages_text(&on)),
        })
        .collect()
}

/// What a printed picture says to a quality of JPEG.
pub(crate) fn check_lossless(printing: &Printing) -> Result<()> {
    match printing.jpeg {
        Some(_) => Err(Error::new(
            "only a PDF can have JPEG pictures: a picture of a page is lossless",
        )),
        None => Ok(()),
    }
}

const INK: [u8; 4] = [33, 33, 33, 255];
const FAINT: [u8; 4] = [100, 100, 100, 255];
const EDGE: [u8; 4] = [120, 120, 120, 255];
const PADDING: f32 = 4.0;
const TITLE_SIZE: f32 = 14.0;
const GROUP_SIZE: f32 = 11.0;
const LAYER_SIZE: f32 = 10.0;
const ENTRY_SIZE: f32 = 9.0;
const SWATCH: (f32, f32) = (16.0, 10.0);
const BETWEEN: f32 = 3.0;
const COLUMN_GAP: f32 = 10.0;
const RAMP_LONGEST: f32 = 120.0;
const DEEPER: f32 = 8.0;

impl Project {
    /// Prints its layout of this name as a picture, as [`Project::print_layout`] does.
    pub fn print(
        &self,
        layout: &str,
        printing: &Printing,
        on_progress: OnProgress,
    ) -> Result<MapPicture> {
        self.print_layout(self.layout_named(layout)?, printing, on_progress)
    }

    /// Prints its layout of this name as a PDF file, as [`Project::print_layout_pdf`] does.
    pub fn print_pdf(
        &self,
        layout: &str,
        file: &Path,
        sources: &[&Path],
        overwrite: bool,
        printing: &Printing,
        on_progress: OnProgress,
    ) -> Result<PrintedPdf> {
        let layout = self.layout_named(layout)?;
        self.print_layout_pdf(layout, file, sources, overwrite, printing, on_progress)
    }

    /// Prints a layout of its layers as a PDF file of one page, as [`Project::print_layout`] prints a picture: lines,
    /// shapes and text are written as such, and rasters, basemaps and 3D views as pictures at the resolution that
    /// `printing` asks for. `sources` are the files it shows: it never replaces one of them.
    pub fn print_layout_pdf(
        &self,
        layout: &ProjectLayout,
        file: &Path,
        sources: &[&Path],
        overwrite: bool,
        printing: &Printing,
        on_progress: OnProgress,
    ) -> Result<PrintedPdf> {
        let printed = check_pdf(printing).and_then(|()| {
            if !is_pdf(file) {
                return Err(Error::new(format!(
                    "cannot write {}: its name must end in .pdf",
                    file.display()
                )));
            }
            check_mistakes(self, layout)?;
            let mut made = None;
            let pages = pages_to_print(self, layout, printing, &mut made, true, on_progress)?;
            print_pdf(
                self,
                layout,
                file,
                sources,
                overwrite,
                printing,
                &pages,
                on_progress,
            )
        });
        printed
            .map_err(|error| error.context(format_args!("cannot print the layout {}", layout.name)))
    }

    pub(crate) fn layout_named(&self, layout: &str) -> Result<&ProjectLayout> {
        let layouts = &self.arranged.layouts;
        layouts.iter().find(|it| it.name == layout).ok_or_else(|| {
            let names: Vec<&str> = layouts.iter().map(|it| it.name.as_str()).collect();
            Error::new(match names.is_empty() {
                true => "the project has no layouts".to_owned(),
                false => format!(
                    "the project has no layout {layout}: it has {}",
                    names.join(", ")
                ),
            })
        })
    }

    /// Prints a layout of its layers as a picture, at the resolution that `printing` asks for. What it names that the
    /// project lacks, a view, bookmark, map theme, map item or file, is an error that names the item, so that no page is
    /// printed with a hole in it. The notes say what was left out.
    pub fn print_layout(
        &self,
        layout: &ProjectLayout,
        printing: &Printing,
        on_progress: OnProgress,
    ) -> Result<MapPicture> {
        let printed = check_dots(printing.dots_per_inch, &DOTS_PER_INCH)
            .and_then(|()| check_lossless(printing))
            .and_then(|()| print(self, layout, printing, None, on_progress));
        printed
            .map(|(picture, ..)| picture)
            .map_err(|error| error.context(format_args!("cannot print the layout {}", layout.name)))
    }

    /// Prints one item of a layout alone, for a preview, as it is on the printed page but see-through where it draws
    /// nothing. Its picture holds only what it draws on the page, and may be coarser than a printed page
    /// ([`PREVIEW_DOTS_PER_INCH`]).
    pub fn print_item(
        &self,
        layout: &ProjectLayout,
        item: usize,
        printing: &Printing,
        on_progress: OnProgress,
    ) -> Result<PrintedItem> {
        let printed = check_dots(printing.dots_per_inch, &PREVIEW_DOTS_PER_INCH).and_then(|()| {
            check_lossless(printing)?;
            if item >= layout.items.len() {
                return Err(Error::new(format!(
                    "it has {} items, and no item {}",
                    layout.items.len(),
                    item + 1
                )));
            }
            print(self, layout, printing, Some(item), on_progress)
        });
        printed
            .map(|(picture, (left, top), area)| PrintedItem {
                picture,
                left,
                top,
                area,
            })
            .map_err(|error| error.context(format_args!("cannot print the layout {}", layout.name)))
    }
}

/// A layout printed as a PDF file.
#[derive(Debug)]
pub struct PrintedPdf {
    /// Of the services whose tiles it shows.
    pub credits: Vec<String>,
    /// What could not be drawn as asked.
    pub notes: Vec<String>,
    /// Whether a picture of a map was drawn from samples, since a file is large and has no overviews.
    pub is_rough: bool,
}

/// One item of a layout, printed alone.
#[derive(Debug)]
pub struct PrintedItem {
    /// See-through where the item draws nothing, with the credits of its map and what could not be drawn.
    pub picture: MapPicture,
    /// Where its picture begins on the page, in pixels from the top left.
    pub left: usize,
    pub top: usize,
    /// For a map item seen from above, what it shows of the earth in the coordinate system of the map: the whole of its
    /// rectangle, also where it is off the page.
    pub area: Option<Area>,
}

/// Whether a file is a PDF by its name.
pub(crate) fn is_pdf(file: &Path) -> bool {
    (file.extension()).is_some_and(|ending| ending.eq_ignore_ascii_case("pdf"))
}

/// Whether a layout can be printed as a PDF as `printing` asks.
pub(crate) fn check_pdf(printing: &Printing) -> Result<()> {
    check_dots(printing.dots_per_inch, &DOTS_PER_INCH)?;
    match printing.jpeg {
        Some(quality) if !(1..=100).contains(&quality) => Err(Error::new(format!(
            "the quality of JPEG pictures is from 1 to 100, not {quality}"
        ))),
        _ => Ok(()),
    }
}

/// What a layout names that the project lacks, or holds that cannot be.
pub(crate) fn check_mistakes(project: &Project, layout: &ProjectLayout) -> Result<()> {
    match layout.mistake(project.layers.len()) {
        Some(mistake) => Err(Error::new(format!("it {mistake}"))),
        None => Ok(()),
    }
}

pub(crate) fn check_dots(dots: u32, within: &std::ops::RangeInclusive<u32>) -> Result<()> {
    match within.contains(&dots) {
        true => Ok(()),
        false => Err(Error::new(format!(
            "it can be printed at {} to {} dots per inch, not at {dots}",
            within.start(),
            within.end()
        ))),
    }
}

/// A map item, drawn.
struct DrawnMap {
    /// What the map shows of the earth, with its coordinate system. `None` when it is seen in 3D.
    area: Option<Area>,
    crs: Option<Crs>,
    /// How many times smaller than the earth it is, where that is known.
    scale: Option<f64>,
    /// Which way a camera looks, clockwise from north in radians, when it is seen in 3D.
    heading: f64,
    /// The project as the item shows it, and what its layers say of their colours, when a legend asks.
    project: Project,
    keys: Option<Vec<ShownKey>>,
    /// The picture of the part of the item on the page, and where it begins there in pixels.
    picture: Option<(Picture, isize, isize)>,
    /// Instead of the picture in a PDF: what lays the part down.
    ops: Option<MapOps>,
    grid: Sketch,
}

/// What lays down the part of a map item on the page in a PDF, in its pixels.
struct MapOps {
    ops: Ops,
    /// Where it begins on the page, and its width and height.
    at: [isize; 2],
    size: [usize; 2],
    /// Where its corners lie on the earth, when that is known.
    on_earth: Option<OnEarth>,
}

/// Pixels of a page from its top left.
#[derive(Clone, Copy)]
struct Pixels {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Pixels {
    fn of(item: &PageItem<usize>, dots_per_inch: u32) -> Pixels {
        let at = |mm: f64| mm / 25.4 * f64::from(dots_per_inch);
        Pixels {
            left: at(item.x),
            top: at(item.y),
            right: at(item.x + item.width),
            bottom: at(item.y + item.height),
        }
    }

    /// The whole pixels of it that lie within `clip`: left, top, width and height.
    fn within(&self, clip: Clip) -> (isize, isize, usize, usize) {
        let clamp = |value: f64, low: isize, high: isize| {
            (value.round() as isize).clamp(low, high.max(low))
        };
        let (left, right) = (
            clamp(self.left, clip.left, clip.right),
            clamp(self.right, clip.left, clip.right),
        );
        let (top, bottom) = (
            clamp(self.top, clip.top, clip.bottom),
            clamp(self.bottom, clip.top, clip.bottom),
        );
        (left, top, (right - left) as usize, (bottom - top) as usize)
    }
}

/// What an item puts on the page, in order: marks in points from the top left of the page, or a picture from a pixel of it.
enum Laid {
    Marks(Vec<Mark>),
    Picture(Picture, isize, isize),
    /// A picture item stretched over a rectangle of pixels: left, top, width and height. Only a PDF has these: a picture
    /// item keeps its own pixels there where the page would only make them larger, and is never a JPEG.
    Stretched(Picture, [f64; 4]),
    /// What lays down a map in a PDF, with the name of its item.
    Ops(MapOps, String),
}

/// What a page is printed as: a PDF is written as the page is laid out.
enum Output<'a> {
    Picture,
    Pdf(&'a mut PdfFile),
}

/// Pixels of a page, from `left` and `top` up to but not including `right` and `bottom`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Clip {
    left: isize,
    top: isize,
    right: isize,
    bottom: isize,
}

impl Clip {
    const NONE: Clip = Clip {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };

    fn width(&self) -> usize {
        (self.right - self.left).max(0) as usize
    }

    fn height(&self) -> usize {
        (self.bottom - self.top).max(0) as usize
    }

    fn within(&self, other: Clip) -> Clip {
        Clip {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right).max(self.left.max(other.left)),
            bottom: self.bottom.min(other.bottom).max(self.top.max(other.top)),
        }
    }
}

/// The pixels a mark may ink, at this many pixels a point.
fn reach(mark: &Mark, pixels_per_point: f32) -> Clip {
    let (mut low, mut high) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    let mut take = |(x, y): (f32, f32), around: f32| {
        low = (low.0.min(x - around), low.1.min(y - around));
        high = (high.0.max(x + around), high.1.max(y + around));
    };
    match mark {
        Mark::Line { points, width, .. } => {
            points.iter().for_each(|point| take(*point, width / 2.0));
        }
        Mark::Fill { corners, .. } => corners.iter().for_each(|corner| take(*corner, 0.0)),
        Mark::Text {
            text, from, size, ..
        } => {
            let writer = Writer::new(*size);
            let width = writer.write(text).width;
            // Letters may lean past their advance.
            let over = size * 0.25;
            take((from.0, from.1 - writer.rise), over);
            take((from.0 + width, from.1 + writer.fall), over);
        }
    }
    if low.0 > high.0 {
        return Clip::NONE;
    }
    Clip {
        left: (low.0 * pixels_per_point).floor() as isize - 1,
        top: (low.1 * pixels_per_point).floor() as isize - 1,
        right: (high.0 * pixels_per_point).ceil() as isize + 1,
        bottom: (high.1 * pixels_per_point).ceil() as isize + 1,
    }
}

/// Lays what was laid over a picture of the part of the page that `canvas` says.
fn compose(picture: &mut Picture, canvas: Clip, laid: Vec<Laid>, pixels_per_point: f32) {
    let shift = (
        -(canvas.left as f32) / pixels_per_point,
        -(canvas.top as f32) / pixels_per_point,
    );
    let mut marks: Vec<Mark> = Vec::new();
    let print = |marks: &mut Vec<Mark>, picture: &mut Picture| {
        let sketch = Sketch {
            marks: marks.drain(..).map(|mark| mark.moved(shift)).collect(),
            ..Sketch::default()
        };
        sketch.print_over(picture, pixels_per_point);
    };
    for laid in laid {
        match laid {
            Laid::Marks(more) => marks.extend(more),
            Laid::Stretched(..) | Laid::Ops(..) => unreachable!("only a PDF has these"),
            Laid::Picture(over, left, top) => {
                print(&mut marks, picture);
                lay_over_within(picture, &over, left - canvas.left, top - canvas.top);
            }
        }
    }
    print(&mut marks, picture);
}

/// Prints a whole layout, or only the item `only` of it on its own, see-through where it draws nothing. It gives the
/// picture, where it begins on the page in pixels, and the area of `only` when it is a map seen from above.
pub(crate) fn print(
    project: &Project,
    layout: &ProjectLayout,
    printing: &Printing,
    only: Option<usize>,
    on_progress: OnProgress,
) -> Result<(MapPicture, (usize, usize), Option<Area>)> {
    check_mistakes(project, layout)?;
    let mut made = None;
    let pages = pages_to_print(project, layout, printing, &mut made, false, on_progress)?;
    let page = pages.into_iter().next().flatten();
    let dots = printing.dots_per_inch;
    let (width_mm, height_mm) = layout.page.size();
    let pixels = |mm: f64, dots: u32| ((mm / 25.4 * f64::from(dots)).round() as usize).max(1);
    let size = |dots: u32| (pixels(width_mm, dots), pixels(height_mm, dots));
    let (width, height) = size(dots);
    if only.is_none() && width.saturating_mul(height) > MOST_PIXELS {
        let fits = (*DOTS_PER_INCH.start()..dots)
            .rev()
            .find(|&dots| size(dots).0 * size(dots).1 <= MOST_PIXELS);
        return Err(Error::new(format!(
            "its page of {width_mm} by {height_mm} mm would be {width} by {height} pixels at {dots} dots per inch, more \
             than {} million{}",
            MOST_PIXELS / 1_000_000,
            match fits {
                Some(dots) => format!(": it fits at {dots} dots per inch"),
                None => ": it is too large to print as a picture".to_owned(),
            }
        )));
    }
    let page_clip = Clip {
        left: 0,
        top: 0,
        right: width as isize,
        bottom: height as isize,
    };
    let pixels_per_point = (f64::from(dots) / 72.0) as f32;
    let LaidPage {
        laid,
        credits,
        notes,
        is_rough,
        area,
    } = lay_out(
        project,
        layout,
        printing,
        page,
        only,
        page_clip,
        &mut Output::Picture,
        on_progress,
    )?;
    // A page is white; an item alone is as large as what it draws.
    let (canvas, paper) = match only {
        None => (page_clip, 255),
        Some(_) => {
            let mut canvas: Option<Clip> = None;
            let mut take = |more: Clip| {
                if more.width() == 0 || more.height() == 0 {
                    return;
                }
                canvas = Some(canvas.map_or(more, |canvas| Clip {
                    left: canvas.left.min(more.left),
                    top: canvas.top.min(more.top),
                    right: canvas.right.max(more.right),
                    bottom: canvas.bottom.max(more.bottom),
                }));
            };
            for laid in &laid {
                match laid {
                    Laid::Marks(marks) => {
                        marks
                            .iter()
                            .for_each(|mark| take(reach(mark, pixels_per_point)));
                    }
                    Laid::Stretched(..) | Laid::Ops(..) => unreachable!("only a PDF has these"),
                    Laid::Picture(picture, left, top) => take(Clip {
                        left: *left,
                        top: *top,
                        right: left + picture.width as isize,
                        bottom: top + picture.height as isize,
                    }),
                }
            }
            (canvas.unwrap_or(Clip::NONE).within(page_clip), 0)
        }
    };
    let (canvas_width, canvas_height) = (canvas.width(), canvas.height());
    if canvas_width.saturating_mul(canvas_height) > MOST_PIXELS {
        return Err(Error::new(format!(
            "its item would be {canvas_width} by {canvas_height} pixels at {dots} dots per inch, more than {} million",
            MOST_PIXELS / 1_000_000
        )));
    }
    let mut picture = Picture {
        width: canvas_width,
        height: canvas_height,
        rgba: vec![paper; canvas_width * canvas_height * 4],
    };
    compose(&mut picture, canvas, laid, pixels_per_point);
    Ok((
        MapPicture {
            drawing: crate::placed::Drawing { picture, is_rough },
            credits,
            notes,
        },
        (canvas.left.max(0) as usize, canvas.top.max(0) as usize),
        area,
    ))
}

/// What a page, or an item of it alone, lays down, in order, with the credits of its maps, what could not be drawn, and
/// the area of the item `only` when it is a map seen from above.
struct LaidPage {
    laid: Vec<Laid>,
    credits: Vec<String>,
    notes: Vec<String>,
    is_rough: bool,
    area: Option<Area>,
}

/// Lays out the items of a page, of the atlas page `page` if there is one, or only the item `only`, with the pictures of
/// map items within `page_clip`.
#[allow(clippy::too_many_arguments)]
fn lay_out(
    project: &Project,
    layout: &ProjectLayout,
    printing: &Printing,
    page: Option<AtlasPage>,
    only: Option<usize>,
    page_clip: Clip,
    output: &mut Output,
    on_progress: OnProgress,
) -> Result<LaidPage> {
    let dots = printing.dots_per_inch;
    let mut credits: Vec<String> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let mut is_rough = false;
    let first_map = layout.items.iter().find_map(|item| match &item.content {
        ItemContent::Map(map) => Some(map.name.as_str()),
        _ => None,
    });
    // The maps that are drawn, and whether their pictures are.
    let wanted = |name: &str| -> Option<bool> {
        let Some(only) = only else {
            return Some(true);
        };
        let item = &layout.items[only];
        match &item.content {
            ItemContent::Map(map) if map.name == name => Some(true),
            ItemContent::Map(map) => {
                (map.marks.as_ref()).and_then(|marks| (marks.map == name).then_some(false))
            }
            ItemContent::Text(text) => {
                let uses_map = text.text.contains("{scale}") || text.text.contains("{crs}");
                let named = text.map.as_deref().or(first_map);
                (named == Some(name) && (uses_map || text.map.is_some())).then_some(false)
            }
            content => (content.map() == Some(name)).then_some(false),
        }
    };
    // Every map item first: the others name them, and may lie under them.
    let needs_keys = |name: &str| {
        (layout.items.iter())
            .any(|item| matches!(&item.content, ItemContent::Legend(legend) if legend.map == name))
    };
    let mut maps: HashMap<&str, DrawnMap> = HashMap::new();
    for (place, item) in layout.items.iter().enumerate() {
        let ItemContent::Map(map) = &item.content else {
            continue;
        };
        let Some(with_picture) = wanted(&map.name) else {
            continue;
        };
        let pixels = Pixels::of(item, dots);
        let clip = match with_picture {
            true => page_clip,
            false => Clip::NONE,
        };
        let pdf = match output {
            Output::Pdf(pdf) if with_picture => Some(&mut **pdf),
            _ => None,
        };
        let drawn = draw_map(
            project,
            item,
            map,
            pixels,
            clip,
            printing,
            page,
            needs_keys(&map.name) && (only.is_none() || !with_picture),
            pdf,
            on_progress,
        )
        .map_err(|error| {
            error.context(format_args!(
                "cannot draw its map {} (item {})",
                map.name,
                place + 1
            ))
        })?;
        if with_picture {
            is_rough |= drawn.1.drawing.is_rough;
            for credit in &drawn.1.credits {
                if !credits.contains(credit) {
                    credits.push(credit.clone());
                }
            }
            notes.extend(
                drawn
                    .1
                    .notes
                    .iter()
                    .map(|note| format!("map {}: {note}", map.name)),
            );
        }
        maps.insert(&map.name, drawn.0);
    }
    let area = only.and_then(|only| match &layout.items[only].content {
        ItemContent::Map(map) => maps.get(map.name.as_str()).and_then(|drawn| drawn.area),
        _ => None,
    });
    let mut laid: Vec<Laid> = Vec::new();
    for (place, item) in layout.items.iter().enumerate() {
        if only.is_some_and(|only| only != place) {
            continue;
        }
        let origin = (
            (item.x * POINTS_PER_MM) as f32,
            (item.y * POINTS_PER_MM) as f32,
        );
        let size = (
            (item.width * POINTS_PER_MM) as f32,
            (item.height * POINTS_PER_MM) as f32,
        );
        let corners = rectangle(origin, size);
        if let Some(colour) = item.background {
            laid.push(Laid::Marks(vec![Mark::Fill {
                corners: corners.clone(),
                colour,
            }]));
        }
        let wrong =
            |error: Error| error.context(format_args!("cannot draw its item {}", place + 1));
        let of_map = |name: &str| {
            maps.get(name).ok_or_else(|| {
                wrong(Error::new(format!(
                    "it is the {} of the map {name}, which the page does not have",
                    item.content.kind()
                )))
            })
        };
        let moved = |marks: Vec<Mark>, to: (f32, f32)| {
            Laid::Marks(marks.into_iter().map(|mark| mark.moved(to)).collect())
        };
        match &item.content {
            ItemContent::Map(map) => {
                let marked = match &map.marks {
                    Some(marks) => {
                        let Some(other) = maps.get(marks.map.as_str()) else {
                            return Err(wrong(Error::new(format!(
                                "it marks where the map {} lies, which the page does not have",
                                marks.map
                            ))));
                        };
                        Some((marks, other.area, other.crs.clone()))
                    }
                    None => None,
                };
                let drawn = maps.get_mut(map.name.as_str()).expect("each map is drawn");
                if let Some((picture, left, top)) = drawn.picture.take() {
                    laid.push(Laid::Picture(picture, left, top));
                }
                if let Some(ops) = drawn.ops.take() {
                    laid.push(Laid::Ops(ops, map.name.clone()));
                }
                laid.push(moved(drawn.grid.marks.clone(), origin));
                if let Some((marks, area, crs)) = marked {
                    match (drawn.area, area) {
                        (Some(own), Some(area)) => {
                            let lines =
                                locator(marks, area, crs.as_ref(), own, drawn.crs.as_ref(), size)
                                    .map_err(wrong)?;
                            laid.push(moved(lines, origin));
                        }
                        (None, _) => notes.push(format!(
                            "item {}: where the map {} lies is not marked: this map is seen in 3D",
                            place + 1,
                            marks.map
                        )),
                        (_, None) => notes.push(format!(
                            "item {}: where the map {} lies is not marked: it is seen in 3D",
                            place + 1,
                            marks.map
                        )),
                    }
                }
            }
            ItemContent::Legend(legend) => {
                let drawn = of_map(&legend.map)?;
                let (placed, note) = legend_marks(legend, drawn, size);
                laid.push(moved(placed, origin));
                notes.extend(note.map(|note| format!("item {}: {note}", place + 1)));
            }
            ItemContent::ScaleBar(bar) => {
                let drawn = of_map(&bar.map)?;
                let Some(area) = drawn.area else {
                    notes.push(format!(
                        "item {}: the scale bar is left out: the map {} is seen in 3D",
                        place + 1,
                        bar.map
                    ));
                    continue;
                };
                let map_size = map_points(&layout.items, &bar.map);
                let longest = (size.0 - 2.0 * PADDING - 30.0).max(10.0);
                let scale_bar = crate::decorations::ScaleBar {
                    units: bar.units,
                    place: crate::decorations::Place::BottomLeft,
                };
                match scale_bar_within(&scale_bar, area, drawn.crs.as_ref(), map_size, longest) {
                    Ok(bar) => {
                        let at = (origin.0, origin.1 + (size.1 - bar.size.1) / 2.0);
                        laid.push(moved(bar.marks, at));
                        notes.extend(bar.note.map(|note| format!("item {}: {note}", place + 1)));
                    }
                    Err(note) => notes.push(format!("item {}: {note}", place + 1)),
                }
            }
            ItemContent::NorthArrow(arrow) => {
                let drawn = of_map(&arrow.map)?;
                let map_size = map_points(&layout.items, &arrow.map);
                let north = crate::decorations::NorthArrow {
                    north: arrow.north,
                    place: crate::decorations::Place::TopRight,
                };
                let arrow = north_arrow_within(
                    &north,
                    drawn.area,
                    drawn.crs.as_ref(),
                    map_size,
                    -drawn.heading,
                );
                let wide = arrow.size.0;
                let factor = size.0.min(size.1) / wide.max(1.0);
                let side = wide * factor;
                let at = (
                    origin.0 + (size.0 - side) / 2.0,
                    origin.1 + (size.1 - side) / 2.0,
                );
                let placed = (arrow.marks.into_iter()).map(|mark| mark.scaled(factor).moved(at));
                laid.push(Laid::Marks(placed.collect()));
                notes.extend(arrow.note.map(|note| format!("item {}: {note}", place + 1)));
            }
            ItemContent::Text(text) => {
                let named = text.map.as_deref().or(first_map);
                let uses_map = text.text.contains("{scale}") || text.text.contains("{crs}");
                let drawn = match named {
                    Some(name) if uses_map || text.map.is_some() => Some(of_map(name)?),
                    _ => None,
                };
                if uses_map && drawn.is_none() {
                    return Err(wrong(Error::new(
                        "it names {scale} or {crs}, and the page has no map",
                    )));
                }
                let (placed, note) =
                    text_marks(text, drawn, printing, page, size).map_err(wrong)?;
                laid.push(moved(placed, origin));
                notes.extend(note.map(|note| format!("item {}: {note}", place + 1)));
            }
            ItemContent::Picture(picture) => {
                let pixels = Pixels::of(item, dots);
                let keep_smaller = matches!(output, Output::Pdf(_));
                let fitted =
                    fitted_picture(&picture.file, pixels, keep_smaller).map_err(|error| {
                        wrong(error.context(format_args!("cannot read {}", picture.file.display())))
                    })?;
                if let Some((fitted, place)) = fitted {
                    let is_exact =
                        fitted.width as f64 == place[2] && fitted.height as f64 == place[3];
                    laid.push(match is_exact && !keep_smaller {
                        true => Laid::Picture(fitted, place[0] as isize, place[1] as isize),
                        false => Laid::Stretched(fitted, place),
                    });
                }
            }
        }
        if let Some(frame) = item.frame
            && frame.width > 0.0
        {
            let mut around = corners;
            around.push(around[0]);
            laid.push(Laid::Marks(vec![Mark::Line {
                points: around,
                width: frame.width,
                colour: frame.colour,
            }]));
        }
    }
    Ok(LaidPage {
        laid,
        credits,
        notes,
        is_rough,
        area,
    })
}

/// Writes a layout as a PDF file of these pages: of its atlas, or `None` for a layout without one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn print_pdf(
    project: &Project,
    layout: &ProjectLayout,
    file: &Path,
    sources: &[&Path],
    overwrite: bool,
    printing: &Printing,
    pages: &[Option<AtlasPage>],
    on_progress: OnProgress,
) -> Result<PrintedPdf> {
    let dots = printing.dots_per_inch;
    let (width_mm, height_mm) = layout.page.size();
    let pixels = |mm: f64| ((mm / 25.4 * f64::from(dots)).round() as isize).max(1);
    let page_clip = Clip {
        left: 0,
        top: 0,
        right: pixels(width_mm),
        bottom: pixels(height_mm),
    };
    let size = (width_mm * POINTS_PER_MM, height_mm * POINTS_PER_MM);
    let pixels_per_point = f64::from(dots) / 72.0;
    let cannot = |error: std::io::Error| Error::new(error.to_string());
    let cannot_write =
        |error: Error| error.context(format_args!("cannot write {}", file.display()));
    let new = NewFile::create(file, sources, overwrite).map_err(cannot_write)?;
    let out =
        (std::fs::File::create_new(new.path())).map_err(|error| cannot_write(cannot(error)))?;
    let mut pdf = Pdf::new(std::io::BufWriter::new(out), printing.jpeg)
        .map_err(|error| cannot_write(cannot(error)))?;
    let count = pages.len();
    let mut credits: Vec<String> = Vec::new();
    let mut noted: Vec<(String, Vec<usize>)> = Vec::new();
    let mut is_rough = false;
    for (index, &page) in pages.iter().enumerate() {
        // The progress of all the pages.
        let mut on_page =
            |done: f64| on_progress((index as f64 + done.clamp(0.0, 1.0)) / count as f64);
        // The pictures of maps are written into the file as they are drawn.
        let laid = lay_out(
            project,
            layout,
            printing,
            page,
            None,
            page_clip,
            &mut Output::Pdf(&mut pdf),
            &mut on_page,
        );
        let laid = match (laid, page) {
            (Ok(laid), _) => laid,
            (Err(error), None) => return Err(error),
            (Err(error), Some(page)) => {
                return Err(error.context(format_args!("its page {}", page.page + 1)));
            }
        };
        is_rough |= laid.is_rough;
        for credit in laid.credits {
            if !credits.contains(&credit) {
                credits.push(credit);
            }
        }
        for note in laid.notes {
            match noted.iter_mut().find(|(seen, _)| *seen == note) {
                Some((_, on)) => on.push(index + 1),
                None => noted.push((note, vec![index + 1])),
            }
        }
        let ops = page_ops(&mut pdf, &laid.laid, size, pixels_per_point)
            .map_err(|error| cannot_write(cannot(error)))?;
        pdf.add_page(ops, size)
            .map_err(|error| cannot_write(cannot(error)))?;
    }
    let about = About {
        title: &layout.name,
        credits: &credits,
    };
    let write = || -> Result<()> {
        let out = pdf.finish(&about).map_err(cannot)?;
        out.into_inner()
            .map_err(|error| cannot(error.into_error()))?;
        new.finish()
    };
    write().map_err(cannot_write)?;
    Ok(PrintedPdf {
        credits,
        notes: notes_of_pages(noted, count),
        is_rough,
    })
}

/// What lays down a page that has been laid out, in a PDF: its marks, pictures and maps.
fn page_ops(
    pdf: &mut PdfFile,
    laid: &[Laid],
    size: (f64, f64),
    pixels_per_point: f64,
) -> std::io::Result<Ops> {
    let mut ops = pdf.page_ops(size.1);
    for laid in laid {
        match laid {
            Laid::Marks(marks) => marks.iter().for_each(|mark| pdf.mark(&mut ops, mark)),
            Laid::Picture(picture, left, top) => {
                let at = |pixels: f64| pixels / pixels_per_point;
                let place = (
                    at(*left as f64),
                    at(*top as f64),
                    at(picture.width as f64),
                    at(picture.height as f64),
                );
                // The picture of a map seen in 3D.
                pdf.picture(&mut ops, picture, place, true)?;
            }
            Laid::Stretched(picture, [left, top, width, height]) => {
                let at = |pixels: f64| pixels / pixels_per_point;
                let place = (at(*left), at(*top), at(*width), at(*height));
                // A picture item keeps its pixels as they are.
                pdf.picture(&mut ops, picture, place, false)?;
            }
            Laid::Ops(map, name) => {
                let ([left, top], [width, height]) = (map.at, map.size);
                let to_points = 1.0 / pixels_per_point;
                let (left, top) = (left as f64 * to_points, top as f64 * to_points);
                if let Some(on_earth) = &map.on_earth {
                    let (right, bottom) = (
                        left + width as f64 * to_points,
                        top + height as f64 * to_points,
                    );
                    let place = [left, top, right, bottom];
                    pdf.place_on_earth(name, place, size.1, on_earth.clone());
                }
                ops.raw("q");
                ops.op(&[to_points, 0.0, 0.0, to_points, left, top], "cm");
                // Only the part of the item on the page: lines and labels reach past it.
                ops.op(&[0.0, 0.0, width as f64, height as f64], "re W n");
                ops.append(&map.ops);
                ops.raw("Q");
            }
        }
    }
    Ok(ops)
}

/// The size in points of the map item of this name.
fn map_points(items: &[PageItem<usize>], name: &str) -> (f32, f32) {
    let item = items
        .iter()
        .find(|item| matches!(&item.content, ItemContent::Map(map) if map.name == name));
    item.map_or((1.0, 1.0), |item| {
        (
            (item.width * POINTS_PER_MM) as f32,
            (item.height * POINTS_PER_MM) as f32,
        )
    })
}

fn rectangle((x, y): (f32, f32), (width, height): (f32, f32)) -> Vec<(f32, f32)> {
    vec![
        (x, y),
        (x + width, y),
        (x + width, y + height),
        (x, y + height),
    ]
}

/// Draws a map item, with the picture of its part within `clip`, a part of the page, on the atlas page `page` if there is
/// one.
#[allow(clippy::too_many_arguments)]
fn draw_map(
    project: &Project,
    item: &PageItem<usize>,
    map: &MapItem,
    pixels: Pixels,
    clip: Clip,
    printing: &Printing,
    page: Option<AtlasPage>,
    needs_keys: bool,
    pdf: Option<&mut PdfFile>,
    on_progress: OnProgress,
) -> Result<(DrawnMap, MapPicture)> {
    let theme = map.theme.as_deref();
    let (drawn, scene) = match &map.place {
        MapPlace::View(view) => project.as_drawn(Some(usize::from(*view)), theme, None)?,
        MapPlace::Bookmark(name) => project.as_drawn(None, theme, Some(name))?,
        &MapPlace::Area {
            west,
            south,
            east,
            north,
        } => {
            let mut at = project.clone();
            at.view = Some(Area {
                west,
                south,
                east,
                north,
            });
            at.as_drawn(None, theme, None)?
        }
    };
    let (left, top, width, height) = pixels.within(clip);
    let points = (item.width * POINTS_PER_MM, item.height * POINTS_PER_MM);
    let pixels_per_point = (f64::from(printing.dots_per_inch) / 72.0) as f32;
    let mut notes = Vec::new();
    let is_pdf = pdf.is_some();
    if let Some(scene) = scene {
        if is_pdf {
            notes.push("the PDF does not place it on the earth: it is seen in 3D".to_owned());
        }
        let Some(in_3d) = printing.in_3d else {
            return Err(Error::new(
                "it is seen in 3D, which this program cannot print",
            ));
        };
        if map.scale.is_some() {
            notes.push("its scale is left out: it is seen in 3D".to_owned());
        }
        if map.grid.is_some() {
            notes.push("its grid is left out: it is seen in 3D".to_owned());
        }
        if map.follows.is_some() && page.is_some() {
            notes.push("it does not follow the feature of the page: it is seen in 3D".to_owned());
        }
        let keys = match needs_keys {
            true => Some(drawn.keys(printing.own, on_progress)?),
            false => None,
        };
        let whole = (
            ((pixels.right - pixels.left).round() as usize).max(1),
            ((pixels.bottom - pixels.top).round() as usize).max(1),
        );
        let mut credits = Vec::new();
        let picture = match width > 0 && height > 0 {
            true => {
                let mut seen = in_3d(&drawn, &scene, whole, on_progress).map_err(Error::new)?;
                notes.append(&mut seen.notes);
                credits = seen.credits;
                let picture = seen.drawing.picture;
                // Only the part on the page.
                let (from_left, from_top) = (
                    (left as f64 - pixels.left).round().max(0.0) as usize,
                    (top as f64 - pixels.top).round().max(0.0) as usize,
                );
                Some((cut(&picture, from_left, from_top, width, height), left, top))
            }
            false => None,
        };
        let drawn_map = DrawnMap {
            area: None,
            crs: drawn.crs.clone(),
            scale: None,
            heading: scene.camera.heading,
            project: drawn,
            keys,
            picture,
            ops: None,
            grid: Sketch::default(),
        };
        let picture = MapPicture {
            drawing: crate::placed::Drawing {
                picture: Picture {
                    width: 0,
                    height: 0,
                    rgba: Vec::new(),
                },
                is_rough: false,
            },
            credits,
            notes,
        };
        return Ok((drawn_map, picture));
    }
    let scale = map.scale;
    // The part of it on the page, on the map.
    let mut part = None;
    let following = map.follows.zip(page);
    let mut has_no_place = false;
    let mut frame = |place: Area, crs: Option<&Crs>| -> Result<ItemFrame> {
        let place = match following {
            Some((margin, page)) => match page.pages.extent_on(page.page, crs)? {
                Some(feature) => around_feature(feature, margin, place),
                None => {
                    has_no_place = true;
                    place
                }
            },
            None => place,
        };
        let middle = (
            (place.west + place.east) / 2.0,
            (place.south + place.north) / 2.0,
        );
        let fitted = (place.width() / points.0).max(place.height() / points.1);
        let per_point = match scale {
            None => fitted,
            Some(scale) => {
                let ruler = Ruler::new(crs)?;
                let Some(per_point) = units_at_scale(&ruler, middle, fitted, scale) else {
                    return Err(Error::new(match crs {
                        None => {
                            "it has a scale, and the map has no coordinate system to measure it by"
                        }
                        Some(_) => "it has a scale, and its middle is nowhere on the earth",
                    }));
                };
                per_point
            }
        };
        let whole = Area {
            west: middle.0 - per_point * points.0 / 2.0,
            east: middle.0 + per_point * points.0 / 2.0,
            south: middle.1 - per_point * points.1 / 2.0,
            north: middle.1 + per_point * points.1 / 2.0,
        };
        let across = |pixel: f64| {
            whole.west + (pixel - pixels.left) / (pixels.right - pixels.left) * whole.width()
        };
        let down = |pixel: f64| {
            whole.north - (pixel - pixels.top) / (pixels.bottom - pixels.top) * whole.height()
        };
        // Off the page, a pixel stands in for it.
        let (width, height) = (width.max(1), height.max(1));
        let drawn = Area {
            west: across(left as f64),
            east: across((left + width as isize) as f64),
            north: down(top as f64),
            south: down((top + height as isize) as f64),
        };
        part = Some(drawn);
        Ok(ItemFrame {
            whole,
            drawn,
            width,
            height,
        })
    };
    let focus = page.and_then(|page| page.pages.focus(page.page));
    let on_page = drawn.draw_on_page(
        &mut frame,
        needs_keys,
        pixels_per_point,
        printing.web,
        printing.own,
        focus,
        pdf,
        on_progress,
    )?;
    if has_no_place {
        notes.push("it shows its own place: the feature of the page lies nowhere on it".to_owned());
    }
    let area = on_page.area;
    // In a PDF, where its corners lie on the earth: from the bottom left, up, then across.
    let on_earth = match (is_pdf, &on_page.crs, part) {
        (false, ..) | (_, _, None) => None,
        (true, None, _) => {
            notes.push(
                "the PDF does not place it on the earth: the map has no coordinate system"
                    .to_owned(),
            );
            None
        }
        (true, Some(crs), Some(part)) => {
            let corners = [
                (part.west, part.south),
                (part.west, part.north),
                (part.east, part.north),
                (part.east, part.south),
            ];
            match crs.on_earth(&corners) {
                Ok(on_earth) => Some(on_earth),
                Err(error) => {
                    notes.push(format!("the PDF does not place it on the earth: {error}"));
                    None
                }
            }
        }
    };
    let ruler = Ruler::new(on_page.crs.as_ref()).ok();
    let middle = (
        (area.west + area.east) / 2.0,
        (area.south + area.north) / 2.0,
    );
    let measured = ruler.and_then(|ruler| paper_scale(&ruler, middle, area.width() / points.0));
    let mut grid = Sketch::default();
    if map.grid.is_some() {
        let decorations = Decorations {
            grid: map.grid,
            ..Decorations::default()
        };
        grid = decorations.sketch(
            area,
            on_page.crs.as_ref(),
            (points.0 as f32, points.1 as f32),
        );
        notes.append(&mut grid.notes);
    }
    let mut picture = on_page.picture;
    let drawn_picture = std::mem::replace(
        &mut picture.drawing.picture,
        Picture {
            width: 0,
            height: 0,
            rgba: Vec::new(),
        },
    );
    picture.notes.extend(notes);
    let drawn_map = DrawnMap {
        area: Some(area),
        crs: on_page.crs,
        scale: measured,
        heading: 0.0,
        project: drawn,
        keys: on_page.keys,
        picture: (width > 0 && height > 0 && on_page.ops.is_none()).then_some((
            drawn_picture,
            left,
            top,
        )),
        ops: (on_page.ops)
            .filter(|_| width > 0 && height > 0)
            .map(|ops| MapOps {
                ops,
                at: [left, top],
                size: [width, height],
                on_earth,
            }),
        grid,
    };
    Ok((drawn_map, picture))
}

/// How many times smaller than the earth a map on paper is, at a place where a point of paper is this long in units of the
/// map. `None` without a known place on the earth.
fn paper_scale(ruler: &Ruler, place: (f64, f64), units_per_point: f64) -> Option<f64> {
    let in_window = ruler.scale(place, units_per_point)?;
    Some(in_window * PAPER_POINTS_PER_METRE / POINTS_PER_METRE)
}

/// How long a point of paper is in units of the map where the map is so many times smaller than the earth, sought from a
/// length to begin with. That may be of a view as wide as the earth, whose scale says little of the scale nearer by, so it
/// is measured again at what each measure gives. The way over the earth between two places on a parallel has a longest, so no
/// view may be as wide as the scale asks: then it is that of a short way there. `None` without a known place on the earth.
fn units_at_scale(ruler: &Ruler, place: (f64, f64), from: f64, scale: f64) -> Option<f64> {
    // A wide map reaches beyond where its coordinate system places anything, and a narrower one does not.
    let mut units = (std::iter::successors(Some(from), |units| Some(units / 2.0)).take(64))
        .find(|&units| paper_scale(ruler, place, units).is_some())?;
    let short = units / 1024.0;
    let mut change = f64::INFINITY;
    for _ in 0..32 {
        let Some(measured) = paper_scale(ruler, place, units) else {
            change = f64::INFINITY;
            break;
        };
        let next = units * scale / measured;
        change = (next / units - 1.0).abs();
        units = next;
        if change < 1e-9 {
            break;
        }
    }
    match change < 1e-3 {
        true => Some(units),
        false => Some(short * scale / paper_scale(ruler, place, short)?),
    }
}

/// The part of a picture that begins at a pixel, at most so large.
fn cut(picture: &Picture, left: usize, top: usize, width: usize, height: usize) -> Picture {
    let width = width.min(picture.width.saturating_sub(left));
    let height = height.min(picture.height.saturating_sub(top));
    let mut rgba = Vec::with_capacity(width * height * 4);
    for row in top..top + height {
        let start = (row * picture.width + left) * 4;
        rgba.extend_from_slice(&picture.rgba[start..start + width * 4]);
    }
    Picture {
        width,
        height,
        rgba,
    }
}

/// Lays a picture over the page from a pixel, as far as the page reaches. Where it is see-through, the page shows.
fn lay_over(page: &mut Picture, picture: &Picture, left: usize, top: usize) {
    let width = picture.width.min(page.width.saturating_sub(left));
    let height = picture.height.min(page.height.saturating_sub(top));
    for row in 0..height {
        for column in 0..width {
            let from = (row * picture.width + column) * 4;
            let to = ((top + row) * page.width + left + column) * 4;
            let alpha = u32::from(picture.rgba[from + 3]);
            if alpha == 0 {
                continue;
            }
            let below_alpha = u32::from(page.rgba[to + 3]);
            if below_alpha == 255 {
                for channel in 0..3 {
                    let over = u32::from(picture.rgba[from + channel]);
                    let below = u32::from(page.rgba[to + channel]);
                    page.rgba[to + channel] =
                        ((over * alpha + below * (255 - alpha) + 127) / 255) as u8;
                }
                continue;
            }
            // Over a see-through page, as an item alone is.
            let above = alpha as f32 / 255.0;
            let below = below_alpha as f32 / 255.0 * (1.0 - above);
            let all = above + below;
            for channel in 0..3 {
                let over = f32::from(picture.rgba[from + channel]);
                let under = f32::from(page.rgba[to + channel]);
                page.rgba[to + channel] = ((over * above + under * below) / all).round() as u8;
            }
            page.rgba[to + 3] = (all * 255.0).round() as u8;
        }
    }
}

/// The same from a pixel that may lie off the page, to the left or above.
fn lay_over_within(page: &mut Picture, picture: &Picture, left: isize, top: isize) {
    let (from_left, from_top) = ((-left).max(0) as usize, (-top).max(0) as usize);
    let part = cut(picture, from_left, from_top, picture.width, picture.height);
    lay_over(page, &part, left.max(0) as usize, top.max(0) as usize);
}

/// The most pixels of a picture file that is read.
const MOST_PICTURE_PIXELS: usize = 400 * 1000 * 1000;

/// A PNG or JPEG file as large as fits in `pixels`, centred, with where it lies on the page in whole pixels: left, top,
/// width and height. With `keep_smaller`, a picture that would be made larger keeps its own pixels instead, which are
/// then fewer than those of where it lies. `None` when it is too small to show.
fn fitted_picture(
    file: &Path,
    pixels: Pixels,
    keep_smaller: bool,
) -> Result<Option<(Picture, [f64; 4])>> {
    let is_known = (file.extension().and_then(|it| it.to_str()))
        .is_some_and(|ending| ["png", "jpg", "jpeg"].contains(&ending.to_lowercase().as_str()));
    if !is_known {
        return Err(Error::new(
            "it is not a PNG or JPEG file, which are the kinds a page shows",
        ));
    }
    let dataset =
        engine::open_read_only(file, GdalOpenFlags::GDAL_OF_RASTER, &["PNG", "JPEG"], &[])?
            .ok_or_else(|| Error::new("it is not a PNG or JPEG picture"))?;
    let (width, height) = dataset.raster_size();
    if width == 0 || height == 0 || width.saturating_mul(height) > MOST_PICTURE_PIXELS {
        return Err(Error::new("it has no pixels, or too many"));
    }
    let (room_width, room_height) = (pixels.right - pixels.left, pixels.bottom - pixels.top);
    let factor = (room_width / width as f64).min(room_height / height as f64);
    let (fitted_width, fitted_height) = (
        (width as f64 * factor).round() as usize,
        (height as f64 * factor).round() as usize,
    );
    if fitted_width == 0 || fitted_height == 0 {
        return Ok(None);
    }
    let left = pixels.left + (room_width - fitted_width as f64) / 2.0;
    let top = pixels.top + (room_height - fitted_height as f64) / 2.0;
    let place = [
        left.round(),
        top.round(),
        fitted_width as f64,
        fitted_height as f64,
    ];
    let (fitted_width, fitted_height, factor) = match keep_smaller && factor > 1.0 {
        true => (width, height, 1.0),
        false => (fitted_width, fitted_height, factor),
    };
    let bands = dataset.raster_count();
    let read = |number: usize| -> Result<Vec<u8>> {
        let band = dataset.rasterband(number)?;
        let alg = match factor < 1.0 {
            true => ResampleAlg::Average,
            false => ResampleAlg::Bilinear,
        };
        let buffer = band.read_as::<u8>(
            (0, 0),
            (width, height),
            (fitted_width, fitted_height),
            Some(alg),
        )?;
        Ok(buffer.data().to_vec())
    };
    let pixels_count = fitted_width * fitted_height;
    let mut rgba = vec![255; pixels_count * 4];
    let palette = match bands {
        1 => dataset.rasterband(1)?.color_table().map(|table| {
            (0..table.entry_count())
                .map(|entry| {
                    table.entry_as_rgb(entry).map_or([0, 0, 0, 0], |colour| {
                        let part = |value: i16| value.clamp(0, 255) as u8;
                        [
                            part(colour.r),
                            part(colour.g),
                            part(colour.b),
                            part(colour.a),
                        ]
                    })
                })
                .collect::<Vec<[u8; 4]>>()
        }),
        _ => None,
    };
    match (bands, palette) {
        (1, Some(palette)) => {
            // A palette is read by the nearest value: an average of two colours' numbers is a third colour.
            let band = dataset.rasterband(1)?;
            let buffer = band.read_as::<u8>(
                (0, 0),
                (width, height),
                (fitted_width, fitted_height),
                Some(ResampleAlg::NearestNeighbour),
            )?;
            for (pixel, value) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(buffer.data()) {
                *pixel = palette
                    .get(usize::from(*value))
                    .copied()
                    .unwrap_or([0, 0, 0, 0]);
            }
        }
        (1 | 2, _) => {
            let grey = read(1)?;
            let alpha = if bands == 2 { Some(read(2)?) } else { None };
            for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let level = grey[index];
                *pixel = [
                    level,
                    level,
                    level,
                    alpha.as_ref().map_or(255, |alpha| alpha[index]),
                ];
            }
        }
        (3 | 4, _) => {
            let parts: Vec<Vec<u8>> = (1..=bands).map(read).collect::<Result<_>>()?;
            for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                for (channel, part) in parts.iter().enumerate() {
                    pixel[channel] = part[index];
                }
            }
        }
        _ => {
            return Err(Error::new(format!(
                "it has {bands} bands, and a picture has 1 to 4"
            )));
        }
    }
    let picture = Picture {
        width: fitted_width,
        height: fitted_height,
        rgba,
    };
    Ok(Some((picture, place)))
}

/// A line of text that fits in `room` points, shortened with an ellipsis where it does not.
fn fitting(text: &str, writer: &Writer, room: f32) -> String {
    if writer.write(text).width <= room {
        return text.to_owned();
    }
    let mut letters: Vec<char> = text.chars().collect();
    while !letters.is_empty() {
        letters.pop();
        let shorter: String = letters.iter().collect::<String>().trim_end().to_owned() + "…";
        if writer.write(&shorter).width <= room {
            return shorter;
        }
    }
    String::new()
}

fn text_at(text: String, size: f32, from: (f32, f32), colour: [u8; 4]) -> Mark {
    let writer = Writer::new(size);
    Mark::Text {
        text,
        from,
        size,
        rise: writer.rise,
        colour,
    }
}

/// A line with `{feature.COLUMN}` filled in from the feature of an atlas page, and whether it was left as it is since there
/// is no page. A column that the atlas's layer lacks is an error.
pub(crate) fn feature_fields(line: &str, page: Option<AtlasPage>) -> Result<(String, bool)> {
    const FIELD: &str = "{feature.";
    let mut filled = String::new();
    let mut rest = line;
    let mut left_as_typed = false;
    while let Some(start) = rest.find(FIELD) {
        let after = &rest[start + FIELD.len()..];
        let Some(end) = after.find('}') else {
            break;
        };
        let column = &after[..end];
        filled.push_str(&rest[..start]);
        match page {
            Some(page) => match page.pages.value(page.page, column) {
                Some(value) => filled.push_str(&value),
                None => {
                    return Err(Error::new(format!(
                        "it names the column {column}, which the layer of the atlas does not have"
                    )));
                }
            },
            None => {
                filled.push_str(&rest[start..start + FIELD.len() + end + 1]);
                left_as_typed = true;
            }
        }
        rest = &after[end + 1..];
    }
    filled.push_str(rest);
    Ok((filled, left_as_typed))
}

/// What a map that follows a feature shows: the feature with `margin` percent of its width and height around it, or, for a
/// point, the place it would show moved to the middle of the feature. At a scale of the map's own, only the middle counts.
fn around_feature(feature: Area, margin: f64, place: Area) -> Area {
    let (x, y) = feature.centre();
    if !(feature.width() > 0.0 || feature.height() > 0.0) {
        let (width, height) = (place.width() / 2.0, place.height() / 2.0);
        return Area {
            west: x - width,
            east: x + width,
            south: y - height,
            north: y + height,
        };
    }
    let (across, up) = (
        feature.width() * margin / 100.0,
        feature.height() * margin / 100.0,
    );
    Area {
        west: feature.west - across,
        east: feature.east + across,
        south: feature.south - up,
        north: feature.north + up,
    }
}

/// A rectangle where the area `marked`, in the system `from`, lies on a map item that shows `area` in the system `to`, `size`
/// points wide and high: lines in points from the item's top left, cut off at its edges.
fn locator(
    marks: &Marks,
    marked: Area,
    from: Option<&Crs>,
    area: Area,
    to: Option<&Crs>,
    size: (f32, f32),
) -> Result<Vec<Mark>> {
    // Each side in pieces, which stay straight in the same system and bend in another.
    const PIECES: usize = 32;
    let corners = [
        (marked.west, marked.north),
        (marked.east, marked.north),
        (marked.east, marked.south),
        (marked.west, marked.south),
        (marked.west, marked.north),
    ];
    let mut ring: Vec<(f64, f64)> = Vec::new();
    for pair in corners.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        for step in 0..PIECES {
            let t = step as f64 / PIECES as f64;
            ring.push((x0 + (x1 - x0) * t, y0 + (y1 - y0) * t));
        }
    }
    ring.push(corners[4]);
    if let (Some(from), Some(to)) = (from, to)
        && let Some(conversion) = crate::crs::Conversion::between(from, to)?
    {
        conversion.convert(&mut ring);
    }
    let in_points = |(x, y): (f64, f64)| {
        let point = (
            (x - area.west) / area.width() * f64::from(size.0),
            (area.north - y) / area.height() * f64::from(size.1),
        );
        (point.0.is_finite() && point.1.is_finite()).then_some(point)
    };
    let points: Vec<Option<(f64, f64)>> = ring.into_iter().map(in_points).collect();
    let pieces =
        crate::decorations::clipped_pieces(&points, (f64::from(size.0), f64::from(size.1)));
    let line = |piece: Vec<(f64, f64)>| Mark::Line {
        points: (piece.into_iter())
            .map(|(x, y)| (x as f32, y as f32))
            .collect(),
        width: marks.width,
        colour: marks.colour,
    };
    Ok(pieces.into_iter().map(line).collect())
}

/// A scale as people write it, such as 1:25,000.
fn scale_text(scale: f64) -> String {
    let digits = format!("{}", scale.round().max(1.0) as u64);
    let mut grouped = String::new();
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("1:{grouped}")
}

/// The lines of a text item with its fields filled in, from the top left of a rectangle `size` points wide and high, on the
/// atlas page `page` if there is one.
fn text_marks(
    text: &TextItem,
    map: Option<&DrawnMap>,
    printing: &Printing,
    page: Option<AtlasPage>,
    size: (f32, f32),
) -> Result<(Vec<Mark>, Option<String>)> {
    let mut note = None;
    let scale = match map {
        Some(map) => match map.scale {
            Some(scale) => scale_text(scale),
            None => {
                if text.text.contains("{scale}") {
                    note = Some(match map.area {
                        None => "{scale} is left out: its map is seen in 3D".to_owned(),
                        Some(_) => {
                            "{scale} is left out: the scale of its map is not known".to_owned()
                        }
                    });
                }
                String::new()
            }
        },
        None => String::new(),
    };
    let crs = map.map_or(String::new(), |map| match &map.crs {
        Some(crs) => crs.name.clone(),
        None => "no coordinate system".to_owned(),
    });
    let writer = Writer::new(text.size);
    let height = (writer.rise + writer.fall) * 1.2;
    let mut marks = Vec::new();
    let (number, count) = page.map_or((1, 1), |page| (page.page + 1, page.pages.len()));
    for (row, line) in text.text.split('\n').enumerate() {
        // A tab has no letter in the font.
        let line = line
            .replace('\t', " ")
            .replace("{date}", &printing.date)
            .replace("{project}", &printing.project)
            .replace("{scale}", &scale)
            .replace("{crs}", &crs)
            .replace("{pages}", &count.to_string())
            .replace("{page}", &number.to_string());
        let (line, left_as_typed) = feature_fields(&line, page)?;
        if left_as_typed {
            note = Some("{feature...} is left as it is: the layout is not an atlas".to_owned());
        }
        let width = writer.write(&line).width;
        let x = match text.align {
            Align::Left => 0.0,
            Align::Centre => (size.0 - width) / 2.0,
            Align::Right => size.0 - width,
        };
        let y = row as f32 * height + writer.rise;
        marks.push(text_at(line, text.size, (x, y), text.colour));
    }
    Ok((marks, note))
}

/// A row of a legend.
enum Row {
    Title(String),
    Group(String, usize),
    Layer(String, usize),
    /// A swatch and its words, how deep in groups.
    Swatch([u8; 4], Symbol, f32, String, usize, f32),
    Ramp(Vec<[u8; 4]>, usize),
    Ends(String, String, usize),
    Words(String, usize, f32),
}

impl Row {
    fn height(&self) -> f32 {
        let line = |size: f32| {
            let writer = Writer::new(size);
            writer.rise + writer.fall
        };
        match self {
            Row::Title(_) => line(TITLE_SIZE) + 2.0,
            Row::Group(..) => line(GROUP_SIZE),
            Row::Layer(..) => line(LAYER_SIZE),
            Row::Swatch(.., size) => line(*size).max(SWATCH.1),
            Row::Ramp(..) => SWATCH.1,
            Row::Ends(..) | Row::Words(..) => line(ENTRY_SIZE),
        }
    }
}

/// What a legend shows of the layers of its map, placed in a rectangle `size` points wide and high, from its top left, and
/// a note when not all of it fits.
fn legend_marks(
    legend: &LegendItem<usize>,
    map: &DrawnMap,
    size: (f32, f32),
) -> (Vec<Mark>, Option<String>) {
    let mut rows = Vec::new();
    if !legend.title.trim().is_empty() {
        rows.push(Row::Title(legend.title.clone()));
    }
    let project = &map.project;
    // The groups around each layer, from the outermost in.
    let mut groups_of: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut around: Vec<usize> = Vec::new();
    for row in &project.arranged.rows {
        around.truncate(row.depth);
        match row.is_group {
            true => around.push(row.place),
            false => _ = groups_of.insert(row.place, around.clone()),
        }
    }
    let mut named: Vec<usize> = Vec::new();
    for shown in map.keys.iter().flatten() {
        if legend.left_out.contains(&shown.place) {
            continue;
        }
        let groups = groups_of.get(&shown.place).cloned().unwrap_or_default();
        // Headings of the groups not named yet; a group left behind is not named again.
        let same = named
            .iter()
            .zip(&groups)
            .take_while(|(one, other)| one == other)
            .count();
        named.truncate(same);
        for (depth, group) in groups.iter().enumerate().skip(same) {
            if let Some(found) = project.arranged.groups.get(*group) {
                rows.push(Row::Group(found.name.clone(), depth));
            }
            named.push(*group);
        }
        let depth = groups.len();
        let name = project
            .layers
            .get(shown.place)
            .map_or(String::new(), |layer| layer.name.clone());
        let (symbol, fill, by) = match &shown.vector {
            Some((key, fill)) => (key.symbol, *fill, key.by.clone()),
            None => (Symbol::Square, 1.0, None),
        };
        match &shown.key {
            Some(LegendKey::One(colour)) => {
                rows.push(Row::Swatch(*colour, symbol, fill, name, depth, LAYER_SIZE));
                continue;
            }
            _ => rows.push(Row::Layer(name, depth)),
        }
        if let Some(by) = by {
            rows.push(Row::Words(by, depth, ENTRY_SIZE));
        }
        match &shown.key {
            None | Some(LegendKey::One(_)) => {}
            Some(LegendKey::Note(words)) => rows.push(Row::Words(words.clone(), depth, ENTRY_SIZE)),
            Some(LegendKey::Ramp { colours, ends }) => {
                rows.push(Row::Ramp(colours.clone(), depth));
                if let Some((low, high)) = ends {
                    rows.push(Row::Ends(low.clone(), high.clone(), depth));
                }
            }
            Some(
                LegendKey::Swatches { entries, count, .. } | LegendKey::Palette { entries, count },
            ) => {
                for (colour, words) in entries {
                    rows.push(Row::Swatch(
                        *colour,
                        symbol,
                        fill,
                        words.clone(),
                        depth,
                        ENTRY_SIZE,
                    ));
                }
                if *count > entries.len() {
                    rows.push(Row::Words(
                        format!("and {} more", count - entries.len()),
                        depth,
                        ENTRY_SIZE,
                    ));
                }
            }
        }
    }
    let columns = f32::from(legend.columns.max(1));
    let column_width = ((size.0 - 2.0 * PADDING - (columns - 1.0) * COLUMN_GAP) / columns).max(1.0);
    let mut marks = Vec::new();
    let mut column = 0.0;
    let mut y = PADDING;
    let mut top = PADDING;
    let total = rows.len();
    let mut placed = 0;
    for row in rows {
        let height = row.height();
        if y + height > size.1 - PADDING && y > top {
            column += 1.0;
            y = top;
            if column >= columns {
                break;
            }
        }
        if y + height > size.1 - PADDING {
            break;
        }
        let left = PADDING + column * (column_width + COLUMN_GAP);
        let text_row = |words: &str, size: f32, x: f32, colour: [u8; 4]| {
            let writer = Writer::new(size);
            let room = column_width - (x - left);
            text_at(
                fitting(words, &writer, room),
                size,
                (x, y + writer.rise),
                colour,
            )
        };
        let indent = |depth: usize| left + depth as f32 * DEEPER;
        match &row {
            Row::Title(words) => {
                marks.push(text_row(words, TITLE_SIZE, left, INK));
                // The title spans every column.
                top = y + height + BETWEEN;
            }
            Row::Group(words, depth) => {
                marks.push(text_row(words, GROUP_SIZE, indent(*depth), INK))
            }
            Row::Layer(words, depth) => {
                marks.push(text_row(words, LAYER_SIZE, indent(*depth), INK))
            }
            Row::Swatch(colour, symbol, fill, words, depth, size) => {
                let x = indent(*depth);
                let box_top = y + (height - SWATCH.1) / 2.0;
                marks.extend(swatch(*colour, *symbol, *fill, (x, box_top)));
                let writer = Writer::new(*size);
                let words = fitting(
                    words,
                    &writer,
                    column_width - (x - left) - SWATCH.0 - BETWEEN,
                );
                let line = y + (height - (writer.rise + writer.fall)) / 2.0 + writer.rise;
                marks.push(text_at(words, *size, (x + SWATCH.0 + BETWEEN, line), INK));
            }
            Row::Ramp(colours, depth) => {
                let x = indent(*depth);
                let long = (column_width - (x - left)).min(RAMP_LONGEST);
                let step = long / colours.len().max(1) as f32;
                for (index, colour) in colours.iter().enumerate() {
                    let from = x + index as f32 * step;
                    // A hair wider, so that no gap shows between two.
                    marks.push(Mark::Fill {
                        corners: rectangle((from, y), (step + 0.05, SWATCH.1)),
                        colour: *colour,
                    });
                }
            }
            Row::Ends(low, high, depth) => {
                let x = indent(*depth);
                let long = (column_width - (x - left)).min(RAMP_LONGEST);
                let writer = Writer::new(ENTRY_SIZE);
                marks.push(text_at(
                    low.clone(),
                    ENTRY_SIZE,
                    (x, y + writer.rise),
                    FAINT,
                ));
                if high != low {
                    let width = writer.write(high).width;
                    marks.push(text_at(
                        high.clone(),
                        ENTRY_SIZE,
                        (x + long - width, y + writer.rise),
                        FAINT,
                    ));
                }
            }
            Row::Words(words, depth, size) => {
                marks.push(text_row(words, *size, indent(*depth), FAINT))
            }
        }
        if !matches!(row, Row::Title(_)) {
            y += height + BETWEEN;
        } else {
            y = top;
        }
        placed += 1;
    }
    let note = (placed < total).then(|| {
        format!(
            "the legend of {} shows {placed} of its {total} rows: make it larger, or give it more columns",
            legend.map
        )
    });
    (marks, note)
}

/// A swatch of a colour from its top left, drawn as the features look.
fn swatch(colour: [u8; 4], symbol: Symbol, fill: f32, (x, y): (f32, f32)) -> Vec<Mark> {
    let (width, height) = SWATCH;
    let middle = (x + width / 2.0, y + height / 2.0);
    let corners = |count: usize, radius: f32, turn: f32| -> Vec<(f32, f32)> {
        (0..count)
            .map(|step| {
                let angle = turn + step as f32 / count as f32 * std::f32::consts::TAU;
                (
                    middle.0 + radius * angle.sin(),
                    middle.1 - radius * angle.cos(),
                )
            })
            .collect()
    };
    match symbol {
        Symbol::Square => vec![
            Mark::Fill {
                corners: rectangle((x, y), SWATCH),
                colour,
            },
            Mark::Line {
                points: [rectangle((x, y), SWATCH), vec![(x, y)]].concat(),
                width: 0.5,
                colour: EDGE,
            },
        ],
        Symbol::Area => {
            let [red, green, blue, opacity] = colour;
            let covered = (f32::from(opacity) * fill.clamp(0.0, 1.0)).round() as u8;
            vec![
                Mark::Fill {
                    corners: rectangle((x, y), SWATCH),
                    colour: [red, green, blue, covered],
                },
                Mark::Line {
                    points: [rectangle((x, y), SWATCH), vec![(x, y)]].concat(),
                    width: 1.0,
                    colour,
                },
            ]
        }
        Symbol::Line => vec![Mark::Line {
            points: vec![(x + 1.0, middle.1), (x + width - 1.0, middle.1)],
            width: 2.0,
            colour,
        }],
        Symbol::Point(shape) => {
            const RADIUS: f32 = 4.0;
            match shape {
                PointShape::Circle => vec![Mark::Fill {
                    corners: corners(24, RADIUS, 0.0),
                    colour,
                }],
                PointShape::Square => vec![Mark::Fill {
                    corners: rectangle(
                        (middle.0 - RADIUS, middle.1 - RADIUS),
                        (2.0 * RADIUS, 2.0 * RADIUS),
                    ),
                    colour,
                }],
                PointShape::Triangle => vec![Mark::Fill {
                    corners: corners(3, RADIUS * 1.15, 0.0),
                    colour,
                }],
                PointShape::Diamond => vec![Mark::Fill {
                    corners: corners(4, RADIUS * 1.2, 0.0),
                    colour,
                }],
                PointShape::Cross => vec![
                    Mark::Line {
                        points: vec![(middle.0 - RADIUS, middle.1), (middle.0 + RADIUS, middle.1)],
                        width: 1.5,
                        colour,
                    },
                    Mark::Line {
                        points: vec![(middle.0, middle.1 - RADIUS), (middle.0, middle.1 + RADIUS)],
                        width: 1.5,
                        colour,
                    },
                ],
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::legend::VectorKey;
    use crate::map::Scales;
    use crate::placed_features::VectorStyle;
    use crate::project::{LayerContent, ProjectGroup, ProjectLayer, ProjectRow};

    fn layer(name: &str) -> ProjectLayer {
        ProjectLayer {
            name: name.into(),
            is_visible: true,
            opacity: 1.0,
            content: LayerContent::Vector {
                file: name.into(),
                style: VectorStyle::nth(0),
                assumed: None,
                table: None,
                layer: None,
            },
            shade: None,
            scales: Scales::default(),
            heights_from: None,
        }
    }

    /// Hills, then the group Water with Rivers of one colour and Lakes by depth in it.
    fn drawn() -> DrawnMap {
        let mut project = Project {
            crs: None,
            view: None,
            layers: vec![layer("Hills"), layer("Rivers"), layer("Lakes")],
            scene: None,
            arranged: Default::default(),
            views: Default::default(),
        };
        project.arranged.groups = vec![ProjectGroup {
            name: "Water".into(),
            is_visible: true,
            is_open: true,
        }];
        let row = |is_group, place, depth| ProjectRow {
            is_group,
            place,
            depth,
        };
        project.arranged.rows = vec![
            row(false, 0, 0),
            row(true, 0, 0),
            row(false, 1, 1),
            row(false, 2, 1),
        ];
        let vector = |key: LegendKey, by: Option<&str>, symbol| {
            Some((
                VectorKey {
                    by: by.map(str::to_owned),
                    key,
                    symbol,
                },
                0.5,
            ))
        };
        let entries =
            ["shallow", "middle", "deep"].map(|words| ([0, 0, 200, 255], words.to_owned()));
        let keys = vec![
            ShownKey {
                place: 0,
                key: Some(LegendKey::Ramp {
                    colours: vec![[0, 0, 0, 255], [255, 255, 255, 255]],
                    ends: Some(("10".into(), "90".into())),
                }),
                vector: None,
            },
            ShownKey {
                place: 1,
                key: Some(LegendKey::One([0, 0, 255, 255])),
                vector: vector(LegendKey::One([0, 0, 255, 255]), None, Symbol::Line),
            },
            ShownKey {
                place: 2,
                key: Some(LegendKey::Swatches {
                    entries: entries.to_vec(),
                    count: 3,
                    one: "class",
                    many: "classes",
                }),
                vector: vector(
                    LegendKey::Swatches {
                        entries: entries.to_vec(),
                        count: 3,
                        one: "class",
                        many: "classes",
                    },
                    Some("By depth"),
                    Symbol::Area,
                ),
            },
        ];
        DrawnMap {
            area: None,
            crs: None,
            scale: Some(25_000.0),
            heading: 0.0,
            project,
            keys: Some(keys),
            picture: None,
            ops: None,
            grid: Sketch::default(),
        }
    }

    fn texts(marks: &[Mark]) -> Vec<(String, (f32, f32))> {
        let texts = marks.iter().filter_map(|mark| match mark {
            Mark::Text { text, from, .. } => Some((text.clone(), *from)),
            _ => None,
        });
        texts.collect()
    }

    fn legend(columns: u8, left_out: Vec<usize>) -> LegendItem<usize> {
        LegendItem {
            map: "Map 1".into(),
            title: "Legend".into(),
            columns,
            left_out,
        }
    }

    #[test]
    fn a_legend_lists_the_layers_of_its_map_under_their_groups_with_their_keys() {
        let (marks, note) = legend_marks(&legend(1, Vec::new()), &drawn(), (200.0, 400.0));
        let words: Vec<String> = texts(&marks).into_iter().map(|(text, _)| text).collect();
        let expected = [
            "Legend", "Hills", "10", "90", "Water", "Rivers", "Lakes", "By depth", "shallow",
            "middle", "deep",
        ];
        assert_eq!(words, expected);
        assert_eq!(note, None);
        // Rivers is a layer of one colour: its swatch stands beside its name, as a line.
        let at = |name: &str| {
            texts(&marks)
                .into_iter()
                .find(|(text, _)| text == name)
                .unwrap()
                .1
        };
        assert!(
            at("Rivers").0 > at("Water").0 + SWATCH.0,
            "inside the group, after its swatch"
        );
        let lines = marks.iter().filter(|mark| {
            matches!(
                mark,
                Mark::Line {
                    colour: [0, 0, 255, 255],
                    ..
                }
            )
        });
        assert_eq!(lines.count(), 1);
        // The fill of Lakes covers as much as its layer's does.
        let filled = marks.iter().filter(|mark| {
            matches!(
                mark,
                Mark::Fill {
                    colour: [0, 0, 200, 128],
                    ..
                }
            )
        });
        assert_eq!(filled.count(), 3);
        // A layer left out is not listed, and its group stays.
        let (marks, _) = legend_marks(&legend(1, vec![2]), &drawn(), (200.0, 400.0));
        let words: Vec<String> = texts(&marks).into_iter().map(|(text, _)| text).collect();
        assert_eq!(words, ["Legend", "Hills", "10", "90", "Water", "Rivers"]);
    }

    #[test]
    fn a_legend_fills_its_columns_and_says_what_does_not_fit() {
        let (marks, note) = legend_marks(&legend(2, Vec::new()), &drawn(), (300.0, 100.0));
        assert_eq!(note, None);
        let found = texts(&marks);
        let column_of = |name: &str| found.iter().find(|(text, _)| text == name).unwrap().1.0;
        assert!(column_of("deep") > column_of("Hills") + 100.0, "{found:?}");
        let (marks, note) = legend_marks(&legend(1, Vec::new()), &drawn(), (300.0, 100.0));
        let shown = texts(&marks).len();
        assert!(shown < 11, "{shown}");
        let note = note.unwrap();
        assert!(note.starts_with("the legend of Map 1 shows "), "{note}");
        assert!(
            note.ends_with(" rows: make it larger, or give it more columns"),
            "{note}"
        );
        // A name too long for its column ends in an ellipsis.
        let (marks, _) = legend_marks(&legend(1, Vec::new()), &drawn(), (40.0, 400.0));
        assert!(texts(&marks).iter().any(|(text, _)| text.ends_with('…')));
    }

    #[test]
    fn the_fields_of_a_text_are_filled_in_and_its_lines_aligned() {
        let web = Web::new(None);
        let printing = Printing {
            dots_per_inch: 300,
            date: "2026-12-25".into(),
            project: "harbour".into(),
            web: &web,
            own: &[],
            in_3d: None,
            jpeg: None,
            page: None,
        };
        let text = TextItem {
            text: "{project}, {date}\nat {scale} in {crs}".into(),
            size: 12.0,
            align: Align::Right,
            colour: INK,
            map: None,
        };
        let (marks, note) =
            text_marks(&text, Some(&drawn()), &printing, None, (300.0, 50.0)).unwrap();
        let found = texts(&marks);
        let words: Vec<&str> = found.iter().map(|(text, _)| text.as_str()).collect();
        assert_eq!(
            words,
            ["harbour, 2026-12-25", "at 1:25,000 in no coordinate system"]
        );
        assert_eq!(note, None);
        let writer = Writer::new(12.0);
        for (text, (x, _)) in &found {
            assert!(
                (x + writer.write(text).width - 300.0).abs() < 0.01,
                "{text} ends at the right"
            );
        }
        assert!(found[1].1.1 > found[0].1.1);
        // In 3D, a map has no scale.
        let mut in_3d = drawn();
        in_3d.scale = None;
        let (_, note) = text_marks(&text, Some(&in_3d), &printing, None, (300.0, 50.0)).unwrap();
        assert_eq!(
            note.as_deref(),
            Some("{scale} is left out: its map is seen in 3D")
        );
    }

    #[test]
    fn a_scale_is_written_with_its_thousands_apart() {
        assert_eq!(scale_text(25_000.0), "1:25,000");
        assert_eq!(scale_text(999.4), "1:999");
        assert_eq!(scale_text(1_234_567.0), "1:1,234,567");
    }

    #[test]
    fn a_note_of_some_pages_of_an_atlas_says_on_which_and_one_of_every_page_is_given_once() {
        let noted = vec![
            ("all".to_owned(), vec![1, 2, 3]),
            ("one".to_owned(), vec![2]),
            ("two".to_owned(), vec![1, 3]),
        ];
        assert_eq!(
            notes_of_pages(noted, 3),
            ["all", "page 2: one", "pages 1 and 3: two"]
        );
        let many: Vec<usize> = (1..=12).collect();
        assert_eq!(
            pages_text(&many),
            "pages 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 and 2 more"
        );
    }
}
