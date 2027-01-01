//! Saving what the map shows as a picture.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use geotiffy_core::{
    Area, Basemap, Crs, Decorations, Drawn, LineFile, MBTILES_ENDING, Measures, PROJECT_ENDING,
    Picture, PlacedFeatures, PlacedRaster, RasterFormat, STYLE_SUFFIX, Service, Shade, Style,
    Tiles, VectorStyle, draw_map,
};

use super::downloads::SharedWeb;
use super::files::{InUse, LayerFile};
use super::view::View;

/// What to draw: the map as it was when the user asked.
pub struct Order {
    /// From the bottom up.
    pub layers: Vec<Part>,
    pub web: SharedWeb,
    pub map: Option<Crs>,
    pub area: Area,
    pub width: usize,
    pub height: usize,
    /// An upright or level line between two layers that are compared, as its ends on the map.
    pub line: Option<[(f64, f64); 2]>,
    /// Pixels per point, for the width of the line and the size of the decorations.
    pub scale: f32,
    pub decorations: Decorations,
}

pub struct Part {
    pub content: Content,
    pub opacity: f32,
    /// What is seen of it, when that is not all.
    pub within: Option<Area>,
}

pub enum Content {
    /// With the heights that shade it.
    Raster(LayerFile, Box<Style>, Option<Box<(LayerFile, Shade)>>),
    /// With the level of the tiles that the window shows, or `None` for the one that suits the picture.
    Basemap(Service, Option<u8>),
    /// Features as the window has placed them on the map.
    Vector(Arc<PlacedFeatures>, VectorStyle),
}

/// A layer that is ready to be drawn.
enum Ready<'a> {
    Raster {
        raster: Box<PlacedRaster>,
        style: &'a Style,
        _in_use: InUse,
        heights: Option<Box<(PlacedRaster, Shade, InUse)>>,
    },
    Basemap(Basemap, u8, Tiles),
    Vector(&'a PlacedFeatures, &'a VectorStyle),
}

/// The size of a picture with the pixels of the screen, and the part of the map in it. `size` is in points.
pub fn frame(view: View, size: eframe::egui::Vec2, pixels_per_point: f32) -> (Area, usize, usize) {
    let pixels = |points: f32| (points * pixels_per_point).round().max(1.0) as usize;
    let (width, height) = (pixels(size.x), pixels(size.y));
    let pixel = view.scale / f64::from(pixels_per_point);
    let (x, y) = view.centre;
    let (across, down) = (width as f64 * pixel / 2.0, height as f64 * pixel / 2.0);
    let area = Area {
        west: x - across,
        south: y - down,
        east: x + across,
        north: y + down,
    };
    (area, width, height)
}

/// The name to save under, and whether it may replace a file. The dialog has asked about the name the user chose, but not
/// about one that only came about by adding `.png`.
pub fn png_name(chosen: PathBuf) -> (PathBuf, bool) {
    with_ending(chosen, &["png"], ".png")
}

/// The same for a copy of a photo, a JPEG unless it is named as a PNG.
pub fn photo_name(chosen: PathBuf) -> (PathBuf, bool) {
    with_ending(chosen, &["jpg", "jpeg", "png"], ".jpg")
}

/// The same for a printed page, a PDF unless it is named as a PNG.
pub fn page_name(chosen: PathBuf) -> (PathBuf, bool) {
    with_ending(chosen, &["pdf", "png"], ".pdf")
}

/// The same for a GeoTIFF file.
pub fn tif_name(chosen: PathBuf) -> (PathBuf, bool) {
    with_ending(chosen, &["tif", "tiff"], ".tif")
}

/// The same for a raster of a kind.
pub fn raster_name(chosen: PathBuf, format: RasterFormat) -> (PathBuf, bool) {
    let endings = format.endings();
    with_ending(chosen, endings, &format!(".{}", endings[0]))
}

/// The same for a raster of any kind, which its ending says: a GeoTIFF without one.
pub fn any_raster_name(chosen: PathBuf) -> (PathBuf, bool) {
    let known: Vec<&str> = (RasterFormat::ALL.iter())
        .flat_map(|format| format.endings())
        .copied()
        .collect();
    with_ending(chosen, &known, ".tif")
}

/// The same for a file with lines. One of another kind than `kind` is made when its ending says so.
pub fn lines_name(chosen: PathBuf, kind: LineFile) -> (PathBuf, bool) {
    let known: Vec<&str> = (LineFile::ALL.iter())
        .flat_map(|it| it.endings())
        .copied()
        .collect();
    let (file, overwrite) = with_ending(chosen, &known, &format!(".{}", kind.endings()[0]));
    // The dialog asked about the `.shp`. Without one, a `.dbf` or `.prj` of this name belongs to something else.
    let is_there = file.exists();
    (file, overwrite && is_there)
}

/// The same for map tiles in one file.
pub fn mbtiles_name(chosen: PathBuf) -> (PathBuf, bool) {
    with_ending(chosen, &[MBTILES_ENDING], &format!(".{MBTILES_ENDING}"))
}

/// The name for a folder of map tiles. The ending of the one file would make that of it.
pub fn folder_name(chosen: PathBuf) -> PathBuf {
    match geotiffy_core::is_one_file(&chosen) {
        true => chosen.with_extension(""),
        false => chosen,
    }
}

/// The same for a drawing.
pub fn dxf_name(chosen: PathBuf) -> (PathBuf, bool) {
    with_ending(chosen, &["dxf"], ".dxf")
}

/// A report that is made when it is saved, since it reads the files again.
pub trait Reporting: Send + Sync {
    /// What its file is called at first.
    fn name(&self) -> &str;

    /// Writes it into `file`, which is replaced if `overwrite` says so.
    fn write(&self, file: &Path, measures: Measures, overwrite: bool) -> Result<(), String>;
}

/// The same for a report.
pub fn html_name(chosen: PathBuf) -> (PathBuf, bool) {
    with_ending(chosen, &["html", "htm"], ".html")
}

/// The same for a table.
pub fn csv_name(chosen: PathBuf) -> (PathBuf, bool) {
    with_ending(chosen, &["csv"], ".csv")
}

/// A name for a file, without the characters that Windows does not allow in one.
pub fn possible_name(name: &str) -> String {
    let is_possible = |it: char| !it.is_control() && !r#"<>:"/\|?*"#.contains(it);
    name.chars()
        .map(|it| if is_possible(it) { it } else { '-' })
        .collect()
}

/// The same for a project.
pub fn project_name(chosen: PathBuf) -> (PathBuf, bool) {
    with_ending(chosen, &[PROJECT_ENDING], &format!(".{PROJECT_ENDING}"))
}

/// The same for a style.
pub fn style_name(chosen: PathBuf) -> (PathBuf, bool) {
    with_ending(chosen, &["json"], STYLE_SUFFIX)
}

fn with_ending(chosen: PathBuf, extensions: &[&str], ending: &str) -> (PathBuf, bool) {
    let has_it = chosen.extension().is_some_and(|found| {
        let mut known = extensions.iter();
        known.any(|known| found.eq_ignore_ascii_case(known))
    });
    if has_it {
        return (chosen, true);
    }
    let mut name = chosen.into_os_string();
    name.push(ending);
    (name.into(), false)
}

/// Draws an upright or level line as the window does: white, with a dark rim. `scale` is how many pixels a point has.
fn draw_line(picture: &mut Picture, area: &Area, line: [(f64, f64); 2], scale: f32) {
    let (width, height) = (picture.width, picture.height);
    let [(column, row), (_, last_row)] = line.map(|(x, y)| {
        let column = (x - area.west) / area.width() * width as f64;
        let row = (area.north - y) / area.height() * height as f64;
        (column.round() as i64, row.round() as i64)
    });
    let is_level = row == last_row;
    let (place, across, along) = match is_level {
        true => (row, height, width),
        false => (column, width, height),
    };
    let white = (scale.round() as i64).max(1);
    let rim = ((2.0 * scale).round() as i64).max(white + 1);
    for beside in -rim..rim {
        let is_white = (-white..white).contains(&beside);
        let grey = if is_white { 255 } else { 0 };
        let at = usize::try_from(place + beside).ok();
        let Some(at) = at.filter(|at| *at < across) else {
            continue;
        };
        for step in 0..along {
            let (column, row) = if is_level { (step, at) } else { (at, step) };
            let start = (row * width + column) * 4;
            picture.rgba[start..start + 4].copy_from_slice(&[grey, grey, grey, 255]);
        }
    }
}

/// The map drawn again from the files.
pub struct Drawing {
    pub picture: Picture,
    /// The credits of the basemaps whose tiles are in it.
    pub credits: Vec<String>,
    /// What tells which tiles of basemaps are missing, if any are.
    pub missing: String,
    /// Some layer had no overviews yet.
    pub is_rough: bool,
    /// What the decorations could not show as asked.
    pub notes: Vec<String>,
}

/// Draws the map again from the files.
pub fn draw(order: &Order) -> Result<Drawing, String> {
    let mut credits: Vec<String> = Vec::new();
    let mut missing = String::new();
    let mut ready = Vec::new();
    let mut withins = Vec::new();
    for part in &order.layers {
        let placed = match &part.content {
            Content::Raster(file, style, shading) => {
                let place = |file: &LayerFile| -> Result<(InUse, PlacedRaster), String> {
                    let (in_use, raster) = file.open()?;
                    let raster = PlacedRaster::new(raster, order.map.as_ref());
                    Ok((in_use, raster.map_err(|error| error.to_string())?))
                };
                let (in_use, raster) = place(file)?;
                let heights = match shading.as_deref() {
                    Some((heights, shade)) => {
                        let (in_use, heights) = place(heights)?;
                        Some(Box::new((heights, *shade, in_use)))
                    }
                    None => None,
                };
                Ready::Raster {
                    raster: Box::new(raster),
                    style,
                    _in_use: in_use,
                    heights,
                }
            }
            Content::Basemap(service, level) => {
                let Some(map) = &order.map else {
                    continue;
                };
                let basemap = Basemap::new(service.clone(), map);
                let basemap = basemap.map_err(|error| error.to_string())?;
                let level =
                    level.or_else(|| basemap.screen_level(order.area, order.width, order.height));
                let Some(level) = level else {
                    continue;
                };
                let needed = basemap.needed(order.area, order.width, order.height, level);
                let found =
                    (order.web.get()).tiles(service, &needed, &mut |_| ControlFlow::Continue(()));
                let (tiles, errors) = found.map_err(|error| error.to_string())?;
                if let Some(first) = errors.first() {
                    let (lost, all, name) = (errors.len(), needed.len(), &service.name);
                    missing +=
                        &format!(" {lost} of the {all} tiles of {name} are missing: {first}.");
                }
                let is_new = !service.credit.is_empty() && !credits.contains(&service.credit);
                if is_new && !tiles.is_empty() {
                    credits.push(service.credit.clone());
                }
                Ready::Basemap(basemap, level, tiles)
            }
            Content::Vector(features, style) => Ready::Vector(features, style),
        };
        ready.push((placed, part.opacity));
        withins.push(part.within);
    }
    let whole: Vec<Drawn> = (ready.iter())
        .map(|(placed, opacity)| match placed {
            Ready::Raster {
                raster,
                style,
                heights,
                ..
            } => Drawn::Raster {
                raster,
                style,
                opacity: *opacity,
                shade: (heights.as_deref()).map(|(heights, shade, _)| (heights, *shade)),
            },
            Ready::Basemap(basemap, level, tiles) => Drawn::Basemap {
                basemap,
                level: *level,
                tiles,
                opacity: *opacity,
            },
            Ready::Vector(features, style) => Drawn::Vector {
                features,
                style,
                opacity: *opacity,
                left_out: &[],
            },
        })
        .collect();
    let layers: Vec<Drawn> = (whole.iter().zip(withins))
        .map(|(of, within)| within.map_or(*of, |within| Drawn::Part { of, within }))
        .collect();
    let mut drawing = draw_map(&layers, order.area, order.width, order.height)
        .map_err(|error| error.to_string())?;
    if let Some(line) = order.line {
        draw_line(&mut drawing.picture, &order.area, line, order.scale);
    }
    let mut notes = Vec::new();
    if !order.decorations.is_empty() {
        let size = (
            order.width as f32 / order.scale,
            order.height as f32 / order.scale,
        );
        let sketch = (order.decorations).sketch(order.area, order.map.as_ref(), size);
        sketch.print_over(&mut drawing.picture, order.scale);
        notes = sketch.notes;
    }
    Ok(Drawing {
        picture: drawing.picture,
        credits,
        missing,
        is_rough: drawing.is_rough,
        notes,
    })
}

/// Draws the map again from the files and saves it. Returns what to tell the user.
pub fn save(order: &Order, file: &Path, overwrite: bool) -> Result<String, String> {
    let Drawing {
        picture,
        credits,
        missing,
        is_rough,
        notes,
    } = draw(order)?;
    let files = order.layers.iter().filter_map(|part| match &part.content {
        Content::Raster(file, ..) => Some(file.path()),
        Content::Vector(features, _) => Some(features.features().info().path.as_path()),
        Content::Basemap(..) => None,
    });
    let sources: Vec<&Path> = files.collect();
    picture
        .save_png_credited(file, &sources, overwrite, &credits)
        .map_err(|error| error.to_string())?;
    let rough = match is_rough {
        true => " It is rough, since a layer has no overviews yet.",
        false => "",
    };
    let credit = credit_note(&credits);
    let notes: String = (notes.iter())
        .map(|note| format!(" {}.", super::table::sentence(note)))
        .collect();
    Ok(format!(
        "Saved {}, {} x {} pixels.{rough}{missing}{notes}{credit}",
        file.display(),
        order.width,
        order.height
    ))
}

/// Saves a picture of the 3D view, with the credits of the basemaps in it. `sources` are the files the map shows, which
/// it never replaces. Returns what to tell the user.
pub fn save_view(
    picture: &Picture,
    file: &Path,
    sources: &[PathBuf],
    credits: &[String],
    overwrite: bool,
) -> Result<String, String> {
    let sources: Vec<&Path> = sources.iter().map(PathBuf::as_path).collect();
    picture
        .save_png_credited(file, &sources, overwrite, credits)
        .map_err(|error| error.to_string())?;
    Ok(format!(
        "Saved {}, {} x {} pixels.{}",
        file.display(),
        picture.width,
        picture.height,
        credit_note(credits)
    ))
}

/// What to tell the user of a page printed as a PDF.
pub fn said_of_pdf(file: &Path, credits: &[String], notes: &[String], is_rough: bool) -> String {
    format!(
        "Saved {}.{}",
        file.display(),
        said_of_pages(credits, notes, is_rough)
    )
}

/// What to tell the user of pages printed, after the files they are in.
fn said_of_pages(credits: &[String], notes: &[String], is_rough: bool) -> String {
    let rough = match is_rough {
        true => " It is rough, since a layer has no overviews yet.",
        false => "",
    };
    let notes: String = (notes.iter())
        .map(|note| format!(" Left out: {note}."))
        .collect();
    format!("{rough}{notes}{}", credit_note(credits))
}

/// What to tell the user of pages printed into files: of one, as of a PDF.
pub fn said_of_files(
    files: &[PathBuf],
    credits: &[String],
    notes: &[String],
    is_rough: bool,
) -> String {
    let (Some(first), Some(last), true) = (files.first(), files.last(), files.len() > 1) else {
        let file = files.first().map_or(Path::new(""), PathBuf::as_path);
        return said_of_pdf(file, credits, notes, is_rough);
    };
    let name = |file: &Path| {
        file.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let folder = first
        .parent()
        .map_or(String::new(), |folder| format!(" in {}", folder.display()));
    format!(
        "Saved {} files{folder}, from {} to {}.{}",
        files.len(),
        name(first),
        name(last),
        said_of_pages(credits, notes, is_rough)
    )
}

fn credit_note(credits: &[String]) -> String {
    match credits.is_empty() {
        true => String::new(),
        false => format!(
            " It shows map tiles: credit \"{}\" wherever it is shown.",
            credits.join("; ")
        ),
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::vec2;

    use super::*;

    #[test]
    fn only_a_name_that_the_dialog_asked_about_may_replace_a_file() {
        let name = |chosen: &str| {
            let (file, overwrite) = png_name(chosen.into());
            (file.to_str().unwrap().to_owned(), overwrite)
        };
        assert_eq!(name("a/map.png"), ("a/map.png".into(), true));
        assert_eq!(name("a/map.PNG"), ("a/map.PNG".into(), true));
        assert_eq!(name("a/map"), ("a/map.png".into(), false));
        assert_eq!(name("a/map.tif"), ("a/map.tif.png".into(), false));
        // A printed page keeps the ending of a PDF or a PNG, and is a PDF otherwise.
        assert_eq!(page_name("a/page.PDF".into()), ("a/page.PDF".into(), true));
        assert_eq!(page_name("a/page.png".into()), ("a/page.png".into(), true));
        assert_eq!(
            page_name("a/page.v2".into()),
            ("a/page.v2.pdf".into(), false)
        );
        let (file, overwrite) = style_name("a/hills".into());
        assert_eq!((file, overwrite), ("a/hills.style.json".into(), false));
        assert!(style_name("a/hills.style.json".into()).1);
        assert_eq!(
            tif_name("a/hills.v2".into()),
            ("a/hills.v2.tif".into(), false)
        );
        assert!(tif_name("a/hills.TIFF".into()).1);
        assert_eq!(
            lines_name("a/hills.v2".into(), LineFile::Dxf),
            ("a/hills.v2.dxf".into(), false)
        );
        // The dialog asked about this file only when it is there: the others of a Shapefile may be another's.
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("hills.SHP");
        let asked = |file: &Path| lines_name(file.to_owned(), LineFile::Dxf);
        assert_eq!(asked(&file), (file.clone(), false));
        std::fs::write(&file, "").unwrap();
        assert_eq!(asked(&file), (file.clone(), true));
        assert_eq!(possible_name("a/b: 1\n.csv"), "a-b- 1-.csv");
    }

    #[test]
    fn a_pixel_of_the_picture_is_one_of_the_screen() {
        let view = View {
            centre: (1000.0, 2000.0),
            scale: 1.5,
        };
        let (area, width, height) = frame(view, vec2(700.3, 400.0), 1.5);
        assert_eq!((width, height), (1050, 600));
        assert!((area.width() / width as f64 - 1.0).abs() < 1e-12);
        assert_eq!(area.centre(), view.centre);
    }
}
