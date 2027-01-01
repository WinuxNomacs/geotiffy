use std::error::Error;
use std::fmt::Write as _;
use std::path::Path;

use geotiffy_core::{
    Contents, Crs, DecimalMark, Description, Features, Holds, MadeBy, PointTable, Raster,
    Separator, TableLayout, TiledRaster, VectorInfo,
};
use serde_json::{Map, Value, json};

use crate::output::{self, number};
use crate::progress::Progress;
use crate::table::HowToRead;

pub fn run(
    file: &Path,
    json: bool,
    table: &HowToRead,
    layer: Option<&str>,
) -> Result<(), Box<dyn Error>> {
    if layer.is_some() && !Features::is_named_so(file) {
        return Err(format!(
            "--layer is for files that hold layers, as a GeoPackage, KML or GPX file does, and {} is none",
            file.display()
        )
        .into());
    }
    if PointTable::is_named_so(file) {
        let (features, layout) = table.read(file)?;
        let info = features.info();
        return match json {
            true => output::print_json(&vector_as_json(info, Some(&layout))),
            false => output::print(&describe_vector(info, Some(&layout))),
        };
    }
    table.refuse_for(file)?;
    let mut is_raster = false;
    if Features::is_named_so(file) && Features::can_hold_several(file) {
        let contents = Contents::of(file)?;
        if layer.is_none() {
            return match json {
                true => output::print_json(&layers_as_json(file, &contents)),
                false => output::print(&describe_layers(file, &contents)),
            };
        }
        is_raster = Contents::names_raster(file, layer)?;
    }
    if Features::is_named_so(file) && !is_raster {
        let features = {
            let mut progress = Progress::new("Reading");
            Features::open_layer(file, layer, &mut |done| progress.update(done))?
        };
        return match json {
            true => output::print_json(&vector_as_json(features.info(), None)),
            false => output::print(&describe_vector(features.info(), None)),
        };
    }
    let raster = Raster::open_layer(file, layer)?;
    if json {
        output::print_json(&as_json(&raster, &raster.description()?))
    } else {
        output::print(&describe(&raster))
    }
}

/// The names are documented in docs/command-line.md: scripts depend on them.
fn as_json(raster: &Raster, description: &Description) -> Value {
    let info = raster.info();
    let metadata: Map<String, Value> = (description.metadata.iter())
        .map(|(name, text)| (name.clone(), text.as_str().into()))
        .collect();
    let accuracy = info.accuracy_of_centre();
    let bands: Vec<Value> = info
        .bands
        .iter()
        .enumerate()
        .map(|(index, band)| {
            json!({
                "type": band.data_type,
                "name": band.name,
                "role": band.role,
                "wavelength": band.wavelength,
                "unit": band.unit,
                "scale": number(band.conversion.0),
                "offset": number(band.conversion.1),
                "nodata": band.nodata.map(number),
                "block_width": band.block_size.0,
                "block_height": band.block_size.1,
                "overviews": band.overviews,
                "opacity": info.opacity_band == Some(index + 1),
            })
        })
        .collect();
    json!({
        "file": info.path.display().to_string(),
        "format": info.format,
        "layer": info.layer,
        "file_size": info.file_size,
        "width": info.width,
        "height": info.height,
        "compression": info.compression,
        "crs": crs_as_json(info.crs.as_ref()),
        "placement": info.placement.map(|place| json!({
            "west": number(place.west),
            "south": number(place.south),
            "east": number(place.east),
            "north": number(place.north),
            "pixel_width": number(place.pixel_width),
            "pixel_height": number(place.pixel_height),
            "centre": place.centre.map(|(longitude, latitude)| json!({
                "longitude": number(longitude),
                "latitude": number(latitude),
                "accuracy": accuracy.as_ref().and_then(|accuracy| accuracy.metres),
                "missing_grid": (accuracy.as_ref())
                    .and_then(|accuracy| accuracy.missing.as_ref())
                    .map(|grid| json!({ "name": grid.name, "accuracy": grid.metres })),
            })),
        })),
        "bands": bands,
        "mask": info.has_mask,
        "metadata": metadata,
        "made_by": raster.made_by(),
        "tiles": raster.tiled().map(tiles_as_json),
    })
}

fn tiles_as_json(tiles: &TiledRaster) -> Value {
    let left_out = tiles.left_out().iter().map(
        |left_out| json!({ "file": name_in(tiles, &left_out.path), "reason": left_out.reason }),
    );
    json!({
        "files": tiles.tiles().iter().map(|tile| name_in(tiles, tile)).collect::<Vec<_>>(),
        "left_out": left_out.collect::<Vec<_>>(),
    })
}

/// Without the folder that all of them lie in.
fn name_in(tiles: &TiledRaster, file: &Path) -> String {
    let name = file.strip_prefix(tiles.folder()).unwrap_or(file);
    name.display().to_string()
}

fn crs_as_json(crs: Option<&Crs>) -> Value {
    crs.map_or(
        Value::Null,
        |crs| json!({ "name": crs.name, "epsg": crs.epsg }),
    )
}

fn crs_text(crs: Option<&Crs>) -> String {
    match crs {
        Some(crs) => crs.text(true),
        None => "none".into(),
    }
}

/// Text from a file, safe for a terminal.
pub fn shown(text: &str) -> String {
    let safe = |c: char| if c.is_control() { ' ' } else { c };
    text.chars().map(safe).collect()
}

fn size_of(file: &Path) -> u64 {
    std::fs::metadata(file).map_or(0, |about| about.len())
}

/// The names are documented in docs/command-line.md.
fn layers_as_json(file: &Path, contents: &Contents) -> Value {
    let rasters = contents.rasters.iter().map(|raster| {
        json!({
            "name": raster.name,
            "width": raster.size.map(|size| size.0),
            "height": raster.size.map(|size| size.1),
            "bands": raster.bands,
            "crs": crs_as_json(raster.crs.as_ref()),
        })
    });
    let layers = contents.layers.iter().map(|layer| {
        json!({
            "name": layer.name,
            "shapes": layer.shapes,
            "features": layer.features,
            "crs": crs_as_json(layer.crs.as_ref()),
        })
    });
    json!({
        "file": std::path::absolute(file).unwrap_or(file.into()).display().to_string(),
        "format": contents.format,
        "file_size": size_of(file),
        "layers": layers.collect::<Vec<_>>(),
        "rasters": rasters.collect::<Vec<_>>(),
    })
}

fn describe_layers(file: &Path, contents: &Contents) -> String {
    let layers = &contents.layers;
    let mut text = String::new();
    let mut line = |label: &str, value: String| {
        writeln!(text, "{label:<14}{value}").expect("a String takes any text")
    };
    let whole = std::path::absolute(file).unwrap_or(file.into());
    line("File", whole.display().to_string());
    line("Kind", contents.format.into());
    line("Size", format!("{} bytes", size_of(file)));
    line("Layers", layers.len().to_string());
    for (index, layer) in layers.iter().enumerate() {
        let count = match layer.features {
            Some(1) => "1 feature, ".to_owned(),
            Some(count) => format!("{count} features, "),
            None => String::new(),
        };
        let crs = match &layer.crs {
            Some(_) => crs_text(layer.crs.as_ref()),
            None => "no CRS".into(),
        };
        line(
            &format!("Layer {}", index + 1),
            format!("{}: {}, {count}{crs}", shown(&layer.name), layer.shapes),
        );
    }
    if !contents.rasters.is_empty() {
        line("Rasters", contents.rasters.len().to_string());
    }
    for (index, raster) in contents.rasters.iter().enumerate() {
        let crs = match &raster.crs {
            Some(_) => crs_text(raster.crs.as_ref()),
            None => "no CRS".into(),
        };
        let size = match (raster.size, raster.bands) {
            (Some((width, height)), 1) => format!("{width} x {height} pixels, 1 band, "),
            (Some((width, height)), bands) => format!("{width} x {height} pixels, {bands} bands, "),
            (None, _) => "cannot be opened, ".into(),
        };
        line(
            &format!("Raster {}", index + 1),
            format!("{}: {size}{crs}", shown(&raster.name)),
        );
    }
    line("", "--layer with a name describes one of them".into());
    text
}

/// The names are documented in docs/command-line.md, as those for rasters.
fn vector_as_json(info: &VectorInfo, table: Option<&TableLayout>) -> Value {
    let columns = info.columns.iter().map(|column| {
        json!({
            "name": column.name,
            "type": match column.holds {
                Holds::Text => "text",
                Holds::Whole => "whole number",
                Holds::Number => "number",
            },
        })
    });
    json!({
        "file": info.path.display().to_string(),
        "format": info.format,
        "layer": info.layer,
        "file_size": info.file_size,
        "crs": crs_as_json(info.crs.as_ref()),
        "extent": info.extent.map(|extent| json!({
            "west": number(extent.west),
            "south": number(extent.south),
            "east": number(extent.east),
            "north": number(extent.north),
        })),
        "features": info.features,
        "points": info.points,
        "lines": info.lines,
        "polygons": info.polygons,
        "without_place": info.without_place,
        "left_out": info.left_out,
        "first_left_out": info.first_left_out,
        "links": info.links,
        "styled": info.styled,
        "table": table.map(|table| json!({
            "separator": match table.separator {
                Separator::Comma => "comma",
                Separator::Semicolon => "semicolon",
                Separator::Tab => "tab",
                Separator::Spaces => "spaces",
            },
            "decimal": match table.decimal {
                DecimalMark::Point => "point",
                DecimalMark::Comma => "comma",
            },
            "header": table.has_header,
            "east": table.east + 1,
            "north": table.north + 1,
            "height": table.height.map(|it| it + 1),
        })),
        "corners": info.corners,
        "heights": info.heights.map(|(lowest, highest)| json!({
            "lowest": number(lowest),
            "highest": number(highest),
        })),
        "columns": columns.collect::<Vec<_>>(),
    })
}

fn describe_vector(info: &VectorInfo, table: Option<&TableLayout>) -> String {
    let mut text = String::new();
    let mut line = |label: &str, value: String| {
        writeln!(text, "{label:<14}{value}").expect("a String takes any text")
    };

    line("File", info.path.display().to_string());
    line("Kind", info.format.into());
    if let Some(layer) = &info.layer {
        line("Layer", shown(layer));
    }
    line("Size", format!("{} bytes", info.file_size));
    line("CRS", crs_text(info.crs.as_ref()));
    line("Features", info.features.to_string());
    for (label, count) in [
        ("  Points", info.points),
        ("  Lines", info.lines),
        ("  Polygons", info.polygons),
        ("  Nowhere", info.without_place),
    ] {
        if count > 0 {
            line(label, count.to_string());
        }
    }
    if let Some(first) = info.first_left_out {
        let rows = match info.left_out {
            1 => "1 row is no point".to_owned(),
            many => format!("{many} rows are no points"),
        };
        line("Left out", format!("{rows}, the first in line {first}"));
    }
    if info.styled > 0 {
        line(
            "Styled",
            format!("{} with a look of their own", info.styled),
        );
    }
    if info.links > 0 {
        line("Links", format!("{}, which are not followed", info.links));
    }
    if let Some(table) = table {
        let separator = match table.separator {
            Separator::Comma => "commas",
            Separator::Semicolon => "semicolons",
            Separator::Tab => "tabs",
            Separator::Spaces => "spaces",
        };
        let decimal = match table.decimal {
            DecimalMark::Point => "decimal points",
            DecimalMark::Comma => "decimal commas",
        };
        let header = match table.has_header {
            true => "a header",
            false => "no header",
        };
        line("Read with", format!("{separator}, {decimal}, {header}"));
        let mut places = format!(
            "easting in column {}, northing in column {}",
            table.east + 1,
            table.north + 1
        );
        if let Some(height) = table.height {
            write!(places, ", height in column {}", height + 1).expect("a String takes any text");
        }
        line("", places);
    }
    line("Corners", info.corners.to_string());
    if let Some(extent) = info.extent {
        line("West, east", format!("{}, {}", extent.west, extent.east));
        line(
            "South, north",
            format!("{}, {}", extent.south, extent.north),
        );
    }
    if let Some((lowest, highest)) = info.heights {
        line("Heights", format!("{lowest} to {highest}"));
    }
    for (index, column) in info.columns.iter().enumerate() {
        let holds = match column.holds {
            Holds::Text => "text",
            Holds::Whole => "whole numbers",
            Holds::Number => "numbers",
        };
        line(
            &format!("Column {}", index + 1),
            format!("{}, {holds}", column.name),
        );
    }
    text
}

fn describe(raster: &Raster) -> String {
    let info = raster.info();
    let mut text = String::new();
    let mut line = |label: &str, value: String| {
        writeln!(text, "{label:<14}{value}").expect("a String takes any text")
    };

    let label = if raster.tiled().is_some() {
        "Folder"
    } else {
        "File"
    };
    line(label, info.path.display().to_string());
    line("Kind", info.format.into());
    if let Some(tiles) = raster.tiled() {
        line("Tiles", tiles.tiles().len().to_string());
        for (index, left_out) in tiles.left_out().iter().enumerate() {
            let name = shown(&name_in(tiles, &left_out.path));
            let label = if index == 0 { "Left out" } else { "" };
            line(label, format!("{name}: {}", left_out.reason));
        }
    }
    if let Some(layer) = &info.layer {
        line("Raster", shown(layer));
    }
    line(
        "Size",
        format!(
            "{} x {} pixels, {} bytes",
            info.width, info.height, info.file_size
        ),
    );
    line(
        "Compression",
        info.compression.clone().unwrap_or_else(|| "none".into()),
    );
    line("CRS", crs_text(info.crs.as_ref()));
    if let Some(place) = info.placement {
        line(
            "Pixel size",
            format!("{} x {}", place.pixel_width, place.pixel_height),
        );
        line("West, east", format!("{}, {}", place.west, place.east));
        line("South, north", format!("{}, {}", place.south, place.north));
        if let Some((longitude, latitude)) = place.centre {
            line(
                "Centre",
                format!("longitude {longitude:.6}, latitude {latitude:.6}"),
            );
            if let Some(accuracy) = info.accuracy_of_centre().filter(|it| !it.is_exact()) {
                line("", accuracy.to_string());
            }
        }
    }
    for (index, band) in info.bands.iter().enumerate() {
        let (width, height) = band.block_size;
        let mut value = format!("{}, blocks of {width} x {height}", band.data_type);
        if let Some(nodata) = band.nodata {
            write!(value, ", nodata {nodata}").expect("a String takes any text");
        }
        if band.conversion != (1.0, 0.0) {
            let (scale, offset) = band.conversion;
            write!(value, ", scale {scale}, offset {offset}").expect("a String takes any text");
        }
        if let Some(unit) = &band.unit {
            write!(value, ", in {unit}").expect("a String takes any text");
        }
        if let Some(name) = &band.name {
            write!(value, ", named {name}").expect("a String takes any text");
        }
        if info.opacity_band == Some(index + 1) {
            value.push_str(", opacity");
        }
        if band.overviews > 0 {
            write!(value, ", {} overviews", band.overviews).expect("a String takes any text");
        }
        line(&format!("Band {}", index + 1), value);
    }
    if info.has_mask {
        line("Mask", "marks pixels without data".into());
    }
    if let Some(made) = &raster.made_by() {
        write!(text, "{:<14}", "Made by").expect("a String takes any text");
        steps(&mut text, made, 14);
    }
    text
}

/// One step of the record of how a file was made, and those before it, each further in. The record's texts were made safe
/// for a terminal when it was read.
fn steps(text: &mut String, made: &MadeBy, indent: usize) {
    fn line(text: &mut String, words: &str, inward: usize) {
        writeln!(text, "{:inward$}{words}", "").expect("a String takes any text");
    }
    // The first line follows its label.
    let first = format!(
        "{} {}, {}, {}",
        made.program, made.version, made.tool, made.date
    );
    line(text, &first, 0);
    for setting in &made.settings {
        line(
            text,
            &format!("{}: {}", setting.name, setting.value),
            indent,
        );
    }
    for read in &made.read {
        line(text, &format!("Read {}", read.name), indent);
        if let Some(before) = &read.made_by {
            write!(text, "{:width$}made by ", "", width = indent + 2)
                .expect("a String takes any text");
            steps(text, before, indent + 4);
        }
    }
    if made.more_read > 0 {
        line(text, &format!("and {} more files", made.more_read), indent);
    }
    if made.cut {
        line(
            text,
            "Older steps were left out, to keep the record short",
            indent,
        );
    }
}
