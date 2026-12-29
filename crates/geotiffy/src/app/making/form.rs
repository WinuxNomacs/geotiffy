//! What can be chosen for a new file: the area, the pixels, the numbers and the storage.

use eframe::egui::{self, Ui};
use geotiffy_core::{
    Area, Compression, ConvertOptions, Crs, Cut, FillGaps, Fit, Joining, Layout, Numbers, Range,
    RasterFormat, RasterInfo, Resampling, SMALLEST_TILE, SMOOTHEST, Separator, Shape, Tiling,
    USUAL_TILE, XyzText,
};

use super::{Around, Maker, Making, Model, Recipe, Request};
use crate::app::layers::{Action, PolygonsFor, note, warning};
use crate::app::measuring::{Kind, Measuring};
use crate::app::polygon_choice::PolygonChoice;
use crate::app::sizes::{self, Typed};
use crate::app::sources::{Candidate, Source};
use crate::app::styling::{choice, labelled, steady};
use crate::app::tables::separator_name;

/// What to keep of the file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Keep {
    Whole,
    View,
    Rectangle,
    Outline,
    Limits,
    LayerPolygons,
    Polygons,
}

impl Keep {
    const ALL: [Keep; 7] = [
        Keep::Whole,
        Keep::View,
        Keep::Rectangle,
        Keep::Outline,
        Keep::Limits,
        Keep::LayerPolygons,
        Keep::Polygons,
    ];

    fn name(self) -> &'static str {
        match self {
            Keep::Whole => "Everything",
            Keep::View => "What the map shows",
            Keep::Rectangle => "A drawn rectangle",
            Keep::Outline => "A drawn outline",
            Keep::Limits => "Typed limits",
            Keep::LayerPolygons => "The polygons of a layer",
            Keep::Polygons => "The polygons of a file",
        }
    }

    /// What has to be drawn for it.
    fn drawn(self) -> Option<Kind> {
        match self {
            Keep::Rectangle => Some(Kind::Rectangle),
            Keep::Outline => Some(Kind::Area),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Misfits {
    Refuse,
    CutOff,
    Stretch,
}

impl Misfits {
    fn name(self) -> &'static str {
        match self {
            Misfits::Refuse => "Stop and count them",
            Misfits::CutOff => "Cut off",
            Misfits::Stretch => "Stretch a range to fit",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Pack {
    None,
    Lzw,
    Deflate,
    Zstd,
    Jpeg,
    Webp,
    WebpLossless,
    Rounded,
}

impl Pack {
    const ALL: [Pack; 8] = [
        Pack::Deflate,
        Pack::Zstd,
        Pack::Lzw,
        Pack::None,
        Pack::WebpLossless,
        Pack::Jpeg,
        Pack::Webp,
        Pack::Rounded,
    ];

    /// Those that a kind of file has, the usual one first.
    fn of(format: RasterFormat) -> &'static [Pack] {
        match format {
            RasterFormat::GeoTiff => &Pack::ALL,
            RasterFormat::Jpeg => &[Pack::Jpeg],
            RasterFormat::WebP => &[Pack::WebpLossless, Pack::Webp],
            RasterFormat::GeoPackage => &[Pack::Deflate, Pack::Jpeg, Pack::Webp],
            RasterFormat::Imagine => &[Pack::Deflate, Pack::None],
            RasterFormat::Png | RasterFormat::AsciiGrid | RasterFormat::Xyz => &[Pack::Deflate],
        }
    }

    fn name_in(self, format: RasterFormat) -> &'static str {
        match self {
            // How is up to the format.
            Pack::Deflate if format != RasterFormat::GeoTiff => "Lossless",
            _ => self.name(),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Pack::None => "None",
            Pack::Lzw => "LZW",
            Pack::Deflate => "Deflate",
            Pack::Zstd => "Zstandard",
            Pack::Jpeg => "JPEG, loses detail",
            Pack::Webp => "WebP, loses detail",
            Pack::WebpLossless => "WebP, lossless",
            Pack::Rounded => "LERC, loses detail",
        }
    }
}

/// What the user has chosen. At first everything is as in the files.
#[derive(Clone, PartialEq)]
pub(super) struct Form {
    pub(super) keep: Keep,
    /// West, south, east and north. Empty until they are asked for.
    limits: [String; 4],
    pub(super) polygons: PolygonChoice,
    crs: Option<Crs>,
    pub(super) pixel_size: String,
    /// The layer whose pixels the result is to have, instead of a system and a size.
    pub(super) like: Option<Source>,
    resampling: Option<Resampling>,
    /// How many pixels away the data may lie that gaps are filled from. Empty to leave them.
    fill_gaps: String,
    /// Whether what is filled is smoothed, and how widely, in pixels.
    smoothing: (bool, usize),
    /// In their new order, and whether they are kept. Empty where there is nothing to choose.
    pub(super) bands: Vec<(usize, bool)>,
    numbers: Option<Numbers>,
    misfits: Misfits,
    range: [String; 2],
    pub(super) format: RasterFormat,
    /// Whether the result is a folder of tiles, and their side in pixels.
    tiles: (bool, usize),
    pack: Pack,
    quality: u8,
    tolerance: String,
    layout: Layout,
    /// How XYZ text is written, and what is typed for missing points.
    xyz: XyzText,
    missing: String,
}

impl Form {
    /// The one chosen, or the usual one when the format does not have it.
    fn pack(&self) -> Pack {
        let packs = Pack::of(self.format);
        match packs.contains(&self.pack) {
            true => self.pack,
            false => packs[0],
        }
    }

    pub(super) fn new() -> Self {
        Form {
            keep: Keep::Whole,
            limits: Default::default(),
            polygons: PolygonChoice::default(),
            crs: None,
            pixel_size: String::new(),
            like: None,
            resampling: None,
            fill_gaps: String::new(),
            smoothing: (false, USUAL_SMOOTHING),
            bands: Vec::new(),
            numbers: None,
            misfits: Misfits::Refuse,
            range: Default::default(),
            format: RasterFormat::GeoTiff,
            tiles: (false, USUAL_TILE),
            pack: Pack::Deflate,
            quality: 90,
            tolerance: String::new(),
            layout: Layout::Tiles,
            xyz: XyzText::default(),
            missing: String::new(),
        }
    }
}

impl Request {
    /// How the result is cut into tiles, if it is to be. What their names begin with is up to the order.
    pub(super) fn tiling(&self) -> Option<Tiling> {
        let (is_split, side) = self.form.tiles;
        let can_be = matches!(self.recipe, Recipe::Convert | Recipe::Join(_));
        (is_split && can_be).then(|| Tiling::of(side))
    }

    pub(super) fn options(&self) -> Result<ConvertOptions, String> {
        let form = &self.form;
        if matches!(self.recipe, Recipe::Join(_)) && self.sources.len() < 2 {
            return Err("Choose at least two layers".into());
        }
        let cut = match form.keep {
            Keep::Whole => None,
            Keep::View | Keep::Rectangle | Keep::Outline => Some(Cut {
                shape: (self.seen.clone()).ok_or("Draw it on the map first")?,
                crs: self.map.clone(),
            }),
            Keep::Limits => {
                let mut limits = [0.0; 4];
                for (limit, text) in limits.iter_mut().zip(&form.limits) {
                    *limit = number(text).ok_or("Every limit has to be a number")?;
                }
                let [west, south, east, north] = limits;
                Some(Cut {
                    shape: Shape::Area(Area {
                        west,
                        south,
                        east,
                        north,
                    }),
                    crs: None,
                })
            }
            Keep::LayerPolygons => {
                let polygons = form.polygons.of_layer();
                Some(polygons.ok_or("Choose a layer with polygons")?.cut())
            }
            Keep::Polygons => {
                let polygons =
                    (form.polygons.file.as_ref()).ok_or("Choose a file with polygons")?;
                Some(polygons.cut())
            }
        };
        let polygons = match form.keep {
            Keep::LayerPolygons => form.polygons.of_layer(),
            Keep::Polygons => form.polygons.file.as_ref(),
            _ => None,
        };
        let pixel_size = match form.pixel_size.trim() {
            _ if form.like.is_some() => None,
            "" => None,
            text => Some(number(text).ok_or("The size of a pixel has to be a number")?),
        };
        let mut bands: Vec<usize> = (form.bands.iter())
            .filter(|(_, is_kept)| *is_kept)
            .map(|(band, _)| *band)
            .collect();
        if bands.is_empty() && !form.bands.is_empty() {
            return Err("Choose at least one band".into());
        }
        let is_stacked = self.recipe == Recipe::Join(Joining::AsBands);
        if is_stacked || bands.iter().copied().eq(1..=form.bands.len()) {
            bands.clear();
        }
        let fill_gaps = match form.fill_gaps.trim() {
            "" => None,
            text => Some(FillGaps {
                distance: (text.parse())
                    .map_err(|_| "The distance to fill gaps from has to be a whole number")?,
                smoothing: form.smoothing.0.then_some(form.smoothing.1),
            }),
        };
        let fit = match form.misfits {
            _ if form.numbers.is_none() => Fit::Refuse,
            Misfits::Refuse => Fit::Refuse,
            Misfits::CutOff => Fit::CutOff,
            Misfits::Stretch if form.range.iter().all(|text| text.trim().is_empty()) => {
                Fit::Stretch(None)
            }
            Misfits::Stretch => {
                let ends = number(&form.range[0]).zip(number(&form.range[1]));
                let range = ends.and_then(|(low, high)| Range::new(low, high));
                Fit::Stretch(Some(
                    range.ok_or("The range has to be two numbers, the lower one first")?,
                ))
            }
        };
        let format = match self.recipe.writes_pixels() {
            true => form.format,
            // Chosen for another tool of the panel.
            false => RasterFormat::GeoTiff,
        };
        let is_tiff = format == RasterFormat::GeoTiff;
        let xyz = match format {
            RasterFormat::Xyz => XyzText {
                missing: match form.missing.trim() {
                    "" => None,
                    text => Some(
                        number(text).ok_or("The value for missing points has to be a number")?,
                    ),
                },
                ..form.xyz
            },
            _ => XyzText::default(),
        };
        let compression = match form.pack() {
            Pack::None => Compression::None,
            Pack::Lzw => Compression::Lzw,
            Pack::Deflate => Compression::Deflate,
            Pack::Zstd => Compression::Zstd,
            Pack::Jpeg => Compression::Jpeg {
                quality: form.quality,
            },
            Pack::Webp => Compression::Webp {
                quality: Some(form.quality),
            },
            Pack::WebpLossless => Compression::Webp { quality: None },
            Pack::Rounded => Compression::Rounded {
                tolerance: number(&form.tolerance)
                    .ok_or("Say by how much rounding may change a value")?,
            },
        };
        let options = ConvertOptions {
            cut,
            crs: (form.crs.clone()).filter(|_| form.like.is_none()),
            pixel_size,
            // The job that foretells or writes reads it from the file of the layer.
            like: None,
            // The settings say, when the order is written.
            record: false,
            resampling: form.resampling,
            bands,
            fill_gaps,
            numbers: form.numbers,
            fit,
            compression,
            format,
            xyz,
            layout: if is_tiff { form.layout } else { Layout::Tiles },
            // The dialog asks about a file that exists.
            overwrite: false,
            made_from: (polygons.iter().map(|it| it.file().to_owned())).collect(),
        };
        options
            .for_format(format)
            .map_err(|error| error.to_string())
    }
}

fn number(text: &str) -> Option<f64> {
    let number = text.trim().parse().ok();
    number.filter(|number: &f64| number.is_finite())
}

impl Making {
    pub fn show_area(
        &mut self,
        ui: &mut Ui,
        model: Model,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        let form = &mut self.form;
        let before = form.keep;
        choice(ui, "Keep:", form.keep.name(), |ui| {
            for keep in Keep::ALL {
                ui.selectable_value(&mut form.keep, keep, keep.name());
            }
        });
        if form.keep != before {
            self.drawing = form.keep.drawn().map(Measuring::new);
            if form.keep == Keep::Limits && form.limits.iter().all(String::is_empty) {
                form.limits = model.limits.map(|limit| limit.to_string());
            }
        }
        let is_drawing = (self.drawing.as_ref()).is_some_and(|drawing| !drawing.is_finished());
        match form.keep {
            Keep::Whole | Keep::View => {}
            Keep::Rectangle | Keep::Outline => {
                let hint = match (is_drawing, form.keep) {
                    (false, _) => None,
                    (true, Keep::Rectangle) => Some("Click on two opposite corners on the map."),
                    (true, _) => Some(
                        "Click around it on the map, and double-click or press Enter to finish.",
                    ),
                };
                match hint {
                    Some(hint) => note(ui, hint),
                    None => {
                        if ui.button("Draw again").clicked() {
                            self.drawing = form.keep.drawn().map(Measuring::new);
                        }
                    }
                }
            }
            Keep::Limits => {
                for (label, text) in ["West:", "South:", "East:", "North:"]
                    .into_iter()
                    .zip(&mut form.limits)
                {
                    let hint = format!("In the coordinate system of {}", model.name);
                    field(ui, label, text, "", &hint);
                }
            }
            Keep::LayerPolygons => {
                let purpose = PolygonsFor::File(self.maker);
                match (form.polygons).show_layer(ui, purpose, around.polygons, actions) {
                    Ok(_) => note(ui, "What lies outside is no data."),
                    // The rest is said beside the choice.
                    Err(missing) if around.polygons.is_empty() => note(ui, missing),
                    Err(_) => {}
                }
            }
            Keep::Polygons => {
                let purpose = PolygonsFor::File(self.maker);
                let about = "What lies outside is no data.";
                form.polygons.show_file(ui, purpose, about, actions);
            }
        }
        if form.keep == Keep::View && around.map.is_some() {
            note(ui, "It follows the map until you write the file.");
        }
    }

    /// `offers_like` says whether the pixels of another layer can be chosen.
    pub fn show_grid(&mut self, ui: &mut Ui, model: Model, around: Around, offers_like: bool) {
        let form = &mut self.form;
        let placed = around.rasters.iter().filter(|raster| raster.is_placed);
        let others: Vec<&Candidate> = placed.collect();
        let chosen = (form.like.as_ref())
            .and_then(|like| others.iter().find(|raster| raster.layer() == like.layer));
        // Gone from the map, or read again.
        form.like = chosen
            .map(|raster| raster.source.clone())
            .filter(|_| offers_like);
        if offers_like && !others.is_empty() {
            let name = |raster: &Candidate| format!("That of {}", raster.name);
            let text = chosen.map_or_else(|| "Its own".to_owned(), |raster| name(raster));
            choice(ui, "Grid:", &text, |ui| {
                ui.selectable_value(&mut form.like, None, "Its own");
                for raster in &others {
                    let source = Some(raster.source.clone());
                    ui.selectable_value(&mut form.like, source, name(raster));
                }
            });
        }
        if let Some(raster) = chosen.filter(|_| form.like.is_some()) {
            note(
                ui,
                &format!(
                    "The coordinate system, pixels and place of {}. Where the layers do not reach, there is no data.",
                    raster.name
                ),
            );
        }
        if form.like.is_none() {
            self.show_own_grid(ui, model, around);
        }
        self.show_resampling(ui);
    }

    /// The coordinate system and the size of the pixels.
    fn show_own_grid(&mut self, ui: &mut Ui, model: Model, around: Around) {
        let form = &mut self.form;
        let same = format!("Same as {}", model.name);
        if let Some(own) = model.crs {
            let chosen = (form.crs.as_ref()).map_or_else(|| same.clone(), |crs| crs.name.clone());
            let of_map = around.map.filter(|crs| *crs != own);
            choice(ui, "System:", &chosen, |ui| {
                ui.selectable_value(&mut form.crs, None, same.as_str());
                if let Some(crs) = of_map {
                    let text = format!("That of the map: {}", crs.name);
                    ui.selectable_value(&mut form.crs, Some(crs.clone()), text);
                }
                for code in [4326, 3857] {
                    if let Ok(crs) = Crs::from_epsg(code)
                        && own.epsg != Some(code as i32)
                        && of_map.is_none_or(|map| map.epsg != Some(code as i32))
                    {
                        let name = crs.name.clone();
                        ui.selectable_value(&mut form.crs, Some(crs), name);
                    }
                }
            });
            labelled(ui, "Other code:", |ui, label| {
                let edit = egui::TextEdit::singleline(&mut self.code)
                    .desired_width(80.0)
                    .hint_text("EPSG");
                let edit = ui.add(edit).labelled_by(label);
                let is_entered =
                    edit.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                if ui.button("Take it").clicked() || is_entered {
                    let code = self.code.trim().trim_start_matches("EPSG:").parse();
                    let crs = code
                        .map_err(|_| "A code is a number, such as 25832".to_owned())
                        .and_then(|code| Crs::from_epsg(code).map_err(|error| error.to_string()));
                    self.code_problem = crs.as_ref().err().cloned();
                    if let Ok(crs) = crs {
                        form.crs = Some(crs);
                        self.code.clear();
                    }
                }
            });
            if let Some(problem) = &self.code_problem {
                warning(ui, problem);
            }
        }
        field(
            ui,
            "Pixel size:",
            &mut form.pixel_size,
            if model.has_pixels { "as now" } else { "" },
            "The side of a pixel, in the units of the coordinate system of the result",
        );
    }

    fn show_resampling(&mut self, ui: &mut Ui) {
        let form = &mut self.form;
        let found = (self.foretold.as_ref()).and_then(|(_, it)| it.as_ref().ok()?.0.resampling);
        if found.is_some() || form.resampling.is_some() {
            let automatic = match (form.resampling, found) {
                (None, Some(found)) => format!("What suits: {}", resampling_name(found)),
                _ => "What suits".into(),
            };
            let chosen = match form.resampling {
                Some(resampling) => resampling_name(resampling),
                None => automatic.as_str(),
            };
            choice(ui, "New pixels:", chosen, |ui| {
                ui.selectable_value(&mut form.resampling, None, automatic.as_str());
                for resampling in Resampling::ALL {
                    let name = resampling_name(resampling);
                    ui.selectable_value(&mut form.resampling, Some(resampling), name);
                }
            });
        }
    }

    pub fn show_gaps(&mut self, ui: &mut Ui) {
        field(
            ui,
            "Fill gaps:",
            &mut self.form.fill_gaps,
            "no",
            "Gives pixels without data a value from those around them, up to this many pixels away",
        );
        if !self.form.fill_gaps.trim().is_empty() {
            smoothing_of_filled(ui, &mut self.form.smoothing);
        }
    }

    /// `same` is what the kind is called that the result has when nothing is chosen, and `own` that kind, where it is known.
    pub fn show_numbers(&mut self, ui: &mut Ui, same: &str, own: Option<Numbers>) {
        let form = &mut self.form;
        let automatic = match own {
            Some(own) => format!("{same}: {}", numbers_text(own)),
            None => same.into(),
        };
        let chosen = (form.numbers).map_or_else(|| same.into(), numbers_text);
        choice(ui, "Numbers:", &chosen, |ui| {
            ui.selectable_value(&mut form.numbers, None, automatic);
            for numbers in Numbers::COMMON {
                if Some(numbers) != own {
                    let text = numbers_text(numbers);
                    ui.selectable_value(&mut form.numbers, Some(numbers), text);
                }
            }
        });
        let Some(numbers) = form.numbers else {
            return;
        };
        let can_stretch = numbers.is_whole();
        if !can_stretch && form.misfits == Misfits::Stretch {
            form.misfits = Misfits::Refuse;
        }
        choice(ui, "Misfits:", form.misfits.name(), |ui| {
            for misfits in [Misfits::Refuse, Misfits::CutOff, Misfits::Stretch] {
                if misfits != Misfits::Stretch || can_stretch {
                    ui.selectable_value(&mut form.misfits, misfits, misfits.name());
                }
            }
        });
        if form.misfits == Misfits::Stretch {
            let hint =
                "Values beyond the range are cut off. The file says how to get the old values back";
            field(ui, "From:", &mut form.range[0], "the lowest", hint);
            field(ui, "To:", &mut form.range[1], "the highest", hint);
        } else if numbers.is_whole() && own.is_none_or(|own| !own.is_whole()) {
            note(ui, "Fractions are rounded to whole numbers.");
        }
    }

    #[cfg(test)]
    pub fn set_tile_size(&mut self, side: usize) {
        self.form.tiles.1 = side;
    }

    /// Whether the panel makes one file or a folder of tiles.
    pub fn show_tiles(&mut self, ui: &mut Ui, model: Model) {
        let form = &mut self.form;
        let (is_split, side) = &mut form.tiles;
        let name = |is_split: bool| match is_split {
            false => "One file",
            true => "A folder of tiles",
        };
        choice(ui, "Make:", name(*is_split), |ui| {
            ui.selectable_value(is_split, false, name(false));
            ui.selectable_value(is_split, true, name(true))
                .on_hover_text(
                    "Several GeoTIFF files side by side, for programs that cannot take a large one",
                );
        });
        if !*is_split {
            return;
        }
        form.format = RasterFormat::GeoTiff;
        labelled(ui, "Tile size:", |ui, label| {
            let drag = egui::DragValue::new(side)
                .range(SMALLEST_TILE..=1_000_000)
                .speed(50.0)
                .suffix(" pixels");
            let hint = "The side of a tile. Those at the right and at the bottom can be smaller";
            ui.add(drag).labelled_by(label).on_hover_text(hint);
        });
        let tiling = Tiling::of(*side);
        // Another grid can have another unit.
        let crs = (form.like.is_none()).then_some(form.crs.as_ref().or(model.crs));
        let unit = (crs.flatten()).filter(|crs| !crs.is_geographic());
        let Some((_, Ok((outlook, _)))) = &self.foretold else {
            return;
        };
        let Ok((across, down)) = tiling.count(outlook) else {
            return;
        };
        let count = match across * down {
            1 => "1 tile".to_owned(),
            count => format!("{count} tiles, {across} across and {down} down"),
        };
        let wide = unit.map_or_else(String::new, |crs| {
            let side = tiling.side as f64 * outlook.pixel_width * crs.metres_per_unit();
            let side = sizes::usual_text(sizes::measures(ui.ctx()), side);
            format!(", each up to {side} wide")
        });
        note(
            ui,
            &format!(
                "{count}{wide}. Those without any data are left out. The folder opens again as one layer."
            ),
        );
    }

    pub fn show_storage(&mut self, ui: &mut Ui) {
        let is_split = self.maker == Maker::Export && self.form.tiles.0;
        let form = &mut self.form;
        let format = form.format;
        // Tiles are GeoTIFF files.
        if !is_split {
            choice(ui, "Format:", format.name(), |ui| {
                for format in RasterFormat::ALL {
                    ui.selectable_value(&mut form.format, format, format.name());
                }
            });
        }
        match format {
            RasterFormat::Png => note(
                ui,
                "One or three bands of 8 or 16 bits. A file beside it says where it lies.",
            ),
            RasterFormat::Jpeg => note(
                ui,
                "One or three bands of 8 bits. A file beside it says where it lies.",
            ),
            RasterFormat::WebP => note(
                ui,
                "Three bands of 8 bits. A file beside it says where it lies.",
            ),
            RasterFormat::AsciiGrid => note(ui, "One band, as text."),
            RasterFormat::GeoPackage => note(ui, "Photographs of 8 bits, or one band of heights."),
            RasterFormat::Xyz => note(ui, "One band, as a line of text for each pixel."),
            RasterFormat::GeoTiff | RasterFormat::Imagine => {}
        }
        if format == RasterFormat::Xyz {
            show_xyz(ui, form);
        }
        let packs = Pack::of(format);
        let mut pack = form.pack();
        if packs.len() > 1 {
            choice(ui, "Compress:", pack.name_in(format), |ui| {
                for &one in packs {
                    let entry = ui.selectable_value(&mut pack, one, one.name_in(format));
                    if entry.clicked() {
                        form.pack = one;
                    }
                }
            });
        }
        match pack {
            Pack::Jpeg | Pack::Webp => {
                labelled(ui, "Quality:", |ui, label| {
                    ui.add(egui::Slider::new(&mut form.quality, 1..=100))
                        .labelled_by(label);
                });
                let name = match pack {
                    Pack::Webp => "WebP",
                    _ => "JPEG",
                };
                warning(
                    ui,
                    &format!(
                        "{name} changes the pixels for good. It suits photographs, not measurements."
                    ),
                );
            }
            Pack::Rounded => {
                let hint = "No value changes by more than this, in the units of the values";
                field(ui, "At most:", &mut form.tolerance, "0.01", hint);
                warning(ui, "Rounding changes the values for good.");
            }
            Pack::Zstd | Pack::WebpLossless => {
                note(ui, "Older programs may not be able to open it.")
            }
            _ => {}
        }
        if format != RasterFormat::GeoTiff {
            return;
        }
        let name = |layout: Layout| match layout {
            Layout::Tiles => "Tiles",
            Layout::Strips => "Strips, for old programs",
            Layout::CloudOptimized => "Cloud-optimized",
        };
        choice(ui, "Layout:", name(form.layout), |ui| {
            for layout in [Layout::Tiles, Layout::Strips, Layout::CloudOptimized] {
                ui.selectable_value(&mut form.layout, layout, name(layout));
            }
        });
        if form.layout == Layout::CloudOptimized {
            note(
                ui,
                "With overviews inside, for reading parts over the internet.",
            );
        }
    }
}

/// How the lines of XYZ text are written.
fn show_xyz(ui: &mut Ui, form: &mut Form) {
    let xyz = &mut form.xyz;
    choice(ui, "Between:", separator_name(xyz.separator), |ui| {
        for separator in Separator::ALL {
            let name = separator_name(separator);
            ui.selectable_value(&mut xyz.separator, separator, name);
        }
    });
    ui.checkbox(&mut xyz.has_header, "Name the columns in the first line");
    let hint = "Written for pixels without data. When it is empty, they are left out";
    field(ui, "No data:", &mut form.missing, "left out", hint);
}

/// The kind of number of a file, where it is a common one.
pub fn numbers_of(info: &RasterInfo, band: usize) -> Option<Numbers> {
    let own = info.bands.get(band - 1)?;
    (Numbers::COMMON.into_iter()).find(|it| it.name() == own.data_type)
}

/// The radius that smoothing what is filled begins with, in pixels.
pub const USUAL_SMOOTHING: usize = 10;

/// Whether to smooth what is filled, and how widely.
pub fn smoothing_of_filled(ui: &mut Ui, (is_on, radius): &mut (bool, usize)) {
    ui.checkbox(is_on, "Smooth what is filled").on_hover_text(
        "Evens out the seams that filling leaves in large areas. Pixels that are not filled stay as they are",
    );
    if *is_on {
        let hint = "Each filled pixel gets the mean of those this near, the nearer counting more";
        radius_of_smoothing(ui, radius, hint);
    }
}

pub fn radius_of_smoothing(ui: &mut Ui, radius: &mut usize, hint: &str) {
    steady(ui, "Radius:", |ui| {
        let label = ui.label("Radius:");
        let value = egui::DragValue::new(radius)
            .range(1..=SMOOTHEST)
            .suffix(" pixels");
        ui.add(value).labelled_by(label.id).on_hover_text(hint);
    });
}

/// A text to type, with what is meant when it is empty.
pub fn field(ui: &mut Ui, label: &str, text: &mut String, empty: &str, hint: &str) {
    labelled(ui, label, |ui, label| {
        let field = egui::TextEdit::singleline(text)
            .hint_text(empty)
            .desired_width(ui.available_width());
        ui.add(field).labelled_by(label).on_hover_text(hint);
    });
}

/// The same for a size, with its unit behind the field.
pub fn sized_field(ui: &mut Ui, label: &str, typed: &mut Typed, empty: &str, hint: &str) {
    labelled(ui, label, |ui, label| {
        let unit = egui::WidgetText::from(typed.unit());
        let unit = unit.into_galley(ui, None, f32::INFINITY, egui::TextStyle::Body);
        let room = match unit.is_empty() {
            true => 0.0,
            false => unit.size().x + ui.spacing().item_spacing.x,
        };
        let field = egui::TextEdit::singleline(&mut typed.text)
            .hint_text(empty)
            .desired_width((ui.available_width() - room).max(20.0));
        ui.add(field).labelled_by(label).on_hover_text(hint);
        if room > 0.0 {
            ui.label(unit);
        }
    });
}

/// A field for a length, which is in metres whatever it is typed in. `range` is in metres too. Returns whether it was changed.
pub fn length_drag(
    ui: &mut Ui,
    label: &str,
    metres: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    speed: f64,
    hint: &str,
) -> bool {
    let unit = sizes::measures(ui.ctx()).length();
    let mut is_changed = false;
    labelled(ui, label, |ui, label| {
        let mut count = unit.of(*metres);
        let drag = egui::DragValue::new(&mut count)
            .range(unit.of(*range.start())..=unit.of(*range.end()))
            .speed(speed)
            .suffix(format!(" {}", unit.name));
        is_changed = (ui.add(drag).labelled_by(label).on_hover_text(hint)).changed();
        if is_changed {
            *metres = unit.to_metric(count);
        }
    });
    is_changed
}

fn resampling_name(resampling: Resampling) -> &'static str {
    match resampling {
        Resampling::Nearest => "nearest",
        Resampling::Bilinear => "bilinear",
        Resampling::Cubic => "cubic",
        Resampling::Average => "average",
        Resampling::MostCommon => "most common",
    }
}

fn numbers_text(numbers: Numbers) -> String {
    let (low, high) = numbers.limits();
    match numbers {
        Numbers::Float32 => "fractions, 32 bits".into(),
        Numbers::Float64 => "fractions, 64 bits".into(),
        _ => format!("whole, {low} to {high}"),
    }
}
