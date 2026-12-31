//! Changing a raster step by step, and taking the steps back. The file itself is only written when the result is saved.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;
use std::{fs, iter};

use tempfile::TempDir;

use crate::convert::touched;
use crate::crs::{Conversion, Crs};
use crate::cut::{Cut, Fill, Shape};
use crate::description::{Description, control_points, same_nodata};
use crate::edges::KeepingEdges;
use crate::error::{Error, Result};
use crate::gaps::{FARTHEST, Gaps, USUAL_REACH};
use crate::identify::shortest;
use crate::job::{OnProgress, report};
use crate::made_by::name_of;
use crate::measures::length_in_both;
use crate::new_file::{COMPANIONS, with_suffix};
use crate::numbers::Numbers;
use crate::overlay::{EditedView, Shown};
use crate::parts::Parts;
use crate::pieces::{Changed, Layer, Pieces, Reader, with_layer};
use crate::placed::Affine;
use crate::raster::{Raster, Window};
use crate::relief::Ground;
use crate::repaint::{Repaint, Rule, is_missing};
use crate::retouch::{Band, Chosen, Counts, How, Retouch};
use crate::saving::loses_detail;
use crate::smooth::check_smoothing;

/// The part of an edit that is looking for a value that no pixel has, when it has to.
const LOOKING: f64 = 0.4;

/// The part of filling spikes that is finding them.
const FINDING: f64 = 0.5;

/// Which pixels an edit changes.
#[derive(Debug, Clone, PartialEq)]
pub enum Spot {
    /// Counted from 0, from the top left corner.
    Pixel {
        column: usize,
        row: usize,
    },
    /// Those whose middle lies in a polygon, or that touch an area.
    Inside(Cut),
    /// Those whose middle lies at most `radius` pixels from a line, as a brush paints them. The line is in the coordinates of
    /// `crs`, or of the file when that is `None`; a file without a position has its rows go down from 0. A line of one point is
    /// a circle.
    Stroke {
        line: Vec<(f64, f64)>,
        crs: Option<Crs>,
        radius: f64,
    },
    /// Those that the first band of another raster file marks, with data other than 0 where they lie: its nearest pixel to the
    /// middle of each. Such as a mask of what is not ground.
    Marked {
        file: PathBuf,
    },
    Everywhere,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// What the pixels are to mean, as a click on the map shows it: the scale and offset of the band are applied. One value
    /// for all the bands, or one for each.
    Values(Vec<f64>),
    NoData,
    /// Values from the data around: the mean of the nearest in each quarter around a pixel, the nearer counting more. Classes
    /// take the nearest value. `distance` is how far away that data may lie, in pixels: when it is not given, far enough to
    /// reach the middle of the pixels, or 100 for gaps. `only_gaps` leaves the pixels with data as they are. With
    /// [`Spot::Everywhere`] only gaps can be filled. `smoothing` evens out the seams where one nearest pixel gives way to the
    /// next: the filled pixels, and no others, are smoothed within that radius as [`Change::Smooth`] does.
    Fill {
        distance: Option<usize>,
        only_gaps: bool,
        smoothing: Option<usize>,
    },
    /// Added to what the pixels mean, as a click shows it. One value for all the bands, or one for each. Pixels without data
    /// stay so, and values that the file cannot hold are cut off.
    Add(Vec<f64>),
    /// Multiplies what the pixels mean, as [`Change::Add`] adds to it.
    Multiply(Vec<f64>),
    /// The mean of the pixels with data at most `radius` columns and rows away, the nearer counting more, as a bell curve whose
    /// standard deviation is half the radius. Pixels without data stay so. From 1 to [`SMOOTHEST`](crate::SMOOTHEST).
    Smooth {
        radius: usize,
    },
    /// Smoothed so that edges stay sharp, such as those of roofs, walls and kerbs, as Sun and others (2007) smooth a mesh: the
    /// way the surface faces at each pixel is smoothed among the pixels at most `within` columns and rows away that face ways
    /// less than `edges` degrees apart, and the heights then follow it, in so many `rounds`, each pixel from its eight
    /// neighbours. A height changes by at most `at_most`, in what the band means, when it is given. Pixels without data stay so.
    /// The unit of each band has to be one of length, or none, which counts as metres.
    SmoothKeepingEdges {
        edges: f64,
        within: usize,
        rounds: usize,
        at_most: Option<f64>,
    },
    /// Heights from the ground around the pixels: from the pixels with data that are not chosen and touch a chosen one, at a side
    /// or a corner. For a building on a slope, where filling from around falls short. Pixels without data stay so.
    Level(Level),
    /// What the pixels of another raster file mean where these lie, converted to the unit of each band when both say theirs:
    /// band `bands[i]` of it for the i-th band that changes, one band for all, or, when `bands` is empty, the band of the same
    /// number. Classes take the nearest pixel of it, other values are mixed bilinearly. Pixels that it has no data for stay as
    /// they were, and pixels without data get it. `meets_edge` adds to each band the median of how much more the pixels around
    /// the chosen ones mean than the other file does there, for a patch from another survey.
    CopyFrom {
        file: PathBuf,
        bands: Vec<usize>,
        meets_edge: bool,
    },
    /// Pixels that stand out from those around them, such as birds, a crane or noise in a surface, filled from the data around
    /// as [`Change::Fill`] fills: those whose value lies more than `by` above or below the median of the pixels with data whose
    /// middles lie within `within` metres on the ground. The circle has to be wider than the spikes, and narrower than what is
    /// to stay: a building narrower than it stands out too. In one band, whose unit `by` is in. [`Editing::spikes`] finds them
    /// without changing them.
    Spikes {
        within: f64,
        by: f64,
    },
}

/// How [`Change::Level`] takes the ground around.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// The plane closest to the pixels around, by least squares.
    Plane,
    /// Level, at the lowest of them.
    Lowest,
}

/// A change to pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub spot: Spot,
    /// Counted from 1. Empty for all but the one that says how opaque pixels are.
    pub bands: Vec<usize>,
    pub change: Change,
}

impl Edit {
    /// What it does, in words, for the record of how a file was made.
    pub(crate) fn words(&self) -> String {
        let number = crate::identify::number_text;
        let numbers = |values: &[f64]| {
            values
                .iter()
                .map(|&value| number(value))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let change = match &self.change {
            Change::Values(values) => format!("set to {}", numbers(values)),
            Change::NoData => "set to no data".to_owned(),
            Change::Fill {
                only_gaps: true, ..
            } => "gaps filled from the data around".to_owned(),
            Change::Fill { .. } => "filled from the data around".to_owned(),
            Change::Add(values) => format!("{} added", numbers(values)),
            Change::Multiply(values) => format!("multiplied by {}", numbers(values)),
            Change::Smooth { radius } => format!("smoothed, {radius} pixels around"),
            Change::SmoothKeepingEdges {
                edges,
                within,
                rounds,
                at_most,
            } => {
                let mut words = format!(
                    "smoothed keeping edges sharper than {}°, {within} pixels around, in {rounds} rounds",
                    number(*edges)
                );
                if let Some(at_most) = at_most {
                    words += &format!(", changing heights by at most {}", number(*at_most));
                }
                words
            }
            Change::Level(Level::Plane) => {
                "levelled to a plane through the ground around".to_owned()
            }
            Change::Level(Level::Lowest) => {
                "levelled at the lowest of the ground around".to_owned()
            }
            Change::CopyFrom {
                file,
                bands,
                meets_edge,
            } => {
                let mut words = format!("copied from {}", name_of(file));
                match bands.as_slice() {
                    [] => {}
                    [band] => words += &format!(", its band {band}"),
                    bands => words += &format!(", its bands {}", numbers_of(bands)),
                }
                if *meets_edge {
                    words += ", meeting the heights at the edge";
                }
                words
            }
            Change::Spikes { within, by } => format!(
                "spikes filled from the data around: those standing out by more than {} from the median within {} m",
                number(*by),
                number(*within)
            ),
        };
        let spot = match &self.spot {
            Spot::Pixel { column, row } => format!("the pixel in column {column}, row {row}"),
            Spot::Inside(cut) => match &cut.shape {
                crate::cut::Shape::Area(_) => "pixels in a rectangle".to_owned(),
                crate::cut::Shape::Polygons(_) => "pixels in polygons".to_owned(),
            },
            Spot::Stroke { .. } => "pixels along a stroke".to_owned(),
            Spot::Marked { file } => format!("the pixels that {} marks", name_of(file)),
            Spot::Everywhere => "every pixel".to_owned(),
        };
        let bands = match self.bands.as_slice() {
            [] => String::new(),
            [band] => format!(", band {band}"),
            bands => format!(", bands {}", numbers_of(bands)),
        };
        format!("{change}: {spot}{bands}")
    }
}

fn numbers_of(bands: &[usize]) -> String {
    let numbers: Vec<String> = bands.iter().map(usize::to_string).collect();
    numbers.join(", ")
}

/// What an edit did.
#[derive(Debug, Clone, PartialEq)]
pub struct Edited {
    /// The pixels that were asked for. Some may have had the new value before. For a fill, those that were to be filled.
    pub pixels: u64,
    /// Whether anything is different now. If not, there is nothing to undo.
    pub is_different: bool,
    /// What the pixels mean now, for each band. Rounding can make it differ from what was asked for. Empty for no data.
    pub values: Vec<f64>,
    /// How the file says from now on which pixels hold no data, when it could not before.
    pub marking: Option<NewMarking>,
    /// Values worked out that the file could not hold, which became the lowest or highest that it can.
    pub cut_off: u64,
    /// Pixels to be filled that had no data near enough, or to be copied that the other file has no data for, which stay as
    /// they were.
    pub out_of_reach: u64,
    /// For a copy that meets the heights at the edge, what was added to each band. Empty otherwise.
    pub shifted: Vec<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NewMarking {
    /// The nodata value, which no pixel had.
    Nodata(f64),
    /// A mask, since every value is in use or the file does not keep values as they are.
    Mask,
}

/// The edits to one file, until they are given up.
pub struct Editing {
    pub(crate) folder: Arc<TempDir>,
    pub(crate) path: PathBuf,
    /// What ties temporary overviews to the file.
    pub(crate) tie: Option<PathBuf>,
    pub(crate) stamp: Stamp,
    pub(crate) pieces: Pieces,
    pub(crate) has_classes: bool,
    /// What the file said when editing began.
    first: About,
    steps: Vec<Step>,
    /// How many of the steps count. The others were undone.
    at: usize,
    /// What the file holds, where that differs from how it was when editing began.
    pub(crate) in_file: Held,
    /// The pixels of then, where saving has replaced them.
    pub(crate) originals: Changed,
    /// The number of the next files with pieces.
    pub(crate) next: usize,
    /// How many of the steps the file holds since it was last saved.
    pub(crate) saved_at: usize,
    /// The other files that the edits took pixels or marks from, which saving as another file never replaces, each with
    /// how many steps there were with that edit.
    pub(crate) taken_from: Vec<(usize, PathBuf)>,
}

/// What the raster says about itself.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct About {
    pub(crate) description: Description,
    pub(crate) has_mask: bool,
}

struct Step {
    changed: Changed,
    about: About,
    /// What it did, in words, for the record of how a file was made.
    words: String,
}

#[derive(Debug, Clone)]
pub(crate) struct Held {
    pub(crate) changed: Changed,
    pub(crate) about: About,
}

/// The sizes of a file and of those that belong to it, and when they were changed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stamp(Vec<Option<(u64, Option<SystemTime>)>>);

impl Stamp {
    pub(crate) fn of(path: &Path) -> Self {
        // Other programs write what they measure into `.aux.xml` as soon as they open a file. No pixels are read from that, and
        // what it says about the file is in the description, which is written again.
        let companions = (COMPANIONS.iter())
            .filter(|suffix| **suffix != ".aux.xml")
            .map(|suffix| with_suffix(path, suffix));
        let stamps = iter::once(path.to_owned()).chain(companions).map(|file| {
            let about = fs::metadata(file).ok()?;
            Some((about.len(), about.modified().ok()))
        });
        Stamp(stamps.collect())
    }
}

impl Editing {
    /// Starts to edit the file that `raster` shows. The raster itself stays as it is.
    pub fn new(raster: &Raster) -> Result<Self> {
        let path = raster.info().path.display();
        Editing::start(raster).map_err(|error| error.context(format_args!("cannot edit {path}")))
    }

    fn start(raster: &Raster) -> Result<Self> {
        let info = raster.info();
        if info.layer.is_some() {
            return Err(Error::new(format!(
                "a raster of a {} is only read: convert it to a GeoTIFF file, and edit that",
                info.format
            )));
        }
        if raster.tiled().is_some() {
            return Err(Error::new(
                "a folder of tiles is only read: convert it to a GeoTIFF file, and edit that",
            ));
        }
        let mut nodata = info.bands.iter().filter_map(|band| band.nodata);
        if let Some(first) = nodata.next()
            && let Some(other) = nodata.find(|it| !same_nodata(Some(*it), Some(first)))
        {
            return Err(Error::new(format!(
                "its bands mark pixels without data with different values, {first} and {other}, and a GeoTIFF file can hold one for \
                 all. Export a copy first"
            )));
        }
        let stamp = Stamp::of(&info.path);
        if stamp.0[0].as_ref().map(|about| about.0) != Some(info.file_size) {
            return Err(has_changed());
        }
        let folder = tempfile::Builder::new()
            .prefix("geotiffy-edits-")
            .tempdir()
            .map_err(|error| Error::new(format!("cannot write temporary files: {error}")))?;
        let first = About {
            description: Description::of(raster)?,
            has_mask: info.has_mask,
        };
        Ok(Editing {
            folder: Arc::new(folder),
            path: info.path.clone(),
            tie: raster.tie().map(Path::to_owned),
            stamp,
            pieces: Pieces::of(raster)?,
            has_classes: info.bands.iter().any(|band| band.palette.is_some())
                || raster.seems_classified(),
            in_file: Held {
                changed: Changed::new(),
                about: first.clone(),
            },
            first,
            steps: Vec::new(),
            at: 0,
            originals: Changed::new(),
            next: 0,
            saved_at: 0,
            taken_from: Vec::new(),
        })
    }

    /// What the file would say about itself if it were saved now.
    pub fn description(&self) -> &Description {
        &self.about().description
    }

    pub fn can_undo(&self) -> bool {
        self.at > 0
    }

    pub fn can_redo(&self) -> bool {
        self.at < self.steps.len()
    }

    /// Takes the last edit back. Returns whether there was one.
    pub fn undo(&mut self) -> bool {
        let can = self.can_undo();
        self.at -= usize::from(can);
        can
    }

    /// Makes the last edit again that was taken back. Returns whether there was one.
    pub fn redo(&mut self) -> bool {
        let can = self.can_redo();
        self.at += usize::from(can);
        can
    }

    /// Whether saving would change the file.
    pub fn has_unsaved(&self) -> bool {
        let (now, held) = (self.changed(), &self.in_file.changed);
        self.in_file.about != *self.about()
            || (now.keys().chain(held.keys()))
                .any(|place| place.level == 0 && now.get(place) != held.get(place))
    }

    /// Whether the file on the disk and its overviews show all this by themselves, so that no [`view`](Self::view) is needed.
    /// After saving that can still be false: overviews in a temporary file are not saved.
    pub fn is_in_file(&self) -> bool {
        self.in_file.about == *self.about() && self.over_file().is_empty()
    }

    /// The raster with its edits, for showing it and for working with it before it is saved.
    pub fn view(&self) -> Result<EditedView> {
        (self.show()).map_err(|error| error.context("cannot show the edits"))
    }

    fn show(&self) -> Result<EditedView> {
        let file = self.open()?;
        let about = self.about();
        // For a picture that is decoded here, GDAL opens another name than its path.
        let opened = PathBuf::from(gdal::Metadata::description(file.dataset())?);
        Shown {
            masks_overviews: about.has_mask && self.masks_overviews(&file)?,
            source: self.tie.as_deref().unwrap_or(&opened),
            pieces: &self.pieces,
            changed: &self.over_file(),
            now: &about.description,
            own: &Description::of(&file)?,
            has_mask: about.has_mask,
            file: &file,
        }
        .write(&self.folder)
    }

    /// Changes pixels. When it fails or is stopped, everything is as it was.
    pub fn edit(&mut self, edit: &Edit, on_progress: OnProgress) -> Result<Edited> {
        self.edit_where(edit, None, on_progress)
    }

    /// Changes the pixels that an open raster marks, which can have edits of its own. `edit` names its file in its spot.
    pub(crate) fn edit_marked(
        &mut self,
        edit: &Edit,
        marks: &Raster,
        on_progress: OnProgress,
    ) -> Result<Edited> {
        self.edit_where(edit, Some((marks, &|_| true)), on_progress)
    }

    /// The same where the marks have certain values. `None` when none of them does.
    pub(crate) fn edit_marked_as(
        &mut self,
        edit: &Edit,
        marks: &Raster,
        takes: &dyn Fn(f64) -> bool,
        on_progress: OnProgress,
    ) -> Result<Option<Edited>> {
        if runs_of_marks(&self.open()?, marks, takes)?.is_empty() {
            return Ok(None);
        }
        self.edit_where(edit, Some((marks, takes)), on_progress)
            .map(Some)
    }

    fn edit_where(
        &mut self,
        edit: &Edit,
        marks: Option<Marks>,
        on_progress: OnProgress,
    ) -> Result<Edited> {
        let before = self.at;
        let edited = self.edit_pixels(edit, marks, on_progress)?;
        if self.at > before {
            self.taken_from.retain(|(at, _)| *at <= before);
            if let Spot::Marked { file } = &edit.spot {
                self.taken_from.push((self.at, file.clone()));
            }
            if let Change::CopyFrom { file, .. } = &edit.change {
                self.taken_from.push((self.at, file.clone()));
            }
        }
        Ok(edited)
    }

    fn edit_pixels(
        &mut self,
        edit: &Edit,
        marks: Option<Marks>,
        on_progress: OnProgress,
    ) -> Result<Edited> {
        self.check_is_same()?;
        let reader = Reader::new(self.open()?, &self.pieces, self.over_file());
        let (mut window, mut chosen) = match marks {
            Some((marks, takes)) => marked(&reader.file, marks, takes)?,
            None => self.spot(&edit.spot, &reader.file)?,
        };
        let bands = self.bands(&reader.file, &edit.bands)?;
        if let Some(mut retouch) = self.retouch(edit, window, &reader.file, &bands)? {
            let mut start = 0.0;
            if let Change::Spikes { within, by } = edit.change {
                let found = self.find_spikes(
                    &reader,
                    window,
                    chosen.as_ref(),
                    &retouch,
                    (within, by),
                    &mut |part| on_progress(part * FINDING),
                )?;
                let width = self.pieces.levels[0].0;
                window = crate::spikes::window_of(&found, width).ok_or_else(|| {
                    Error::new(format!(
                        "no pixel stands out by more than {} from the median within {}",
                        crate::identify::number_text(by),
                        length_in_both(within, f64::round)
                    ))
                })?;
                chosen = Some(Chosen::Places {
                    width,
                    places: found,
                });
                start = FINDING;
            }
            if let How::Level { level, .. } = retouch.how {
                let planes =
                    self.ground_around(&reader, window, chosen.as_ref(), &retouch, level)?;
                retouch.how = How::Level { level, planes };
            }
            let (own, other);
            let mut copying = None;
            if let Change::CopyFrom {
                file,
                bands: from,
                meets_edge,
            } = &edit.change
            {
                other = Raster::open(file)?;
                own = self.open()?;
                let (plan, scales) = self.copying(&own, &other, &retouch, from)?;
                let copied = plan.computed.as_ref().expect("they are always computed");
                let shifts = match meets_edge {
                    true => (self.edge_shifts(&reader, window, chosen.as_ref(), &retouch))
                        .copied(copied, &scales)?,
                    false => vec![0.0; scales.len()],
                };
                retouch.how = How::Copy { scales, shifts };
                copying = Some(plan);
            }
            let copied = copying.as_ref().and_then(|plan| plan.computed.as_ref());
            let (edited, changed, about) = self.retouch_pixels(
                &retouch,
                reader,
                window,
                chosen.as_ref(),
                copied,
                &mut |part| on_progress(start + part * (1.0 - start)),
            )?;
            if edited.is_different {
                let mut words = edit.words();
                if !edited.shifted.is_empty() {
                    let shifts: Vec<String> = (edited.shifted.iter())
                        .map(|&shift| crate::identify::number_text(shift))
                        .collect();
                    words += &format!(" (plus {})", shifts.join(", "));
                }
                self.add(changed, about, words);
            }
            return Ok(edited);
        }
        let mut about = self.about().clone();
        let (mut values, mut marking, mut start) = (Vec::new(), None, 0.0);

        // For each layer that changes, the value that its pixels get.
        let mut layers: Vec<(Layer, f64)> = Vec::new();
        match &edit.change {
            Change::Values(wanted) => {
                if ![1, bands.len()].contains(&wanted.len()) {
                    return Err(Error::new(format!(
                        "{} values are given for {} bands",
                        wanted.len(),
                        bands.len()
                    )));
                }
                for (index, &band) in bands.iter().enumerate() {
                    let wanted = wanted[index.min(wanted.len() - 1)];
                    let (stored, meant) = self.stored(&reader.file, &about, band, wanted)?;
                    layers.push((Layer::Band(band), stored));
                    values.push(meant);
                }
                // A pixel that gets a value is one that can be seen.
                if let Some(band) = reader.file.hiding_band()
                    && !bands.contains(&band)
                {
                    layers.push((Layer::Band(band), reader.file.opaque()));
                }
                if about.has_mask {
                    layers.push((Layer::Mask, 255.0));
                }
            }
            Change::Fill { .. }
            | Change::Add(_)
            | Change::Multiply(_)
            | Change::Smooth { .. }
            | Change::SmoothKeepingEdges { .. }
            | Change::Level(_)
            | Change::CopyFrom { .. }
            | Change::Spikes { .. } => {
                unreachable!("retouched above")
            }
            Change::NoData => {
                let in_all_bands = |what: &str| match bands == reader.file.colours() {
                    true => Ok(()),
                    false => Err(Error::new(format!(
                        "{what} hides a pixel in all bands, so it cannot lose its data in some of them"
                    ))),
                };
                let in_bands = |nodata| bands.iter().map(move |&band| (Layer::Band(band), nodata));
                if let Some(nodata) = about.description.nodata {
                    layers.extend(in_bands(nodata));
                } else if let Some(band) = reader.file.hiding_band() {
                    in_all_bands("its opacity")?;
                    layers.push((Layer::Band(band), 0.0));
                } else if about.has_mask {
                    in_all_bands("its mask")?;
                    layers.push((Layer::Mask, 0.0));
                } else {
                    start = LOOKING;
                    // JPEG and WebP do not keep a value as it is, so none can stand for no data.
                    let nodata = match loses_detail(&reader.file) {
                        true => None,
                        false => self.unused(&reader, &mut |part| on_progress(part * LOOKING))?,
                    };
                    if let Some(nodata) = nodata {
                        about.description.nodata = Some(nodata);
                        marking = Some(NewMarking::Nodata(nodata));
                        layers.extend(in_bands(nodata));
                    } else {
                        in_all_bands("a mask, which is needed since no value is free,")?;
                        about.has_mask = true;
                        marking = Some(NewMarking::Mask);
                        layers.push((Layer::Mask, 0.0));
                    }
                }
            }
        }

        let mut pixels = 0;
        let changed = Repaint {
            editing: self,
            about: &about,
            masks_overviews: self.masks_overviews(&reader.file)?,
            rule: Rule::Set {
                chosen: chosen.as_ref(),
                values: &layers,
                pixels: &mut pixels,
            },
        }
        .run(reader, window, &mut |part| {
            on_progress(start + part * (1.0 - start))
        })?;
        if pixels == 0 {
            return Err(Error::new("no pixel has its middle inside the outline"));
        }
        let is_different = !changed.is_empty() || about != *self.about();
        if is_different {
            self.add(changed, about, edit.words());
        }
        Ok(Edited {
            pixels,
            is_different,
            values,
            marking,
            cut_off: 0,
            out_of_reach: 0,
            shifted: Vec::new(),
        })
    }

    /// How the pixels get new values from their old ones, or `None` when they are simply set.
    pub(crate) fn retouch(
        &self,
        edit: &Edit,
        window: Window,
        file: &Raster,
        bands: &[usize],
    ) -> Result<Option<Retouch>> {
        let mut amounts = &[0.0][..];
        let mut how = match &edit.change {
            Change::Values(_) | Change::NoData => return Ok(None),
            &Change::Fill {
                distance,
                only_gaps,
                smoothing,
            } => {
                if let Some(radius) = smoothing {
                    check_smoothing(radius, self.has_classes)?;
                }
                let only_gaps = only_gaps || edit.spot == Spot::Everywhere;
                let reach = match distance {
                    Some(distance) if (1..=FARTHEST).contains(&distance) => distance,
                    Some(_) => {
                        return Err(Error::new(format!(
                            "the distance goes from 1 to {FARTHEST} pixels"
                        )));
                    }
                    None if only_gaps => USUAL_REACH,
                    // Far enough from the edge of the window to its middle.
                    None => (window.width.min(window.height) / 2 + 2).min(FARTHEST),
                };
                let gaps = Gaps {
                    reach,
                    mixes: !self.has_classes,
                    smoothing: smoothing.unwrap_or(0),
                };
                How::Fill { gaps, only_gaps }
            }
            Change::Add(values) | Change::Multiply(values) => {
                if ![1, bands.len()].contains(&values.len()) {
                    return Err(Error::new(format!(
                        "{} values are given for {} bands",
                        values.len(),
                        bands.len()
                    )));
                }
                if let Some(value) = values.iter().find(|value| !value.is_finite()) {
                    return Err(Error::new(format!(
                        "{value} is not a number to compute with"
                    )));
                }
                amounts = values;
                match edit.change {
                    Change::Add(_) => How::Add,
                    _ => How::Multiply,
                }
            }
            &Change::Smooth { radius } => {
                check_smoothing(radius, self.has_classes)?;
                How::Smooth { radius }
            }
            &Change::SmoothKeepingEdges {
                edges,
                within,
                rounds,
                at_most,
            } => {
                crate::edges::check(edges, within, rounds, at_most, self.has_classes)?;
                let keeping = KeepingEdges {
                    least_cosine: edges.to_radians().cos(),
                    within,
                    rounds,
                    ground: Ground::of(file),
                };
                How::KeepEdges {
                    keeping,
                    metres: Vec::new(),
                    at_most: at_most.unwrap_or(f64::INFINITY),
                }
            }
            &Change::Level(level) => {
                if self.has_classes {
                    return Err(Error::new(
                        "the file holds classes, which have no heights to level",
                    ));
                }
                if edit.spot == Spot::Everywhere {
                    return Err(Error::new(
                        "levelling takes the ground around the chosen pixels, and every pixel is chosen",
                    ));
                }
                How::Level {
                    level,
                    planes: Vec::new(),
                }
            }
            &Change::CopyFrom { meets_edge, .. } => {
                if meets_edge && self.has_classes {
                    return Err(Error::new(
                        "the file holds classes, which have no heights to meet",
                    ));
                }
                if meets_edge && edit.spot == Spot::Everywhere {
                    return Err(Error::new(
                        "meeting the heights takes the pixels around the chosen ones, and every pixel is chosen",
                    ));
                }
                How::Copy {
                    scales: Vec::new(),
                    shifts: Vec::new(),
                }
            }
            Change::Spikes { .. } => {
                if self.has_classes {
                    return Err(Error::new(
                        "the file holds classes, which have no heights to stand out",
                    ));
                }
                if bands.len() != 1 {
                    return Err(Error::new(format!(
                        "spikes are looked for in one band at a time, not in {}: say which",
                        bands.len()
                    )));
                }
                let gaps = Gaps {
                    reach: USUAL_REACH,
                    mixes: true,
                    smoothing: 0,
                };
                How::Fill {
                    gaps,
                    only_gaps: false,
                }
            }
        };
        let description = &self.about().description;
        let mut changed = Vec::new();
        for (index, &band) in bands.iter().enumerate() {
            if Some(band) == file.hiding_band() {
                return Err(Error::new(format!(
                    "band {band} says how opaque pixels are, so it can only be given a value"
                )));
            }
            let numbers = self.pieces.numbers(Layer::Band(band))?;
            let mut highest = numbers.limits().1;
            if let Some(bits) = file.bits(band)? {
                if !numbers.is_whole() {
                    return Err(Error::new(format!(
                        "band {band} holds fractions of {bits} bits, which cannot be changed"
                    )));
                }
                highest = highest.min(f64::from(bits).exp2() - 1.0);
            }
            let said = &description.bands[band - 1];
            changed.push(Band {
                band,
                numbers,
                highest,
                scale: said.scale,
                offset: said.offset,
                amount: amounts[index.min(amounts.len() - 1)],
            });
        }
        if let How::KeepEdges { metres, .. } = &mut how {
            for &band in bands {
                let unit = match description.bands[band - 1].unit.as_str() {
                    "" => file.info().bands[band - 1].unit_of_crs,
                    said => Some(said),
                };
                let length = crate::relief::metres_of(unit)
                    .map_err(|error| Error::new(format!("band {band}: {error}")))?;
                metres.push(length);
            }
        }
        Ok(Some(Retouch {
            how,
            bands: changed,
            nodata: description.nodata,
        }))
    }

    /// Goes over the pixels around the chosen ones: those that are not chosen and touch a chosen one at a side or a corner.
    /// `take` gets each part of the window grown by one that holds some, those pixels in it, and for each band that changes what
    /// it stores in the part, not a number where there is no data or the pixel is hidden.
    fn around_chosen(
        &self,
        reader: &Reader,
        window: Window,
        chosen: Option<&Chosen>,
        retouch: &Retouch,
        take: &mut TakeRing,
    ) -> Result<()> {
        let size = self.pieces.levels[0];
        let is_chosen = |part: Window| match chosen {
            Some(chosen) => chosen.inside(part),
            None => (0..part.width * part.height)
                .map(|index| {
                    let (x, y) = (part.x + index % part.width, part.y + index / part.width);
                    (window.x..window.x + window.width).contains(&x)
                        && (window.y..window.y + window.height).contains(&y)
                })
                .collect(),
        };
        let grown = |part: Window, by: usize| {
            let (x, y) = (part.x.saturating_sub(by), part.y.saturating_sub(by));
            Window {
                x,
                y,
                width: (part.x + part.width + by).min(size.0) - x,
                height: (part.y + part.height + by).min(size.1) - y,
            }
        };
        let mut hiding = Vec::new();
        if let Some(band) = reader.file.hiding_band() {
            hiding.push(Layer::Band(band));
        }
        if self.about().has_mask {
            hiding.push(Layer::Mask);
        }
        let mut bands = vec![Vec::new(); retouch.bands.len()];
        let (mut raw, mut other) = (Vec::new(), Vec::new());
        for step in Retouch::steps(grown(window, 1)) {
            // Whether each pixel of the step has a chosen one beside it, which the step grown by one tells.
            let outer = grown(step, 1);
            let chosen_in = is_chosen(outer);
            let is_ring = |x: usize, y: usize| {
                let at = |x: usize, y: usize| chosen_in[(y - outer.y) * outer.width + x - outer.x];
                if at(x, y) {
                    return false;
                }
                let (left, top) = (
                    x.saturating_sub(1).max(outer.x),
                    y.saturating_sub(1).max(outer.y),
                );
                let (right, bottom) = (
                    (x + 1).min(outer.x + outer.width - 1),
                    (y + 1).min(outer.y + outer.height - 1),
                );
                (top..=bottom).any(|y| (left..=right).any(|x| at(x, y)))
            };
            let ring: Vec<(usize, usize)> = (0..step.width * step.height)
                .map(|index| (step.x + index % step.width, step.y + index / step.width))
                .filter(|&(x, y)| is_ring(x, y))
                .collect();
            if ring.is_empty() {
                continue;
            }
            let mut shown = vec![true; step.width * step.height];
            for &layer in &hiding {
                reader.values(layer, 0, step, &mut raw, &mut other)?;
                for (shown, value) in shown.iter_mut().zip(&other) {
                    *shown &= *value > 0.0;
                }
            }
            for (band, values) in retouch.bands.iter().zip(&mut bands) {
                reader.values(Layer::Band(band.band), 0, step, &mut raw, values)?;
                for (value, &shown) in values.iter_mut().zip(&shown) {
                    if !shown || is_missing(band.numbers, retouch.nodata, *value) {
                        *value = f64::NAN;
                    }
                }
            }
            take(step, &ring, &bands)?;
        }
        Ok(())
    }

    /// For each band that changes, the plane through the ground around the chosen pixels, or the level of its lowest pixel: the
    /// value that each band stores at column `x` and row `y` (their middles at 0.5) is `a + b x + c y`.
    fn ground_around(
        &self,
        reader: &Reader,
        window: Window,
        chosen: Option<&Chosen>,
        retouch: &Retouch,
        level: Level,
    ) -> Result<Vec<[f64; 3]>> {
        // Coordinates from the middle of the window, so that the sums stay small.
        let middle = (
            window.x as f64 + window.width as f64 / 2.0,
            window.y as f64 + window.height as f64 / 2.0,
        );
        // For each band: the count, the sums of x, y, z, xx, xy, yy, xz and yz, and the lowest.
        let mut sums = vec![([0.0; 9], f64::INFINITY); retouch.bands.len()];
        self.around_chosen(reader, window, chosen, retouch, &mut |step, ring, bands| {
            for (values, (sums, lowest)) in bands.iter().zip(&mut sums) {
                for &(x, y) in ring {
                    let z = values[(y - step.y) * step.width + x - step.x];
                    if z.is_nan() {
                        continue;
                    }
                    let (u, v) = (x as f64 + 0.5 - middle.0, y as f64 + 0.5 - middle.1);
                    for (sum, add) in
                        sums.iter_mut()
                            .zip([1.0, u, v, z, u * u, u * v, v * v, u * z, v * z])
                    {
                        *sum += add;
                    }
                    *lowest = lowest.min(z);
                }
            }
            Ok(())
        })?;
        let mut planes = Vec::new();
        for ([n, su, sv, sz, uu, uv, vv, uz, vz], lowest) in sums {
            if n == 0.0 {
                return Err(Error::new("no pixel around the chosen ones has data"));
            }
            let plane = match level {
                Level::Lowest => [lowest, 0.0, 0.0],
                Level::Plane => {
                    // The normal equations of z = a + b u + c v, solved by Cramer's rule.
                    let m = [[n, su, sv], [su, uu, uv], [sv, uv, vv]];
                    let det = |m: [[f64; 3]; 3]| {
                        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
                            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
                            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
                    };
                    let whole = det(m);
                    // Pixels around that lie on one line, or nearly, do not say which way a plane tilts.
                    let spread = (uu - su * su / n).min(vv - sv * sv / n);
                    if !(whole.abs() > 1e-9 * n * n * n.max(1.0) && spread > 1e-6 * n) {
                        return Err(Error::new(
                            "the pixels around lie on one line, so no plane runs through them: level at the lowest of them",
                        ));
                    }
                    let solve = |column: usize| {
                        let mut m = m;
                        for (row, value) in [sz, uz, vz].into_iter().enumerate() {
                            m[row][column] = value;
                        }
                        det(m) / whole
                    };
                    let (a, b, c) = (solve(0), solve(1), solve(2));
                    [a - b * middle.0 - c * middle.1, b, c]
                }
            };
            planes.push(plane);
        }
        Ok(planes)
    }

    /// How the bands of another file are read on the pixels of this one, for those that change, and what turns the unit of each
    /// into that of the band.
    fn copying<'a>(
        &self,
        own: &'a Raster,
        other: &'a Raster,
        retouch: &Retouch,
        asked: &[usize],
    ) -> Result<(crate::convert::Plan<'a>, Vec<f64>)> {
        let changed = &retouch.bands;
        let count = other.info().bands.len();
        let from: Vec<usize> = match asked.len() {
            0 => changed.iter().map(|band| band.band).collect(),
            1 => vec![asked[0]; changed.len()],
            given if given == changed.len() => asked.to_vec(),
            given => {
                return Err(Error::new(format!(
                    "{given} bands of the other file are given for {} bands",
                    changed.len()
                )));
            }
        };
        let mut scales = Vec::new();
        for (band, &from) in changed.iter().zip(&from) {
            if from == 0 || from > count {
                return Err(Error::new(match (asked.is_empty(), count) {
                    (true, 1) => {
                        "the other file has 1 band, so say which of its bands to copy".to_owned()
                    }
                    (true, _) => format!(
                        "the other file has {count} bands, so say which of its bands to copy"
                    ),
                    (false, 1) => format!("the other file has 1 band, and no band {from}"),
                    (false, _) => format!("the other file has {count} bands, and no band {from}"),
                }));
            }
            if other.hiding_band() == Some(from) {
                return Err(Error::new(format!(
                    "band {from} of the other file says how opaque its pixels are, so it holds no values to copy"
                )));
            }
            let theirs = other.number_band(from)?;
            let ours = &self.about().description.bands[band.band - 1].unit;
            scales.push(unit_scale(
                ours,
                theirs.unit.as_deref().unwrap_or_default(),
            )?);
        }
        let mut bands = vec![(own, changed[0].band)];
        bands.extend(from.iter().map(|&band| (other, band)));
        let has_classes = self.has_classes
            || other.seems_classified()
            || (other.info().bands.iter()).any(|band| band.palette.is_some());
        Ok((crate::task::values_together(&bands, has_classes)?, scales))
    }

    /// What is around the chosen pixels, for meeting another file there.
    fn edge_shifts<'a>(
        &'a self,
        reader: &'a Reader,
        window: Window,
        chosen: Option<&'a Chosen>,
        retouch: &'a Retouch,
    ) -> Edge<'a> {
        Edge {
            editing: self,
            reader,
            window,
            chosen,
            retouch,
        }
    }

    /// Returns what changed and what the file then says about itself, too.
    fn retouch_pixels(
        &self,
        retouch: &Retouch,
        reader: Reader,
        window: Window,
        chosen: Option<&Chosen>,
        copied: Option<&crate::compute::Computed>,
        on_progress: OnProgress,
    ) -> Result<(Edited, Changed, About)> {
        let about = self.about().clone();
        let mut hiding = Vec::new();
        if let Some(band) = reader.file.hiding_band() {
            hiding.push((Layer::Band(band), reader.file.opaque()));
        }
        if about.has_mask {
            hiding.push((Layer::Mask, 255.0));
        }
        let (mut pixels, mut counts) = (0, Counts::default());
        let changed = Repaint {
            editing: self,
            about: &about,
            masks_overviews: self.masks_overviews(&reader.file)?,
            rule: Rule::Retouch {
                chosen,
                retouch,
                hiding: &hiding,
                copied,
                pixels: &mut pixels,
                counts: &mut counts,
            },
        }
        .run(reader, window, on_progress)?;
        if pixels == 0 {
            return Err(Error::new("no pixel has its middle inside the outline"));
        }
        if counts.reached == 0 {
            return Err(Error::new(match retouch.how {
                How::Fill { .. } if counts.targets == 0 => "the pixels have no gaps to fill",
                How::Fill { .. } => "no data lies near enough to the pixels to fill them",
                How::Copy { .. } => "the other file has no data where the pixels are",
                _ => "the pixels hold no data",
            }));
        }
        let edited = Edited {
            pixels: match retouch.how {
                How::Fill { .. } => counts.targets,
                _ => pixels,
            },
            is_different: !changed.is_empty(),
            values: Vec::new(),
            marking: None,
            cut_off: counts.cut_off,
            out_of_reach: counts.out_of_reach,
            shifted: match &retouch.how {
                How::Copy { shifts, .. } if shifts.iter().any(|&shift| shift != 0.0) => {
                    shifts.clone()
                }
                _ => Vec::new(),
            },
        };
        Ok((edited, changed, about))
    }

    /// Changes what the file says about itself. With `change_pixels`, those that have the old nodata value get the new one.
    /// Without it, they count as data from now on. Returns whether anything is different.
    pub fn describe(
        &mut self,
        description: Description,
        change_pixels: bool,
        on_progress: OnProgress,
    ) -> Result<bool> {
        self.check_is_same()?;
        let now = self.about().clone();
        description.check(&now.description, &self.pieces.numbers)?;
        if description == now.description {
            return Ok(false);
        }
        let file = self.open()?;
        if description.crs != now.description.crs && control_points(&file) > 0 {
            return Err(Error::new(
                "points on the ground say where it lies, and their coordinate system cannot be changed",
            ));
        }
        let (old, new) = (now.description.nodata, description.nodata);
        let about = About {
            description,
            has_mask: now.has_mask,
        };
        let mut changed = Changed::new();
        if let (true, Some(from), Some(to)) = (change_pixels, old, new)
            && !same_nodata(old, new)
        {
            changed = Repaint {
                editing: self,
                about: &about,
                masks_overviews: self.masks_overviews(&file)?,
                rule: Rule::Replace { from, to },
            }
            .run(
                Reader::new(file, &self.pieces, self.over_file()),
                whole(self.pieces.levels[0]),
                on_progress,
            )?;
        }
        let words = match change_pixels {
            true => "what the file says about itself, and the pixels with the old nodata value",
            false => "what the file says about itself",
        };
        self.add(changed, about, words.to_owned());
        Ok(true)
    }

    /// How many steps of the edits are not undone.
    pub(crate) fn at(&self) -> usize {
        self.at
    }

    /// What the edits since the file was last saved did, in words, the first first.
    pub(crate) fn steps_in_words(&self) -> Vec<String> {
        if self.at < self.saved_at {
            return vec![match self.saved_at - self.at {
                1 => "1 edit undone".to_owned(),
                count => format!("{count} edits undone"),
            }];
        }
        let steps = self.steps[self.saved_at..self.at].iter();
        steps.map(|step| step.words.clone()).collect()
    }

    fn add(&mut self, changed: Changed, about: About, words: String) {
        self.steps.truncate(self.at);
        self.steps.push(Step {
            changed,
            about,
            words,
        });
        self.at += 1;
        self.next += 1;
    }

    pub(crate) fn about(&self) -> &About {
        match self.at {
            0 => &self.first,
            at => &self.steps[at - 1].about,
        }
    }

    /// The pieces that differ from how the file was when editing began.
    pub(crate) fn changed(&self) -> Changed {
        (self.steps[..self.at].iter())
            .flat_map(|step| &step.changed)
            .map(|(place, piece)| (*place, piece.clone()))
            .collect()
    }

    /// The pieces that differ from what the file holds now.
    pub(crate) fn over_file(&self) -> Changed {
        let mut changed = self.changed();
        for (place, held) in &self.in_file.changed {
            if changed.get(place) == Some(held) {
                changed.remove(place);
            } else {
                changed.entry(*place).or_insert_with(|| {
                    let original = self.originals.get(place);
                    original.expect("saving keeps what it replaces").clone()
                });
            }
        }
        changed
    }

    pub(crate) fn open(&self) -> Result<Raster> {
        Raster::open_at(&self.path, self.tie.as_deref())
    }

    /// Fails when another program has changed the file, since the edits were made to what it held before.
    pub(crate) fn check_is_same(&self) -> Result<()> {
        match Stamp::of(&self.path) == self.stamp {
            true => Ok(()),
            false => Err(has_changed()),
        }
    }

    /// Whether another program has changed the file since editing began. Then the edits can neither be saved in it nor as a new
    /// file.
    pub fn has_changed_outside(&self) -> bool {
        self.check_is_same().is_err()
    }

    /// Whether a mask hides pixels of the overviews too, or would if the file got one.
    pub(crate) fn masks_overviews(&self, file: &Raster) -> Result<bool> {
        let overviews = self.pieces.levels.len() - 1;
        if overviews == 0 {
            return Ok(false);
        }
        if file.info().has_mask {
            return with_layer(file, Layer::Mask, 0, |mask| {
                Ok(mask.overview_count()? as usize == overviews)
            });
        }
        // GDAL gives masks only to overviews that are inside the file.
        Ok(file.info().format == "GeoTIFF"
            && self.tie.is_none()
            && !with_suffix(&self.path, ".ovr").exists())
    }

    /// In the order in which they were asked for, which is that of the values.
    pub(crate) fn bands(&self, file: &Raster, asked: &[usize]) -> Result<Vec<usize>> {
        let bands = match asked.is_empty() {
            true => file.colours(),
            false => asked.to_vec(),
        };
        let info = &file.info().bands;
        for (index, &band) in bands.iter().enumerate() {
            if band == 0 || band > info.len() {
                return Err(Error::new(format!("there is no band {band}")));
            }
            if bands[..index].contains(&band) {
                return Err(Error::new(format!("band {band} is named twice")));
            }
            if self.pieces.numbers[band - 1].is_none() {
                return Err(Error::new(format!(
                    "band {band} holds numbers of the kind {}, which cannot be changed",
                    info[band - 1].data_type
                )));
            }
        }
        Ok(bands)
    }

    /// What a band stores for a value, and what that means.
    fn stored(&self, file: &Raster, about: &About, band: usize, wanted: f64) -> Result<(f64, f64)> {
        let numbers = self.pieces.numbers(Layer::Band(band))?;
        let said = &about.description.bands[band - 1];
        let (lowest, mut highest) = numbers.limits();
        if let Some(bits) = file.bits(band)? {
            if !numbers.is_whole() {
                return Err(Error::new(format!(
                    "band {band} holds fractions of {bits} bits, which cannot be changed"
                )));
            }
            highest = highest.min(f64::from(bits).exp2() - 1.0);
        }
        let (nearest, fits) = numbers.nearest((wanted - said.offset) / said.scale);
        if !wanted.is_finite() || !fits || nearest > highest {
            let meant = |value: f64| value * said.scale + said.offset;
            let (one, other) = (meant(lowest), meant(highest));
            return Err(Error::new(format!(
                "band {band} cannot hold {wanted}: its values go from {} to {}",
                one.min(other),
                one.max(other)
            )));
        }
        let nearest = match numbers {
            Numbers::Float32 => f64::from(nearest as f32),
            _ => nearest,
        };
        if is_missing(numbers, about.description.nodata, nearest) {
            return Err(Error::new(format!(
                "{wanted} stands for no data in this file, so a pixel cannot have it as its value"
            )));
        }
        let meant = match (said.scale, said.offset) {
            (1.0, 0.0) if numbers == Numbers::Float32 => shortest(nearest),
            (scale, offset) => nearest * scale + offset,
        };
        Ok((nearest, meant))
    }

    /// A value that no pixel of any band or overview has, to stand for no data. `None` when all are in use.
    fn unused(&self, reader: &Reader, on_progress: OnProgress) -> Result<Option<f64>> {
        /// As many as there are numbers of 16 bits. Each of so few can be looked for.
        const FEW: usize = 65_536;
        let kinds = (1..=self.pieces.numbers.len())
            .map(|band| self.pieces.numbers(Layer::Band(band)))
            .collect::<Result<Vec<_>>>()?;
        if kinds.iter().all(|numbers| !numbers.is_whole()) {
            return Ok(Some(f64::NAN));
        }
        // What all bands can hold.
        let (mut lowest, mut highest) = (f64::NEG_INFINITY, f64::INFINITY);
        for (index, numbers) in kinds.iter().enumerate() {
            let limits = numbers.limits();
            lowest = lowest.max(limits.0);
            highest = highest.min(limits.1);
            if let Some(bits) = reader.file.bits(index + 1)? {
                highest = highest.min(f64::from(bits).exp2() - 1.0);
            }
        }
        // First those that people expect.
        let mut candidates = match lowest < 0.0 {
            true => vec![-9999.0, lowest, highest],
            false => vec![highest, 0.0],
        };
        candidates.retain(|value| (lowest..=highest).contains(value));
        let is_few = highest - lowest < FEW as f64;
        if is_few {
            candidates.extend((0..=(highest - lowest) as usize).map(|step| highest - step as f64));
        }

        let mut is_used = vec![false; FEW];
        let parts = |level: usize| {
            let (width, height) = self.pieces.levels[level];
            Parts::of(width, height, reader.file.info().bands[0].block_size)
        };
        let all: usize = (0..self.pieces.levels.len())
            .map(|level| parts(level).count() * kinds.len())
            .sum();
        let (mut pixels, mut values, mut done) = (Vec::new(), Vec::new(), 0);
        for level in 0..self.pieces.levels.len() {
            for window in parts(level).windows() {
                for band in 1..=kinds.len() {
                    report(on_progress, done, all)?;
                    done += 1;
                    reader.values(Layer::Band(band), level, window, &mut pixels, &mut values)?;
                    if is_few {
                        for value in &values {
                            if (lowest..=highest).contains(value) {
                                is_used[(value - lowest) as usize] = true;
                            }
                        }
                    } else {
                        candidates.retain(|candidate| !values.contains(candidate));
                    }
                }
            }
        }
        if is_few {
            candidates.retain(|value| !is_used[(value - lowest) as usize]);
        }
        Ok(candidates.first().copied())
    }

    /// The pixels that can change, and an outline if not all of them do.
    pub(crate) fn spot(&self, spot: &Spot, file: &Raster) -> Result<(Window, Option<Chosen>)> {
        let size = self.pieces.levels[0];
        let cut = match spot {
            Spot::Everywhere => return Ok((whole(size), None)),
            &Spot::Pixel { column, row } => {
                if column >= size.0 || row >= size.1 {
                    return Err(Error::new("the pixel lies outside the file"));
                }
                let pixel = Window {
                    x: column,
                    y: row,
                    width: 1,
                    height: 1,
                };
                return Ok((pixel, None));
            }
            Spot::Inside(cut) => cut,
            Spot::Marked { file: marks } => return marked(file, &Raster::open(marks)?, &|_| true),
            Spot::Stroke { line, crs, radius } => {
                let is_real = |value: &f64| value.is_finite();
                let points = line.iter().flat_map(|point| [point.0, point.1]);
                if line.is_empty()
                    || !(radius.is_finite() && *radius > 0.0)
                    || !points.clone().all(|value| is_real(&value))
                {
                    return Err(Error::new(
                        "a stroke takes a point or more and a radius above 0",
                    ));
                }
                let own = self.about().description.crs.as_ref();
                let mut line = line.clone();
                if let (Some(from), Some(to)) = (crs, own)
                    && converts(Some(from), Some(to))?
                {
                    let converted = crate::crs::convert_points(from, to, &line)?;
                    line = converted.into_iter().flatten().collect();
                }
                let transform = file.transform().unwrap_or(Affine::UNPLACED.0);
                let to_pixels = Affine(transform).inverse();
                let to_pixels = to_pixels.expect("the pixels have a size");
                let line: Vec<(f64, f64)> = line
                    .into_iter()
                    .map(|point| to_pixels.apply(point))
                    .collect();
                if line.is_empty() {
                    return Err(Error::new("the stroke lies outside the file"));
                }
                let side = |values: &mut dyn Iterator<Item = f64>, end: usize| {
                    let (low, high) = values
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
                            (low.min(value), high.max(value))
                        });
                    let first = (low - radius).floor().clamp(0.0, end as f64) as usize;
                    let last = (high + radius).ceil().clamp(0.0, end as f64) as usize;
                    (first, last)
                };
                let (west, east) = side(&mut line.iter().map(|point| point.0), size.0);
                let (north, south) = side(&mut line.iter().map(|point| point.1), size.1);
                if west >= east || north >= south {
                    return Err(Error::new("the stroke lies outside the file"));
                }
                let window = Window {
                    x: west,
                    y: north,
                    width: east - west,
                    height: south - north,
                };
                let chosen = Chosen::Stroke {
                    line,
                    radius: *radius,
                };
                return Ok((window, Some(chosen)));
            }
        };
        let crs = self.about().description.crs.as_ref();
        let transform = file.transform().unwrap_or(Affine::UNPLACED.0);
        let exactness = crate::convert::pixel_size(transform);
        let outlines = cut.outlines(crs, exactness.0.min(exactness.1) / 10.0)?;
        let window = touched(&outlines, transform, size)
            .map_err(|_| Error::new("the area lies outside the file"))?;
        let is_turned = transform[2] != 0.0 || transform[4] != 0.0;
        let is_window =
            matches!(cut.shape, Shape::Area(_)) && !is_turned && !converts(cut.crs.as_ref(), crs)?;
        let fill = (!is_window).then(|| {
            let to_pixels = Affine(transform).inverse();
            let to_pixels = to_pixels.expect("the pixels have a size");
            Chosen::Outline(Fill::new(&outlines, |corner| to_pixels.apply(corner)))
        });
        Ok((window, fill))
    }
}

/// The pixels of `file` that the first band of `other` marks, read a few rows at a time, and the window around them.
fn marked(
    file: &Raster,
    other: &Raster,
    takes: &dyn Fn(f64) -> bool,
) -> Result<(Window, Option<Chosen>)> {
    let runs = runs_of_marks(file, other, takes)?;
    if runs.is_empty() {
        return Err(Error::new(format!(
            "{} marks none of the pixels",
            name_of(&other.info().path)
        )));
    }
    let west = runs.iter().map(|run| run.1).min().unwrap_or_default();
    let east = runs.iter().map(|run| run.2).max().unwrap_or_default();
    let (north, south) = (runs[0].0, runs[runs.len() - 1].0 + 1);
    let window = Window {
        x: west,
        y: north,
        width: east - west,
        height: south - north,
    };
    Ok((window, Some(Chosen::Runs(runs))))
}

/// A raster that marks pixels, and which of its values other than 0 count.
type Marks<'a> = (&'a Raster, &'a dyn Fn(f64) -> bool);

/// The pixels of a file that another one marks, row by row: from one column up to another.
pub(crate) fn runs_of_marks(
    file: &Raster,
    other: &Raster,
    takes: &dyn Fn(f64) -> bool,
) -> Result<Vec<(usize, usize, usize)>> {
    other.number_band(1)?;
    let plan = crate::task::values_together(&[(file, 1), (other, 1)], true)?;
    let values = plan.computed.as_ref().expect("they are always computed");
    let width = plan.window.width;
    let mut runs = Vec::new();
    let mut y = 0;
    values.rows(
        &mut |_| std::ops::ControlFlow::Continue(()),
        &mut |values, count| {
            let pixels = width * count;
            for row in values[pixels..2 * pixels].chunks_exact(width) {
                let mut start = None;
                for (x, &value) in row.iter().chain([&0.0]).enumerate() {
                    let is_marked = value.is_finite() && value != 0.0 && takes(value);
                    match (is_marked, start) {
                        (true, None) => start = Some(x),
                        (false, Some(first)) => {
                            runs.push((y, first, x));
                            start = None;
                        }
                        _ => {}
                    }
                }
                y += 1;
            }
            Ok(())
        },
    )?;
    Ok(runs)
}

/// What [`Editing::around_chosen`] hands the pixels around the chosen ones to, part by part.
type TakeRing<'a> = dyn FnMut(Window, &[(usize, usize)], &[Vec<f64>]) -> Result<()> + 'a;

/// The pixels around those chosen, to meet the heights of another file there.
struct Edge<'a> {
    editing: &'a Editing,
    reader: &'a Reader<'a>,
    window: Window,
    chosen: Option<&'a Chosen>,
    retouch: &'a Retouch,
}

impl Edge<'_> {
    /// For each band that changes, the median of how much more its pixels around the chosen ones mean than those of the other
    /// file, `copied` after one band of this file, do there, times `scales`.
    fn copied(self, copied: &crate::compute::Computed, scales: &[f64]) -> Result<Vec<f64>> {
        let retouch = self.retouch;
        let mut differences = vec![Vec::new(); retouch.bands.len()];
        let mut theirs = Vec::new();
        let take = &mut |step: Window, ring: &[(usize, usize)], bands: &[Vec<f64>]| {
            copied.values_in(step, &mut theirs)?;
            let count = step.width * step.height;
            let all = retouch.bands.iter().zip(&mut differences).zip(bands);
            for (index, ((band, differences), values)) in all.enumerate() {
                let theirs = &theirs[(index + 1) * count..][..count];
                for &(x, y) in ring {
                    let at = (y - step.y) * step.width + x - step.x;
                    let (own, other) = (values[at], theirs[at]);
                    if own.is_finite() && other.is_finite() {
                        differences.push(own * band.scale + band.offset - other * scales[index]);
                    }
                }
            }
            Ok(())
        };
        (self.editing).around_chosen(self.reader, self.window, self.chosen, retouch, take)?;
        (differences.into_iter())
            .map(|mut differences| match differences.is_empty() {
                true => Err(Error::new(
                    "no pixel around the chosen ones has data in both files, so their heights cannot meet",
                )),
                false => Ok(crate::lineup::median(&mut differences)),
            })
            .collect()
    }
}

/// What turns values in the other unit into this one: 1 when either says none or they are the same.
fn unit_scale(this: &str, other: &str) -> Result<f64> {
    let (this, other) = (this.trim(), other.trim());
    if this.is_empty() || other.is_empty() || this.eq_ignore_ascii_case(other) {
        return Ok(1.0);
    }
    match (crate::relief::metres(this), crate::relief::metres(other)) {
        (Some(this), Some(other)) => Ok(other / this),
        _ => Err(Error::new(format!(
            "its values are in \"{}\" and those of the other file in \"{}\": give them the same unit first",
            crate::error::printable(this),
            crate::error::printable(other)
        ))),
    }
}

/// Whether coordinates change from one system to the other.
fn converts(from: Option<&Crs>, to: Option<&Crs>) -> Result<bool> {
    match (from, to) {
        (Some(from), Some(to)) => Ok(Conversion::between(from, to)?.is_some()),
        _ => Ok(false),
    }
}

fn has_changed() -> Error {
    Error::new("another program has changed the file since it was opened")
}

pub(crate) fn whole((width, height): (usize, usize)) -> Window {
    Window {
        x: 0,
        y: 0,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use std::ops::ControlFlow;

    use super::*;

    #[test]
    fn temporary_files_go_when_nothing_uses_them() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("sample.tif");
        test_files::write(&path, "DEFLATE");
        let mut editing = Editing::new(&Raster::open(&path).unwrap()).unwrap();
        let mut set = |value: f64, column: usize| {
            let edit = Edit {
                spot: Spot::Pixel { column, row: 0 },
                bands: Vec::new(),
                change: Change::Values(vec![value]),
            };
            editing
                .edit(&edit, &mut |_| ControlFlow::Continue(()))
                .unwrap();
            fs::read_dir(editing.folder.path()).unwrap().count()
        };
        assert_eq!([set(1.0, 0), set(2.0, 1)], [1, 2]);
        // An edit in place of one that was taken back gives up what that had kept.
        editing.undo();
        editing.undo();
        let edits = editing.folder.path().to_owned();
        assert_eq!(fs::read_dir(&edits).unwrap().count(), 2);
        let edit = Edit {
            spot: Spot::Everywhere,
            bands: Vec::new(),
            change: Change::Values(vec![3.0]),
        };
        editing
            .edit(&edit, &mut |_| ControlFlow::Continue(()))
            .unwrap();
        assert_eq!(fs::read_dir(&edits).unwrap().count(), 1);

        // A raster that shows the edits can outlive them.
        let view = editing.view().unwrap();
        let shown = Raster::open_edited(&view).unwrap();
        drop(editing);
        let pixel = Window {
            x: 5,
            y: 5,
            width: 1,
            height: 1,
        };
        assert_eq!(shown.read(1, pixel, 1, 1).unwrap(), [3.0]);
        drop(shown);
        drop(view);
        assert!(!edits.exists());
    }
}
