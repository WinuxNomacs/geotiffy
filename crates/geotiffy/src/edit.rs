use std::error::Error;
use std::path::PathBuf;
use std::str::FromStr;

use clap::{Args, ValueEnum};
use geotiffy_core::{
    Area, Change, Crs, Cut, Description, Edit, Edited, Editing, Level, NewMarking, Saving, Shape,
    Spot,
};

use crate::convert::{Numeric, epsg, polygons, refuse_loose, wrong};
use crate::edit_features::{self, ColumnEdits};
use crate::output::{note, print};
use crate::progress::Progress;
use crate::sources;

#[derive(Args)]
pub struct Arguments {
    /// The file to edit: a raster, or a file of points, lines or polygons. It is only read, unless --in-place is given
    source: PathBuf,
    /// The file to write: ending in .tif or .tiff, or as another kind of file that convert writes, for a raster, or in .gpkg, .geojson or .shp for features
    #[arg(required_unless_present = "in_place")]
    result: Option<PathBuf>,
    #[command(flatten)]
    pixels: Pixels,
    #[command(flatten)]
    description: Changes,
    #[command(flatten)]
    columns: ColumnEdits,
    /// Replace the result if it exists
    #[arg(long, conflicts_with = "in_place")]
    overwrite: bool,
    /// Record in the file how it was made: the edit, the date and the names of the files read, without their
    /// folders. `info` shows it
    #[arg(long)]
    record: bool,
    /// Replace the file itself. That happens in one step, once the new one is complete and checked
    #[arg(long, conflicts_with = "result")]
    in_place: bool,
    /// Keep the old file beside the new one, as name.old.tif
    #[arg(long, requires = "in_place", conflicts_with = "result")]
    keep_old: bool,
}

/// How far around edges are kept, in pixels, and in how many rounds.
const USUAL_KEEPING_EDGES: usize = 5;

#[derive(Args)]
struct Pixels {
    /// What the pixels get, with the scale and offset of the band counted in: one value for all bands, or one for each
    #[arg(
        long,
        value_name = "VALUE",
        value_delimiter = ',',
        allow_hyphen_values = true,
        group = "change"
    )]
    value: Vec<f64>,
    /// The pixels lose their data
    #[arg(long, group = "change")]
    no_data: bool,
    /// The pixels get values from the data around them, the nearer counting more. Classes get the nearest value
    #[arg(long, group = "change")]
    fill: bool,
    /// How far from the pixels that data may lie, from 1 to 1000 pixels. By default far enough to reach their middle, or 100 with
    /// --only-gaps
    #[arg(long, value_name = "PIXELS", requires = "fill")]
    distance: Option<usize>,
    /// Fill only the pixels without data. With --everywhere it is always so
    #[arg(long, requires = "fill")]
    only_gaps: bool,
    /// Added to what the pixels mean: one value for all bands, or one for each. Values that the file cannot hold are cut off
    #[arg(
        long,
        value_name = "VALUE",
        value_delimiter = ',',
        allow_hyphen_values = true,
        group = "change"
    )]
    add: Vec<f64>,
    /// What the pixels mean is multiplied by this, as with --add
    #[arg(
        long,
        value_name = "FACTOR",
        value_delimiter = ',',
        allow_hyphen_values = true,
        group = "change"
    )]
    multiply: Vec<f64>,
    /// Each pixel gets the mean of those with data at most this many pixels away, from 1 to 50, the nearer counting more. With
    /// --fill, only the filled pixels do, after they are filled
    #[arg(
        long,
        value_name = "PIXELS",
        conflicts_with_all = ["value", "no_data", "add", "multiply", "level", "copy_from", "spikes", "smooth_keeping_edges"]
    )]
    smooth: Option<usize>,
    /// The pixels get heights from the ground around them: from the pixels with data beside them that are not chosen. For a
    /// building on a slope. Pixels without data stay so
    #[arg(long, value_enum, value_name = "HOW", group = "change")]
    level: Option<Levelling>,
    /// The pixels get the values of another raster file where they lie, converted to their unit when both say theirs. Pixels that
    /// it has no data for stay as they were
    #[arg(long, value_name = "FILE", group = "change")]
    copy_from: Option<PathBuf>,
    /// The bands of that file to copy: one for all, or one for each band that changes. By default those of the same numbers
    #[arg(
        long,
        value_name = "1,2,3",
        value_delimiter = ',',
        requires = "copy_from"
    )]
    copy_bands: Vec<usize>,
    /// Add to the copied values the median of how much higher the pixels around the chosen ones are than the other file there,
    /// so that a patch from another survey meets the heights at its edge
    #[arg(long, requires = "copy_from")]
    meet_edge: bool,
    /// Fill from the data around the pixels that lie more than this above or below the median of those within
    /// --spikes-within, in the unit of the band: birds, a crane or noise in a surface. In one band
    #[arg(
        long,
        value_name = "HEIGHT",
        group = "change",
        requires = "spikes_within"
    )]
    spikes: Option<f64>,
    /// How far around each pixel the median is taken, in metres on the ground: wider than the spikes, and narrower than what is
    /// to stay, since a building narrower than that stands out too
    #[arg(long, value_name = "METRES", requires = "spikes")]
    spikes_within: Option<f64>,
    /// Smooth the pixels, keeping the edges sharper than this angle, such as those of roofs, walls and kerbs: the way the surface
    /// faces is smoothed where it turns by less, and the heights follow it. From more than 0 to 90 degrees
    #[arg(long, value_name = "DEGREES", group = "change")]
    smooth_keeping_edges: Option<f64>,
    /// How far around the way the surface faces is smoothed, from 1 to 10 pixels
    #[arg(
        long,
        value_name = "PIXELS",
        default_value_t = USUAL_KEEPING_EDGES,
        requires = "smooth_keeping_edges"
    )]
    keeping_edges_within: usize,
    /// In how many rounds the heights follow it, from 1 to 100: the more, the smoother
    #[arg(
        long,
        value_name = "COUNT",
        default_value_t = USUAL_KEEPING_EDGES,
        requires = "smooth_keeping_edges"
    )]
    keeping_edges_rounds: usize,
    /// The most that a height may change, in the unit of the band. By default as much as it takes
    #[arg(long, value_name = "HEIGHT", requires = "smooth_keeping_edges")]
    keeping_edges_at_most: Option<f64>,
    /// Change the pixels whose middle lies inside the polygons of this file: GeoJSON, a Shapefile, a GeoPackage, KML or KMZ
    #[arg(long, value_name = "FILE", group = "place")]
    polygons: Option<PathBuf>,
    /// The layer of that file whose polygons are used, when it holds several, such as a GeoPackage
    #[arg(long, value_name = "NAME", requires = "polygons")]
    polygons_layer: Option<String>,
    /// Change the pixels that touch this area: west, south, east and north, in the coordinate system of the file
    #[arg(
        long,
        value_name = "W,S,E,N",
        allow_hyphen_values = true,
        group = "place"
    )]
    area: Option<Numeric<4>>,
    /// The EPSG code of the coordinate system that the area is given in, if it is another than that of the file
    #[arg(
        long,
        value_name = "EPSG",
        value_parser = epsg,
        requires = "area",
        conflicts_with_all = ["polygons", "pixel", "everywhere", "marked_by"]
    )]
    area_crs: Option<u32>,
    /// Change the pixels that the first band of this raster file marks, with data other than 0 where they lie, such as the
    /// result of not-ground
    #[arg(long, value_name = "FILE", group = "place")]
    marked_by: Option<PathBuf>,
    /// Change one pixel, counted from 0 from the top left corner
    #[arg(long, value_name = "COLUMN,ROW", value_parser = pixel, group = "place")]
    pixel: Option<(usize, usize)>,
    /// Change all pixels
    #[arg(long, group = "place")]
    everywhere: bool,
    /// The bands to change, counted from 1. By default all but the one that says how opaque pixels are
    #[arg(long, value_name = "1,2,3", value_delimiter = ',')]
    bands: Vec<usize>,
}

/// What the file says about itself.
#[derive(Args)]
struct Changes {
    /// Say that the coordinates are in another system, when the file names a wrong one or none. The pixels stay: `convert
    /// --crs` converts them
    #[arg(long, value_name = "EPSG", value_parser = epsg)]
    assign_crs: Option<u32>,
    /// The value that marks pixels without data, or none
    #[arg(long, value_name = "VALUE|none", allow_hyphen_values = true)]
    nodata: Option<Nodata>,
    /// Pixels that have the old nodata value get the new one. Otherwise they count as data from now on
    #[arg(long, requires = "nodata")]
    replace_nodata: bool,
    /// What to multiply stored values by to get what they mean. 2=0.1 is for band 2 alone
    #[arg(long, value_name = "[BAND=]SCALE", allow_hyphen_values = true)]
    scale: Vec<ForBand<f64>>,
    /// What to add to stored values after that
    #[arg(long, value_name = "[BAND=]OFFSET", allow_hyphen_values = true)]
    offset: Vec<ForBand<f64>>,
    /// The unit of the values, such as m
    #[arg(long, value_name = "[BAND=]UNIT")]
    unit: Vec<ForBand<String>>,
    /// The name of a band, such as 1=red
    #[arg(long, value_name = "BAND=NAME")]
    name: Vec<ForBand<String>>,
    /// An entry in the metadata. An empty text takes it away
    #[arg(long, value_name = "NAME=TEXT", value_parser = entry)]
    metadata: Vec<(String, String)>,
}

#[derive(Clone, Copy)]
struct Nodata(Option<f64>);

impl FromStr for Nodata {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text.eq_ignore_ascii_case("none") {
            true => Ok(Nodata(None)),
            false => (text.parse().map(|value| Nodata(Some(value))))
                .map_err(|_| "it takes a number, nan or none".to_owned()),
        }
    }
}

/// A value for one band, or for all.
#[derive(Clone)]
struct ForBand<T> {
    band: Option<usize>,
    value: T,
}

impl<T: FromStr> FromStr for ForBand<T> {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let numbered = text
            .split_once('=')
            .and_then(|(band, value)| Some((band.trim().parse().ok()?, value)));
        let (band, value) = match numbered {
            Some((band, value)) => (Some(band), value),
            None => (None, text),
        };
        let value = value
            .parse()
            .map_err(|_| format!("\"{value}\" is not a number"))?;
        Ok(ForBand { band, value })
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Levelling {
    /// To the plane closest to the pixels around, by least squares
    Plane,
    /// Level, at the lowest of them
    Lowest,
}

fn pixel(text: &str) -> Result<(usize, usize), String> {
    (text.split_once(','))
        .and_then(|(column, row)| Some((column.trim().parse().ok()?, row.trim().parse().ok()?)))
        .ok_or_else(|| "it takes a column and a row, such as 120,45".to_owned())
}

fn entry(text: &str) -> Result<(String, String), String> {
    (text.split_once('='))
        .map(|(name, text)| (name.to_owned(), text.to_owned()))
        .ok_or_else(|| "it takes a name and a text, such as pilot=Kim".to_owned())
}

impl Pixels {
    /// Whether any option about pixels is given. The others need one of these, so they count with it.
    fn are_given(&self) -> bool {
        !self.value.is_empty()
            || self.no_data
            || self.fill
            || !self.add.is_empty()
            || !self.multiply.is_empty()
            || self.smooth.is_some()
            || self.level.is_some()
            || self.copy_from.is_some()
            || self.spikes.is_some()
            || self.smooth_keeping_edges.is_some()
            || self.polygons.is_some()
            || self.area.is_some()
            || self.marked_by.is_some()
            || self.pixel.is_some()
            || self.everywhere
            || !self.bands.is_empty()
    }

    /// Refuses what goes with a change that is not the one given. Every pixel would change with `--only-gaps` otherwise.
    fn refuse_loose(&self) {
        let keeps_edges = self.smooth_keeping_edges.is_some();
        refuse_loose(&[
            (self.distance.is_some(), "--distance", self.fill, "--fill"),
            (self.only_gaps, "--only-gaps", self.fill, "--fill"),
            (
                !self.copy_bands.is_empty(),
                "--copy-bands",
                self.copy_from.is_some(),
                "--copy-from",
            ),
            (
                self.meet_edge,
                "--meet-edge",
                self.copy_from.is_some(),
                "--copy-from",
            ),
            (
                self.spikes_within.is_some(),
                "--spikes-within",
                self.spikes.is_some(),
                "--spikes",
            ),
            (
                self.keeping_edges_within != USUAL_KEEPING_EDGES,
                "--keeping-edges-within",
                keeps_edges,
                "--smooth-keeping-edges",
            ),
            (
                self.keeping_edges_rounds != USUAL_KEEPING_EDGES,
                "--keeping-edges-rounds",
                keeps_edges,
                "--smooth-keeping-edges",
            ),
            (
                self.keeping_edges_at_most.is_some(),
                "--keeping-edges-at-most",
                keeps_edges,
                "--smooth-keeping-edges",
            ),
            (
                self.polygons_layer.is_some(),
                "--polygons-layer",
                self.polygons.is_some(),
                "--polygons",
            ),
        ]);
    }

    fn edit(&self) -> Result<Option<Edit>, Box<dyn Error>> {
        self.refuse_loose();
        let change = if !self.value.is_empty() {
            Some(Change::Values(self.value.clone()))
        } else if self.no_data {
            Some(Change::NoData)
        } else if self.fill {
            Some(Change::Fill {
                distance: self.distance,
                only_gaps: self.only_gaps,
                smoothing: self.smooth,
            })
        } else if !self.add.is_empty() {
            Some(Change::Add(self.add.clone()))
        } else if !self.multiply.is_empty() {
            Some(Change::Multiply(self.multiply.clone()))
        } else if let Some(file) = &self.copy_from {
            Some(Change::CopyFrom {
                file: file.clone(),
                bands: self.copy_bands.clone(),
                meets_edge: self.meet_edge,
            })
        } else if let (Some(by), Some(within)) = (self.spikes, self.spikes_within) {
            Some(Change::Spikes { within, by })
        } else if let Some(edges) = self.smooth_keeping_edges {
            Some(Change::SmoothKeepingEdges {
                edges,
                within: self.keeping_edges_within,
                rounds: self.keeping_edges_rounds,
                at_most: self.keeping_edges_at_most,
            })
        } else if let Some(level) = self.level {
            Some(Change::Level(match level {
                Levelling::Plane => Level::Plane,
                Levelling::Lowest => Level::Lowest,
            }))
        } else {
            (self.smooth).map(|radius| Change::Smooth { radius })
        };
        let spot = if let Some(file) = &self.polygons {
            let outlines = polygons(file, self.polygons_layer.as_deref(), None)?;
            Some(Spot::Inside(Cut::from(outlines)))
        } else if let Some(Numeric([west, south, east, north])) = self.area {
            Some(Spot::Inside(Cut {
                shape: Shape::Area(Area {
                    west,
                    south,
                    east,
                    north,
                }),
                crs: self.area_crs.map(Crs::from_epsg).transpose()?,
            }))
        } else if let Some((column, row)) = self.pixel {
            Some(Spot::Pixel { column, row })
        } else if let Some(file) = &self.marked_by {
            Some(Spot::Marked { file: file.clone() })
        } else {
            self.everywhere.then_some(Spot::Everywhere)
        };
        match (spot, change) {
            (Some(spot), Some(change)) => Ok(Some(Edit {
                spot,
                bands: self.bands.clone(),
                change,
            })),
            (None, None) if self.bands.is_empty() => Ok(None),
            (None, _) => {
                wrong("say which pixels: --polygons, --area, --pixel, --marked-by or --everywhere")
            }
            (_, None) => wrong(
                "say what the pixels get: --value, --no-data, --fill, --add, --multiply, --smooth, --smooth-keeping-edges, --level, --copy-from or --spikes",
            ),
        }
    }
}

impl Changes {
    fn are_none(&self) -> bool {
        self.assign_crs.is_none()
            && self.nodata.is_none()
            && self.scale.is_empty()
            && self.offset.is_empty()
            && self.unit.is_empty()
            && self.name.is_empty()
            && self.metadata.is_empty()
    }

    fn apply(&self, to: &mut Description) -> Result<(), Box<dyn Error>> {
        if let Some(code) = self.assign_crs {
            to.crs = Some(Crs::from_epsg(code)?);
        }
        if let Some(Nodata(nodata)) = self.nodata {
            to.nodata = nodata;
        }
        let bands = &mut to.bands;
        for_bands(&self.scale, bands, |band, scale| band.scale = *scale)?;
        for_bands(&self.offset, bands, |band, offset| band.offset = *offset)?;
        for_bands(&self.unit, bands, |band, unit| band.unit.clone_from(unit))?;
        if bands.len() > 1 && self.name.iter().any(|name| name.band.is_none()) {
            wrong("--name needs the number of the band, such as 1=red");
        }
        for_bands(&self.name, bands, |band, name| band.name.clone_from(name))?;
        for (name, text) in &self.metadata {
            to.set_metadata(name, Some(text.as_str()).filter(|text| !text.is_empty()))?;
        }
        Ok(())
    }
}

fn for_bands<T, B>(
    values: &[ForBand<T>],
    bands: &mut [B],
    change: impl Fn(&mut B, &T),
) -> Result<(), Box<dyn Error>> {
    for ForBand { band, value } in values {
        match band {
            None => bands.iter_mut().for_each(|band| change(band, value)),
            Some(number) => {
                let band = number.checked_sub(1).and_then(|index| bands.get_mut(index));
                change(
                    band.ok_or_else(|| format!("there is no band {number}"))?,
                    value,
                );
            }
        }
    }
    Ok(())
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    if arguments.columns.are_given() {
        if arguments.pixels.are_given()
            || !arguments.description.are_none()
            || arguments.record
            || arguments.keep_old
        {
            wrong(
                "--set, --move, --remove-where, --add-column, --remove-column and --rename edit features, and the other changes rasters: give one or the other",
            );
        }
        let result = arguments.result.as_deref();
        return edit_features::run(
            &arguments.source,
            result,
            arguments.overwrite,
            &arguments.columns,
        );
    }
    if arguments.columns.say_how_to_read() {
        wrong(
            "--layer, --columns, --separator and --decimal are for features, and go with a change to them such as --set",
        );
    }
    let edit = arguments.pixels.edit()?;
    if edit.is_none() && arguments.description.are_none() {
        wrong("say what to change, such as --value 0 --polygons area.geojson, or --nodata -9999");
    }
    let changes = &arguments.description;
    if changes.replace_nodata && matches!(changes.nodata, Some(Nodata(None))) {
        wrong("--replace-nodata needs a new value, and --nodata none gives it none");
    }
    // It is closed here, since an open file cannot be replaced on Windows.
    let mut editing = Editing::new(&sources::open(&arguments.source)?)?;
    let saving = editing.saving()?;
    if arguments.in_place && !saving.can_replace {
        return Err(format!(
            "{} is not a GeoTIFF file, so the edits need a new one: give its name in place of --in-place",
            arguments.source.display()
        )
        .into());
    }

    let mut progress = Progress::new("Editing");
    // Before the pixels, so that a value has its new meaning, and no data the new mark.
    let mut description = editing.description().clone();
    arguments.description.apply(&mut description)?;
    let replace = arguments.description.replace_nodata;
    editing.describe(description, replace, &mut |done| progress.update(done))?;
    let edited = match &edit {
        Some(edit) => Some(editing.edit(edit, &mut |done| progress.update(done))?),
        None => None,
    };
    drop(progress);

    if let Some(result) = &arguments.result {
        let mut progress = Progress::new("Saving");
        editing.save_as(result, arguments.overwrite, arguments.record, &mut |done| {
            progress.update(done)
        })?;
        drop(progress);
        tell_losses(&saving, edit.is_some(), "the new file");
    } else if editing.has_unsaved() {
        let mut progress = Progress::new("Saving");
        let copy = editing.prepare_save(arguments.record, &mut |done| progress.update(done))?;
        drop(progress);
        let old = editing.finish_save(copy, arguments.keep_old)?;
        tell_losses(&saving, edit.is_some(), "the file");
        if let Some(old) = old {
            print(&format!("the old file is {}\n", old.display()))?;
        }
    } else {
        print("the file says and holds all that already, so it stays as it is\n")?;
    }
    match (edit, edited) {
        (Some(edit), Some(edited)) => print(&about(&edit.change, &edited)),
        _ => Ok(()),
    }
}

/// What the file that was written has no longer, unlike the one it comes from.
fn tell_losses(saving: &Saving, has_new_pixels: bool, file: &str) {
    if saving.is_lossy && has_new_pixels {
        note(format_args!(
            "{file} is stored as JPEG or WebP, so a little detail is lost where pixels changed"
        ));
    }
    if saving.loses_layout {
        note(format_args!(
            "{file} is not cloud-optimized any more: `convert --layout cog` makes it so"
        ));
    }
}

fn about(change: &Change, edited: &Edited) -> String {
    let count = match edited.pixels {
        1 => "1 pixel".to_owned(),
        count => format!("{count} pixels"),
    };
    let list = |values: &[f64]| {
        // One for each band, unless all are the same.
        let are_same = values.windows(2).all(|pair| pair[0] == pair[1]);
        let values = if are_same { &values[..1] } else { values };
        let values: Vec<String> = values.iter().map(f64::to_string).collect();
        values.join(", ")
    };
    let mut text = match change {
        Change::Values(_) => format!("{count} set to {}\n", list(&edited.values)),
        Change::NoData => format!("{count} without data\n"),
        Change::Fill { .. } => match edited.pixels - edited.out_of_reach {
            1 => "1 pixel filled\n".to_owned(),
            count => format!("{count} pixels filled\n"),
        },
        Change::Add(values) => format!("{count} with {} added\n", list(values)),
        Change::Multiply(values) => format!("{count} multiplied by {}\n", list(values)),
        Change::Smooth { .. } | Change::SmoothKeepingEdges { .. } => format!("{count} smoothed\n"),
        Change::Level(_) => format!("{count} levelled\n"),
        Change::CopyFrom { .. } => match edited.pixels - edited.out_of_reach {
            1 => "1 pixel copied\n".to_owned(),
            count => format!("{count} pixels copied\n"),
        },
        Change::Spikes { .. } => match edited.pixels - edited.out_of_reach {
            1 => "1 spike filled\n".to_owned(),
            count => format!("{count} spikes filled\n"),
        },
    };
    if edited.out_of_reach > 0 {
        let why = match change {
            Change::CopyFrom { .. } => "have no data in the other file",
            _ => "had no data near enough",
        };
        text += &format!("{} {why}, and stay as they were\n", edited.out_of_reach);
    }
    for shift in &edited.shifted {
        let how = if *shift < 0.0 { "lowered" } else { "raised" };
        let by = geotiffy_core::number_text(shift.abs());
        text += &format!("{how} by {by} to meet the heights at the edge\n");
    }
    if edited.cut_off > 0 {
        text += &format!(
            "{} values did not fit in the file and were cut off at its limits\n",
            edited.cut_off
        );
    }
    match edited.marking {
        Some(NewMarking::Nodata(value)) => {
            text += &format!("the nodata value is {value} from now on, which no pixel had\n");
        }
        Some(NewMarking::Mask) => text += "a mask says from now on which pixels have no data\n",
        None => (),
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_for_one_band_when_a_number_stands_before_it() {
        let parse = |text: &str| {
            let parsed = text.parse::<ForBand<String>>().unwrap();
            (parsed.band, parsed.value)
        };
        assert_eq!(parse("2=red"), (Some(2), "red".into()));
        assert_eq!(parse("m"), (None, "m".into()));
        assert_eq!(parse("a=b"), (None, "a=b".into()));
        assert_eq!(parse("1=a=b"), (Some(1), "a=b".into()));
        assert!("2=x".parse::<ForBand<f64>>().is_err());
        assert!("NaN".parse::<Nodata>().unwrap().0.unwrap().is_nan());
        assert!("None".parse::<Nodata>().unwrap().0.is_none());
        assert!("no".parse::<Nodata>().is_err());
    }
}
