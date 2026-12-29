//! Edits written into a KML, KMZ or GPX file. The text of the file is copied, and only the values that changed are written
//! anew, in the elements they came from; everything else stays as it was, to the byte. A KMZ keeps every other file in it.

use std::ffi::{CStr, CString, c_void};
use std::ops::Range;
use std::path::Path;

use quick_xml::escape::escape;

use super::{
    Element, MOST_BYTES, Markup, Spot, Spots, bytes_of, declared_encoding, decoded, inside_zip,
    main_of_zip, not_utf8, spots,
};
use crate::engine;
use crate::error::{Error, Result, printable};
use crate::features::updating::described;
use crate::features::{Entry, Features, GeometryKind};

mod reshaping;

pub(in crate::features) use reshaping::Measured;
use reshaping::Shaped;

/// How many times its own size the files in a KMZ may unpack to, besides [`MOST_BYTES`]. More means harm: a zip bomb.
const MOST_UNPACKING: u64 = 100;

/// The kinds of feature, which differ in the elements they hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Placemark,
    /// A waypoint or a point of a track.
    Point,
    /// A route or a track.
    Line,
}

/// The elements that a feature may hold, in the order that the schema gives them, those of a rank together. The others
/// come after them all.
const PLACEMARK: &[&[&str]] = &[
    &["name"],
    &["visibility"],
    &["open"],
    &["author"],
    &["link"],
    &["address"],
    &["AddressDetails"],
    &["phoneNumber"],
    &["Snippet", "snippet"],
    &["description"],
    &["Camera", "LookAt"],
    &["TimeStamp", "TimeSpan"],
    &["styleUrl"],
    &["Style", "StyleMap"],
    &["Region"],
    &["Metadata"],
    &["ExtendedData"],
];

const POINT: &[&[&str]] = &[
    &["ele"],
    &["time"],
    &["magvar"],
    &["geoidheight"],
    &["name"],
    &["cmt"],
    &["desc"],
    &["src"],
    &["link"],
    &["sym"],
    &["type"],
    &["fix"],
    &["sat"],
    &["hdop"],
    &["vdop"],
    &["pdop"],
    &["ageofdgpsdata"],
    &["dgpsid"],
    // Elements of other names are taken to be extensions too.
    &["extensions"],
];

const LINE: &[&[&str]] = &[
    &["name"],
    &["cmt"],
    &["desc"],
    &["src"],
    &["link"],
    &["number"],
    &["type"],
    &["extensions"],
    &["rtept", "trkseg"],
];

/// The elements of GPX that hold others, which no column can be.
const GPX_OWN: [&str; 10] = [
    "gpx",
    "metadata",
    "wpt",
    "rte",
    "rtept",
    "trk",
    "trkseg",
    "trkpt",
    "link",
    "extensions",
];

/// The columns of track points that say where each is, and which the file does not hold.
const WHERE_IN_TRACK: [&str; 2] = ["track", "segment"];

impl Kind {
    fn of(markup: Markup, layer: Option<&str>) -> Kind {
        match (markup, layer) {
            (Markup::Kml | Markup::Kmz, _) => Kind::Placemark,
            (Markup::Gpx, Some("routes" | "tracks")) => Kind::Line,
            (Markup::Gpx, _) => Kind::Point,
        }
    }

    fn order(self) -> &'static [&'static [&'static str]] {
        match self {
            Kind::Placemark => PLACEMARK,
            Kind::Point => POINT,
            Kind::Line => LINE,
        }
    }

    /// Where an element comes among those of a feature.
    fn rank(self, name: &str) -> usize {
        let order = self.order();
        let found = order.iter().position(|names| names.contains(&name));
        let other = match self {
            Kind::Placemark => order.len(),
            Kind::Point | Kind::Line => {
                (order.iter().position(|names| names == &["extensions"])).unwrap_or(order.len())
            }
        };
        found.unwrap_or(other)
    }

    /// The element of a feature that holds values of any name.
    fn bag(self) -> &'static str {
        match self {
            Kind::Placemark => "ExtendedData",
            Kind::Point | Kind::Line => "extensions",
        }
    }

    /// Whether a column of this name is an element of its own in a feature, and not one in its bag.
    fn is_own(self, column: &str) -> bool {
        match self {
            Kind::Placemark => matches!(column, "name" | "description"),
            Kind::Point | Kind::Line => {
                !GPX_OWN.contains(&column)
                    && column != "ele"
                    && self.order().iter().any(|names| names.contains(&column))
            }
        }
    }

    fn file(self) -> &'static str {
        match self {
            Kind::Placemark => "a KML",
            Kind::Point | Kind::Line => "a GPX file",
        }
    }
}

/// What happens to a column of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fate {
    /// It is the column of the edits at this place, of the same name.
    Kept(usize),
    /// It has another name, or is gone: its elements go.
    Gone,
}

/// The fate of each column of the file, by the columns of the edits.
fn fates(first: &Features, now: &Features, origins: &[Option<usize>]) -> Vec<Fate> {
    let mut fates = vec![Fate::Gone; first.info.columns.len()];
    for (column, origin) in origins.iter().enumerate() {
        if let Some(original) = *origin
            && first.info.columns[original].name == now.info.columns[column].name
        {
            fates[original] = Fate::Kept(column);
        }
    }
    fates
}

/// The text of a value, as it is written in the file.
fn text_of(entry: Entry) -> String {
    match entry {
        Entry::Text(text) => text.to_owned(),
        Entry::Whole(value) => value.to_string(),
        Entry::Number(value) => value.to_string(),
    }
}

/// Checks that the edits can be written into a file of this kind.
fn check(
    markup: Markup,
    first: &Features,
    now: &Features,
    origins: &[Option<usize>],
    rows: &[Option<usize>],
) -> Result<()> {
    let layer = first.info.layer.as_deref();
    let kind = Kind::of(markup, layer);
    if markup == Markup::Gpx {
        for column in &now.info.columns {
            let name = column.name.as_str();
            if GPX_OWN.contains(&name) || (name == "ele" && kind == Kind::Point) {
                return Err(Error::new(format!(
                    "a GPX file cannot have a column \"{name}\": it is the name of one of its own elements"
                )));
            }
            if !is_xml_name(name) {
                return Err(Error::new(format!(
                    "a GPX file cannot have a column \"{}\": the name of a column is that of an element, which may hold only letters, digits, '-', '_' and '.', and begins with a letter or '_'",
                    printable(name)
                )));
            }
        }
    }
    if first.info.layer.as_deref() == Some("track_points") {
        let fates = fates(first, now, origins);
        for (original, column) in first.info.columns.iter().enumerate() {
            if !WHERE_IN_TRACK.contains(&column.name.as_str()) {
                continue;
            }
            let is_changed = match fates[original] {
                Fate::Gone => true,
                Fate::Kept(index) => (0..now.len()).any(|row| match rows[row] {
                    Some(origin) => now.entry(row, index) != first.entry(origin, original),
                    None => now.entry(row, index).is_some(),
                }),
            };
            if is_changed {
                return Err(Error::new(format!(
                    "the column \"{}\" of track points says where each is in its track, and the file does not hold it: it cannot change",
                    column.name
                )));
            }
        }
    }
    for column in 0..now.info.columns.len() {
        for row in 0..now.len() {
            if let Some(entry) = now.entry(row, column)
                && text_of(entry).chars().any(is_not_xml)
            {
                return Err(Error::new(format!(
                    "the value of feature {} in the column \"{}\" holds a control character, which XML cannot hold",
                    row + 1,
                    printable(&now.info.columns[column].name)
                )));
            }
        }
    }
    let mode_column = (now.info.columns.iter()).position(|column| column.name == "altitudeMode");
    for (row, origin) in rows.iter().enumerate() {
        let shapes = now.shape_corners(row);
        if origin.is_some_and(|origin| first.shape_corners(origin) == shapes) {
            continue;
        }
        let number = row + 1;
        if markup != Markup::Gpx {
            let mode = mode_column
                .and_then(|column| now.entry(row, column))
                .map(text_of);
            let needed = shapes.first().and_then(|shape| Measured::of(shape).mode());
            if let (Some(mode), Some(needed)) = (mode, needed)
                && mode.trim() != needed
            {
                return Err(Error::new(format!(
                    "the altitudeMode of feature {number} is \"{}\", which does not fit its heights: it would be \"{needed}\"",
                    printable(&mode)
                )));
            }
            continue;
        }
        if layer == Some("track_points") && origin.is_none() {
            return Err(Error::new(
                "a point of a track cannot be added among the track points: it belongs to a track, in the layer \"tracks\"",
            ));
        }
        let shape = now.geometry_kind(row);
        let (what, holds, fits) = match layer {
            Some("routes") => (
                "a route",
                "one line",
                matches!(shape, GeometryKind::None | GeometryKind::Line),
            ),
            Some("tracks") => (
                "a track",
                "lines",
                matches!(
                    shape,
                    GeometryKind::None | GeometryKind::Line | GeometryKind::MultiLine
                ),
            ),
            Some("track_points") => (
                "a point of a track",
                "one point",
                shape == GeometryKind::Point,
            ),
            _ => ("a waypoint", "one point", shape == GeometryKind::Point),
        };
        if !fits {
            return Err(Error::new(format!(
                "{what} of a GPX file is {holds}, and feature {number} is {}: save the features as a new file instead",
                described(shape)
            )));
        }
        if shapes
            .iter()
            .any(|shape| Measured::of(shape) == Measured::Ground)
        {
            return Err(Error::new(format!(
                "a GPX file holds heights above the sea only, and feature {number} has heights above the ground: save the features as a new file instead"
            )));
        }
    }
    Ok(())
}

/// Whether a letter cannot be in the text of XML 1.0.
fn is_not_xml(letter: char) -> bool {
    matches!(letter, '\0'..='\x08' | '\x0B' | '\x0C' | '\x0E'..='\x1F' | '\u{FFFE}' | '\u{FFFF}')
}

/// Whether a name can be that of an element without a prefix.
fn is_xml_name(name: &str) -> bool {
    let mut letters = name.chars();
    let starts = letters
        .next()
        .is_some_and(|letter| letter.is_alphabetic() || letter == '_');
    starts && letters.all(|letter| letter.is_alphanumeric() || matches!(letter, '-' | '_' | '.'))
}

/// What saving the edits into the file would not keep, each said in a sentence. An error when they cannot be saved into it.
pub(in crate::features) fn not_kept(
    first: &Features,
    now: &Features,
    origins: &[Option<usize>],
    rows: &[Option<usize>],
) -> Result<Vec<String>> {
    let path = first.info.path.as_path();
    let markup = Markup::of(path).ok_or_else(|| Error::new("it is not a KML, KMZ or GPX file"))?;
    check(markup, first, now, origins, rows)?;
    let kind = Kind::of(markup, first.info.layer.as_deref());
    let mut lost = Vec::new();
    let (bytes, _) = bytes_of(path, markup)?;
    if let Some(encoding) = not_utf8(&bytes) {
        lost.push(format!(
            "it is written in {}, and is saved in UTF-8",
            printable(&encoding)
        ));
    }
    let empty: Vec<String> = (0..now.info.columns.len())
        .filter(|&column| (0..now.len()).all(|row| now.entry(row, column).is_none()))
        .map(|column| format!("\"{}\"", printable(&now.info.columns[column].name)))
        .collect();
    if !empty.is_empty() {
        lost.push(format!(
            "{} keeps no column without values: {} {} not kept",
            kind.file(),
            empty.join(", "),
            if empty.len() == 1 { "is" } else { "are" }
        ));
    }
    Ok(lost)
}

/// Writes the file that the features were read from, with the edits, to `result`.
pub(in crate::features) fn rewrite(
    first: &Features,
    now: &Features,
    origins: &[Option<usize>],
    rows: &[Option<usize>],
    result: &Path,
) -> Result<()> {
    let path = first.info.path.as_path();
    let markup = Markup::of(path).ok_or_else(|| Error::new("it is not a KML, KMZ or GPX file"))?;
    check(markup, first, now, origins, rows)?;
    let (bytes, _) = bytes_of(path, markup)?;
    let encoding = not_utf8(&bytes);
    let has_mark = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let declared = declared_encoding(&bytes);
    let text = decoded(bytes)?;
    let layer = first.info.layer.as_deref();
    let spotted = spots(&text, path, markup, layer)?;
    if spotted.len() != first.len() {
        return Err(Error::new("it changed while it was read"));
    }
    let kind = Kind::of(markup, layer);
    let mut edits = Vec::new();
    if encoding.is_some() && declared.is_some() {
        edits.extend(declaration(&text));
    }
    let fates = fates(first, now, origins);
    // The file keeps its features in their order, and so does an edit.
    let mut is_kept = vec![false; first.len()];
    let mut last = None;
    for &origin in rows.iter().flatten() {
        if last.is_some_and(|last| origin <= last) {
            return Err(Error::new(
                "its features would change their order, which is not written",
            ));
        }
        is_kept[origin] = true;
        last = Some(origin);
    }
    let mode_column = (now.info.columns.iter()).position(|column| column.name == "altitudeMode");
    for (row, origin) in rows.iter().enumerate() {
        let Some(origin) = *origin else {
            continue;
        };
        let spots = &spotted[origin];
        let (old, new) = (first.shape_corners(origin), now.shape_corners(row));
        let shaped = match (old == new, kind) {
            (true, _) => Shaped::default(),
            (false, Kind::Placemark) => {
                let mode = mode_column
                    .and_then(|column| now.entry(row, column))
                    .map(text_of);
                reshaping::kml(&text, spots, &old, &new, mode.as_deref())
            }
            (false, Kind::Point | Kind::Line) => {
                reshaping::gpx(&text, kind, layer, spots, &old, &new)?
            }
        };
        let at = Rows {
            first: origin,
            now: row,
        };
        edits.extend(feature(
            &text, kind, spots, at, first, now, &fates, origins, &shaped,
        )?);
        edits.extend(shaped.edits);
    }
    for (origin, spots) in spotted.iter().enumerate() {
        if !is_kept[origin] {
            edits.push(Edit {
                at: with_line(&text, &whole(&spots.feature)),
                text: String::new(),
            });
        }
    }
    edits.extend(added(&text, kind, layer, &spotted, rows, now)?);
    let named = (spotted.first()).map(|spots| written_name(&text, spots.feature.start.start));
    if let Some((prefix, _)) = named.and_then(|name| name.split_once(':')) {
        for edit in &mut edits {
            edit.text = with_prefix(&edit.text, prefix);
        }
    }
    let mut written = applied(&text, edits)?;
    if has_mark {
        written.insert(0, '\u{FEFF}');
    }
    match markup {
        Markup::Kml | Markup::Gpx => {
            std::fs::write(result, written).map_err(|error| Error::new(error.to_string()))
        }
        Markup::Kmz => rezip(path, result, written.as_bytes()),
    }
}

/// The edit that makes the declaration at the start say UTF-8.
fn declaration(text: &str) -> Option<Edit> {
    let end = text.strip_prefix("<?xml")?.find("?>")? + "<?xml".len();
    let named = text[..end].find("encoding")? + "encoding".len();
    let after = &text[named..end];
    let equals = after.find('=')?;
    let quoted = &after[equals + 1..];
    let opening = quoted.find(['"', '\''])?;
    let quote = quoted[opening..].chars().next()?;
    let start = named + equals + 1 + opening + 1;
    let length = text[start..end].find(quote)?;
    Some(Edit {
        at: start..start + length,
        text: "UTF-8".to_owned(),
    })
}

/// A part of the text, and what is written in its place.
#[derive(Debug)]
struct Edit {
    at: Range<usize>,
    text: String,
}

/// The text with the edits, which must not overlap. Several at one place are written in the order they were given.
fn applied(text: &str, mut edits: Vec<Edit>) -> Result<String> {
    edits.sort_by_key(|edit| (edit.at.start, edit.at.end));
    let mut written =
        String::with_capacity(text.len() + edits.iter().map(|it| it.text.len()).sum::<usize>());
    let mut at = 0;
    for edit in edits {
        if edit.at.start < at {
            return Err(Error::new(
                "two changes fall on the same part of the file, which is not written",
            ));
        }
        written.push_str(&text[at..edit.at.start]);
        written.push_str(&edit.text);
        at = edit.at.end;
    }
    written.push_str(&text[at..]);
    Ok(written)
}

/// A value as the text of an element.
fn escaped(value: &str) -> String {
    // A carriage return would be read as the end of a line.
    escape(value).replace('\r', "&#13;")
}

/// The name of an element as the text writes it, with its prefix, from where its start tag begins.
fn written_name(text: &str, start: usize) -> &str {
    let after = &text[start + 1..];
    let end = after
        .find(|letter: char| letter.is_whitespace() || letter == '/' || letter == '>')
        .unwrap_or(after.len());
    &after[..end]
}

/// Elements of ours with the prefix that the file gives its own, where they have none. What is between them has no `<`.
fn with_prefix(elements: &str, prefix: &str) -> String {
    let mut written = String::with_capacity(elements.len());
    let mut parts = elements.split('<');
    written.push_str(parts.next().unwrap_or_default());
    for part in parts {
        let (slash, rest) = match part.strip_prefix('/') {
            Some(rest) => ("</", rest),
            None => ("<", part),
        };
        written.push_str(slash);
        let name =
            rest.find(|letter: char| letter.is_whitespace() || letter == '/' || letter == '>');
        if !rest[..name.unwrap_or(rest.len())].contains(':') {
            written.push_str(prefix);
            written.push(':');
        }
        written.push_str(rest);
    }
    written
}

/// The white space before a place on its line, when only white space is there.
fn indent_before(text: &str, at: usize) -> Option<&str> {
    let line = text[..at].rfind('\n').map_or(0, |it| it + 1);
    let indent = &text[line..at];
    (line > 0 && indent.chars().all(|letter| letter == ' ' || letter == '\t')).then_some(indent)
}

/// Where a part of the text begins once the white space before it on its line goes too, when there is only white space.
fn with_line(text: &str, holder: &Range<usize>) -> Range<usize> {
    match indent_before(text, holder.start) {
        Some(indent) => {
            let newline = holder.start - indent.len() - 1;
            let start = match text[..newline].ends_with('\r') {
                true => newline - 1,
                false => newline,
            };
            start..holder.end
        }
        None => holder.clone(),
    }
}

/// The edit that puts elements before the one at `at`, on lines of their own when it is on one.
fn before(text: &str, at: usize, elements: &str) -> Edit {
    let text = match indent_before(text, at) {
        Some(indent) => format!("{elements}\n{indent}"),
        None => elements.to_owned(),
    };
    Edit { at: at..at, text }
}

/// The edit that puts elements last in one.
fn at_end(text: &str, element: &Element, elements: &str) -> Edit {
    let Some(end) = &element.end else {
        // Such as `<wpt lat="1" lon="2"/>`: it gets an end tag.
        let name = written_name(text, element.start.start);
        let slash = element.start.end - 2;
        return Edit {
            at: slash..element.start.end,
            text: format!(">{elements}</{name}>"),
        };
    };
    let Some(closing) = indent_before(text, end.start) else {
        return Edit {
            at: end.start..end.start,
            text: elements.to_owned(),
        };
    };
    let last = element
        .children
        .last()
        .and_then(|(_, at)| indent_before(text, *at));
    let indent = match last {
        Some(indent) => indent.to_owned(),
        None if closing.contains('\t') => format!("{closing}\t"),
        None => format!("{closing}  "),
    };
    let line = end.start - closing.len();
    Edit {
        at: line..line,
        text: format!("{indent}{elements}\n"),
    }
}

/// The edits of one feature: its values that changed are written in place, those that went are taken out, and new ones are
/// added where the schema puts them.
#[allow(clippy::too_many_arguments)]
fn feature(
    text: &str,
    kind: Kind,
    spots: &Spots,
    at: Rows,
    first: &Features,
    now: &Features,
    fates: &[Fate],
    origins: &[Option<usize>],
    shaped: &Shaped,
) -> Result<Vec<Edit>> {
    let Rows {
        first: origin,
        now: row,
    } = at;
    let is_inside =
        |spot: &Spot| (shaped.inside.iter()).any(|range| range.contains(&spot.element.start));
    let spot = |name: &str| -> Option<&Spot> {
        spots
            .values
            .iter()
            .find(|(column, _)| column == name)
            .map(|(_, spot)| spot)
    };
    let mut edits = Vec::new();
    let mut gone: Vec<Range<usize>> = Vec::new();
    let mut new: Vec<(&str, String)> = Vec::new();
    for (original, fate) in fates.iter().enumerate() {
        let name = first.info.columns[original].name.as_str();
        let (value, is_changed) = match *fate {
            Fate::Kept(column) => (
                now.entry(row, column),
                now.entry(row, column) != first.entry(origin, original),
            ),
            Fate::Gone => (None, true),
        };
        if !is_changed || spot(name).is_some_and(is_inside) {
            continue;
        }
        if spot(name).is_none() && shaped.written.contains(&name) {
            continue;
        }
        match (value.map(text_of), spot(name)) {
            (Some(value), Some(spot)) => edits.push(match &spot.content {
                Some(content) => Edit {
                    at: content.clone(),
                    text: escaped(&value),
                },
                None => {
                    let written = written_name(text, spot.element.start);
                    Edit {
                        at: spot.element.clone(),
                        text: format!("<{written}>{}</{written}>", escaped(&value)),
                    }
                }
            }),
            (Some(value), None) => new.push((name, value)),
            (None, Some(spot)) => gone.push(spot.holder.clone()),
            (None, None) => {}
        }
    }
    for (column, original) in origins.iter().enumerate() {
        let name = now.info.columns[column].name.as_str();
        let is_new = original.is_none_or(|original| fates[original] == Fate::Gone);
        if is_new
            && !shaped.written.contains(&name)
            && let Some(value) = now.entry(row, column)
        {
            new.push((name, text_of(value)));
        }
    }
    new.extend((shaped.values.iter()).map(|(name, value)| (name.as_str(), value.clone())));
    let is_gone = |at: usize| (gone.iter().chain(&shaped.gone)).any(|range| range.contains(&at));
    edits.extend(gone.iter().map(|holder| Edit {
        at: with_line(text, holder),
        text: String::new(),
    }));
    if new.is_empty() && shaped.own.is_empty() {
        return Ok(edits);
    }
    // Before the first element that comes later, or last.
    let place =
        |rank: usize, element: &Element, elements: &str, rank_of: &dyn Fn(&str) -> usize| {
            let later = element
                .children
                .iter()
                .find(|(name, at)| rank_of(name) > rank && !is_gone(*at));
            match later {
                Some((_, at)) => before(text, *at, elements),
                None => at_end(text, element, elements),
            }
        };
    let rank_of = |name: &str| kind.rank(name);
    let (own, in_bag): (Vec<_>, Vec<_>) = new.into_iter().partition(|(name, _)| kind.is_own(name));
    let mut own = own;
    own.extend((shaped.own.iter()).map(|(name, value)| (name.as_str(), value.clone())));
    own.sort_by_key(|(name, _)| kind.rank(name));
    for (name, value) in &own {
        let element = format!("<{name}>{}</{name}>", escaped(value));
        edits.push(place(kind.rank(name), &spots.feature, &element, &rank_of));
    }
    if in_bag.is_empty() {
        return Ok(edits);
    }
    let values: String = in_bag
        .iter()
        .map(|(name, value)| match kind {
            Kind::Placemark => format!(
                "<Data name=\"{}\"><value>{}</value></Data>",
                escape(*name),
                escaped(value)
            ),
            Kind::Point | Kind::Line => format!("<{name}>{}</{name}>", escaped(value)),
        })
        .collect();
    match &spots.bag {
        Some(bag) => {
            // In KML, `Data` comes before `SchemaData`.
            let bag_rank = |name: &str| usize::from(name == "SchemaData");
            let rank = match kind {
                Kind::Placemark => 0,
                Kind::Point | Kind::Line => 1,
            };
            edits.push(place(rank, bag, &values, &bag_rank));
        }
        None => {
            let bag = kind.bag();
            let element = format!("<{bag}>{values}</{bag}>");
            edits.push(place(kind.rank(bag), &spots.feature, &element, &rank_of));
        }
    }
    Ok(edits)
}

/// The rows of a feature: as the file has it, and as it is now.
#[derive(Debug, Clone, Copy)]
struct Rows {
    first: usize,
    now: usize,
}

/// The whole of an element.
fn whole(element: &Element) -> Range<usize> {
    let end = element.end.as_ref().map_or(element.start.end, |it| it.end);
    element.start.start..end
}

/// Where new features go: after the feature of the file that comes before them now, or else before the one after them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Anchor {
    After(usize),
    Before(usize),
}

/// The edits that add the new features, each beside a feature of the file that is still there, so that the file has them
/// in the order they have now. When none is, they go where the last one was.
fn added(
    text: &str,
    kind: Kind,
    layer: Option<&str>,
    spotted: &[Spots],
    rows: &[Option<usize>],
    now: &Features,
) -> Result<Vec<Edit>> {
    let mut groups: Vec<(Anchor, Vec<usize>)> = Vec::new();
    for (row, origin) in rows.iter().enumerate() {
        if origin.is_some() {
            continue;
        }
        let earlier = rows[..row].iter().rev().find_map(|it| *it);
        let later = || rows[row..].iter().find_map(|it| *it);
        let anchor = match (earlier, later()) {
            (Some(origin), _) => Anchor::After(origin),
            (None, Some(origin)) => Anchor::Before(origin),
            (None, None) => Anchor::After(spotted.len() - 1),
        };
        match groups.last_mut() {
            Some((last, features)) if *last == anchor => features.push(row),
            _ => groups.push((anchor, vec![row])),
        }
    }
    let mut edits = Vec::new();
    for (anchor, features) in groups {
        let (Anchor::After(origin) | Anchor::Before(origin)) = anchor;
        let element = &spotted[origin].feature;
        let indent = indent_before(text, element.start.start);
        let written = features
            .iter()
            .map(|&row| new_feature(kind, layer, now, row, indent))
            .collect::<Result<Vec<String>>>()?;
        let pieces = written.iter();
        edits.push(match (anchor, indent) {
            (Anchor::After(_), Some(indent)) => {
                let end = whole(element).end;
                Edit {
                    at: end..end,
                    text: pieces.map(|piece| format!("\n{indent}{piece}")).collect(),
                }
            }
            (Anchor::Before(_), Some(indent)) => Edit {
                at: element.start.start..element.start.start,
                text: pieces.map(|piece| format!("{piece}\n{indent}")).collect(),
            },
            (Anchor::After(_), None) => {
                let end = whole(element).end;
                Edit {
                    at: end..end,
                    text: written.concat(),
                }
            }
            (Anchor::Before(_), None) => Edit {
                at: element.start.start..element.start.start,
                text: written.concat(),
            },
        });
    }
    Ok(edits)
}

/// A new feature as the file writes it, at `indent`.
fn new_feature(
    kind: Kind,
    layer: Option<&str>,
    now: &Features,
    row: usize,
    indent: Option<&str>,
) -> Result<String> {
    let shapes = now.shape_corners(row);
    let inner = reshaping::inner(indent);
    let inner = inner.as_deref();
    let mut own: Vec<(&str, String)> = Vec::new();
    let mut in_bag: Vec<(&str, String)> = Vec::new();
    let mut mode = None;
    for (column, about) in now.info.columns.iter().enumerate() {
        let Some(value) = now.entry(row, column).map(text_of) else {
            continue;
        };
        let name = about.name.as_str();
        match name {
            "altitudeMode" if kind == Kind::Placemark && !shapes.is_empty() => mode = Some(value),
            _ if kind.is_own(name) => own.push((name, value)),
            _ => in_bag.push((name, value)),
        }
    }
    own.sort_by_key(|(name, _)| kind.rank(name));
    let mut children: Vec<String> = (own.iter())
        .map(|(name, value)| format!("<{name}>{}</{name}>", escaped(value)))
        .collect();
    if !in_bag.is_empty() {
        let values: Vec<String> = (in_bag.iter())
            .map(|(name, value)| match kind {
                Kind::Placemark => format!(
                    "<Data name=\"{}\"><value>{}</value></Data>",
                    escape(*name),
                    escaped(value)
                ),
                Kind::Point | Kind::Line => format!("<{name}>{}</{name}>", escaped(value)),
            })
            .collect();
        let bag = kind.bag();
        children.push(reshaping::nested(
            &format!("<{bag}>"),
            &values,
            &format!("</{bag}>"),
            inner,
        ));
    }
    let lines = || shapes.iter().flat_map(|shape| shape.rings.iter());
    Ok(match (kind, layer) {
        (Kind::Placemark, _) => {
            let geometry = reshaping::kml_geometry(&shapes, mode.as_deref());
            if !geometry.is_empty() {
                children.push(geometry);
            }
            reshaping::nested("<Placemark>", &children, "</Placemark>", indent)
        }
        (Kind::Point, _) => {
            let corner = lines()
                .flatten()
                .next()
                .ok_or_else(|| Error::new("a point needs a place"))?;
            reshaping::gpx_point("wpt", corner, &children, indent)
        }
        (Kind::Line, Some("routes")) => {
            children.extend(
                lines()
                    .flatten()
                    .map(|corner| reshaping::gpx_point("rtept", corner, &[], None)),
            );
            reshaping::nested("<rte>", &children, "</rte>", indent)
        }
        (Kind::Line, _) => {
            children.extend(lines().map(|line| reshaping::gpx_segment(line, inner)));
            reshaping::nested("<trk>", &children, "</trk>", indent)
        }
    })
}

// --- A KMZ ---

/// A file that GDAL reaches, opened and closed with it.
struct Opened(*mut gdal_sys::VSILFILE);

impl Opened {
    fn new(name: &str, mode: &CStr) -> Result<Opened> {
        let name = CString::new(name).map_err(|_| Error::new("its name holds a zero byte"))?;
        engine::forget_error();
        // SAFETY: both texts end with a zero and outlive the call.
        let file = unsafe { gdal_sys::VSIFOpenL(name.as_ptr(), mode.as_ptr()) };
        match file.is_null() {
            true => Err(engine::failure().unwrap_or_else(|| Error::new("it cannot be opened"))),
            false => Ok(Opened(file)),
        }
    }

    fn write(&self, bytes: &[u8]) -> Result<()> {
        // SAFETY: the file is open, and the bytes are as many as are given.
        let written = unsafe {
            gdal_sys::VSIFWriteL(bytes.as_ptr().cast::<c_void>(), 1, bytes.len(), self.0)
        };
        match written == bytes.len() {
            true => Ok(()),
            false => Err(engine::failure().unwrap_or_else(|| Error::new("it cannot be written"))),
        }
    }

    fn read(&self, chunk: &mut [u8]) -> usize {
        // SAFETY: the file is open, and the chunk has room for as many bytes as are asked for.
        unsafe { gdal_sys::VSIFReadL(chunk.as_mut_ptr().cast::<c_void>(), 1, chunk.len(), self.0) }
    }

    fn close(self) -> Result<()> {
        let file = self.0;
        std::mem::forget(self);
        // SAFETY: opened in `new`, and closed once, here or when it is dropped.
        let closed = unsafe { gdal_sys::VSIFCloseL(file) };
        match closed == 0 {
            true => Ok(()),
            false => Err(engine::failure().unwrap_or_else(|| Error::new("it cannot be closed"))),
        }
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: as in `close`.
        unsafe { gdal_sys::VSIFCloseL(self.0) };
    }
}

/// The files in a zip, by their names in it, without its folders.
fn files_in(archive: &str) -> Result<Vec<String>> {
    let name = CString::new(archive).map_err(|_| Error::new("its name holds a zero byte"))?;
    engine::forget_error();
    // SAFETY: the name ends with a zero and outlives the call; the listing is closed below.
    let listing = unsafe { gdal_sys::VSIOpenDir(name.as_ptr(), -1, std::ptr::null()) };
    if listing.is_null() {
        return Err(
            engine::failure().unwrap_or_else(|| Error::new("what it holds cannot be listed"))
        );
    }
    let mut files = Vec::new();
    loop {
        // SAFETY: the listing is open; each entry lives until the next call.
        let entry = unsafe { gdal_sys::VSIGetNextDirEntry(listing) };
        if entry.is_null() {
            break;
        }
        // SAFETY: GDAL gives each entry a name that ends with a zero.
        let (name, mode) = unsafe { (CStr::from_ptr((*entry).pszName), (*entry).nMode) };
        const FOLDER: i32 = 0o040000;
        if mode & 0o170000 != FOLDER {
            files.push(name.to_string_lossy().into_owned());
        }
    }
    // SAFETY: opened above, and closed once.
    unsafe { gdal_sys::VSICloseDir(listing) };
    Ok(files)
}

/// A KMZ like the one at `source`, with its KML written anew, and each other file as it was.
fn rezip(source: &Path, result: &Path, kml: &[u8]) -> Result<()> {
    let (from, main) = main_of_zip(source)?;
    let to = inside_zip(result)?;
    let size = std::fs::metadata(source).map_or(0, |about| about.len());
    let most = MOST_BYTES.saturating_add(size.saturating_mul(MOST_UNPACKING));
    let mut unpacked = 0_u64;
    let files = files_in(&from)?;
    // GDAL writes the files of a zip one after the other while the zip itself is open.
    let zip = Opened::new(&to, c"wb")?;
    let mut chunk = vec![0_u8; 1024 * 1024];
    for name in &files {
        let out = Opened::new(&format!("{to}/{name}"), c"wb")?;
        if *name == main {
            out.write(kml)?;
        } else {
            let file = Opened::new(&format!("{from}/{name}"), c"rb")?;
            loop {
                let read = file.read(&mut chunk);
                if read == 0 {
                    break;
                }
                unpacked += read as u64;
                if unpacked > most {
                    return Err(Error::new(format!(
                        "what it holds unpacks to more than {most} bytes, which is far more than a KMZ of its size holds"
                    )));
                }
                out.write(&chunk[..read])?;
            }
            file.close()?;
            if let Some(error) = engine::failure() {
                return Err(error.context(format_args!("{} in it cannot be read", printable(name))));
            }
        }
        out.close()?;
    }
    zip.close()?;
    engine::failure().map_or(Ok(()), Err)
}
