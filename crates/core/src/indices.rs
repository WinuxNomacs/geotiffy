//! Indices of plants and water: formulas over the bands that play their parts, such as red and near infrared.
//!
//! An index is only the text of a formula, so a file of it comes from `calculate` and a layer of it from a live formula.

use crate::error::{Error, Result};
use crate::finish::Finish;
use crate::formula::Named;
use crate::ramps::Ramp;
use crate::raster::{BandInfo, Raster};
use crate::style::Style;

/// What a band shows of the light.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    Blue,
    Green,
    Red,
    RedEdge,
    NearInfrared,
}

impl Part {
    pub const ALL: [Part; 5] = [
        Part::Blue,
        Part::Green,
        Part::Red,
        Part::RedEdge,
        Part::NearInfrared,
    ];

    /// As files, the command line and Python write it.
    pub fn word(self) -> &'static str {
        match self {
            Part::Blue => "blue",
            Part::Green => "green",
            Part::Red => "red",
            Part::RedEdge => "red_edge",
            Part::NearInfrared => "nir",
        }
    }

    pub fn of_word(word: &str) -> Option<Part> {
        Part::ALL.into_iter().find(|part| part.word() == word)
    }

    /// As people read it.
    pub fn name(self) -> &'static str {
        match self {
            Part::Blue => "Blue",
            Part::Green => "Green",
            Part::Red => "Red",
            Part::RedEdge => "Red edge",
            Part::NearInfrared => "Near infrared",
        }
    }

    /// In micrometres: the middle of the bands of common cameras, which a band's own wavelength is measured against.
    fn middle(self) -> f64 {
        match self {
            Part::Blue => 0.49,
            Part::Green => 0.56,
            Part::Red => 0.665,
            Part::RedEdge => 0.717,
            Part::NearInfrared => 0.842,
        }
    }

    /// In micrometres, as `gdal.h` gives them for its colour interpretations.
    fn range(self) -> (f64, f64) {
        match self {
            Part::Blue => (0.45, 0.53),
            Part::Green => (0.51, 0.60),
            Part::Red => (0.62, 0.69),
            Part::RedEdge => (0.69, 0.79),
            Part::NearInfrared => (0.75, 1.40),
        }
    }

    /// What GDAL calls it, as in [`BandInfo::role`].
    fn role(self) -> &'static str {
        match self {
            Part::Blue => "Blue",
            Part::Green => "Green",
            Part::Red => "Red",
            Part::RedEdge => "RedEdge",
            Part::NearInfrared => "NIR",
        }
    }

    /// The part nearest to a wavelength in micrometres, among those whose range holds it.
    fn at(wavelength: f64) -> Option<Part> {
        let holding = Part::ALL.into_iter().filter(|part| {
            let (low, high) = part.range();
            (low..=high).contains(&wavelength)
        });
        holding.min_by(|one, other| {
            let off = |part: &Part| (part.middle() - wavelength).abs();
            off(one).total_cmp(&off(other))
        })
    }

    /// The part that a name says, by its words: never by a number, which means another band on each satellite.
    fn named(name: &str) -> Option<Part> {
        let lower = name.to_lowercase();
        let words: Vec<&str> = lower
            .split(|letter: char| !letter.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        let has = |word: &str| words.contains(&word);
        let follows = |first: &str, second: &str| {
            (words.windows(2)).any(|pair| pair[0] == first && pair[1] == second)
        };
        let found = [
            (
                has("nir") || follows("near", "infrared") || has("nearinfrared"),
                Part::NearInfrared,
            ),
            (has("rededge") || follows("red", "edge"), Part::RedEdge),
            (has("red") && !follows("red", "edge"), Part::Red),
            (has("green"), Part::Green),
            (has("blue"), Part::Blue),
        ];
        let mut parts = found
            .into_iter()
            .filter(|(is, _)| *is)
            .map(|(_, part)| part);
        // A name with two parts in it says neither.
        match (parts.next(), parts.next()) {
            (Some(part), None) => Some(part),
            _ => None,
        }
    }
}

/// A formula over bands that tells plants or water from the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Index {
    Ndvi,
    Ndre,
    Ndwi,
    Savi,
    Evi,
    Vari,
    Exg,
    Gli,
}

impl Index {
    pub const ALL: [Index; 8] = [
        Index::Ndvi,
        Index::Ndre,
        Index::Ndwi,
        Index::Savi,
        Index::Evi,
        Index::Vari,
        Index::Exg,
        Index::Gli,
    ];

    /// As the command line and Python write it.
    pub fn word(self) -> &'static str {
        match self {
            Index::Ndvi => "ndvi",
            Index::Ndre => "ndre",
            Index::Ndwi => "ndwi",
            Index::Savi => "savi",
            Index::Evi => "evi",
            Index::Vari => "vari",
            Index::Exg => "exg",
            Index::Gli => "gli",
        }
    }

    pub fn of_word(word: &str) -> Option<Index> {
        let word = word.to_lowercase();
        Index::ALL.into_iter().find(|index| index.word() == word)
    }

    /// As people read it.
    pub fn name(self) -> &'static str {
        match self {
            Index::Ndvi => "NDVI",
            Index::Ndre => "NDRE",
            Index::Ndwi => "NDWI",
            Index::Savi => "SAVI",
            Index::Evi => "EVI",
            Index::Vari => "VARI",
            Index::Exg => "ExG",
            Index::Gli => "GLI",
        }
    }

    /// What it shows, in a few words.
    pub fn about(self) -> &'static str {
        match self {
            Index::Ndvi => "How green and dense plants are, from red and near infrared.",
            Index::Ndre => {
                "How green plants are where they are dense, from red edge and near infrared."
            }
            Index::Ndwi => "Open water, from green and near infrared (McFeeters).",
            Index::Savi => {
                "Plants where the soil shows between them, from reflectance in red and near infrared."
            }
            Index::Evi => {
                "Dense plants, less dimmed by haze, from reflectance in blue, red and near infrared."
            }
            Index::Vari => "Plants in an ordinary photo in colour.",
            Index::Exg => "Plants in an ordinary photo in colour, more green than red and blue.",
            Index::Gli => "Leaves in an ordinary photo in colour.",
        }
    }

    /// The parts it reads, in the order of its formula.
    pub fn parts(self) -> &'static [Part] {
        match self {
            Index::Ndvi | Index::Savi => &[Part::NearInfrared, Part::Red],
            Index::Ndre => &[Part::NearInfrared, Part::RedEdge],
            Index::Ndwi => &[Part::Green, Part::NearInfrared],
            Index::Evi => &[Part::NearInfrared, Part::Red, Part::Blue],
            Index::Vari | Index::Exg | Index::Gli => &[Part::Green, Part::Red, Part::Blue],
        }
    }

    /// Whether its constants suppose reflectance, from 0 to 1. The others are ratios, the same for any scale.
    pub fn needs_reflectance(self) -> bool {
        matches!(self, Index::Savi | Index::Evi)
    }

    /// A ramp that suits it, and whether it is reversed: from sand to green for plants, and from brown to blue for water.
    pub fn ramp(self) -> (Ramp, bool) {
        match self {
            Index::Ndwi => (Ramp::Broc, true),
            _ => (Ramp::Bamako, true),
        }
    }

    /// The text of its formula, with `band` giving the text that names the band of each part, such as `"photo@2"`, and the
    /// factor that makes the values reflectance.
    pub fn formula(self, band: impl Fn(Part) -> String, reflectance: f64) -> String {
        let value = |part: Part| match self.needs_reflectance() && reflectance != 1.0 {
            true => format!("({} * {reflectance})", band(part)),
            false => band(part),
        };
        let (n, r, g, b) = (
            || value(Part::NearInfrared),
            || value(Part::Red),
            || value(Part::Green),
            || value(Part::Blue),
        );
        match self {
            Index::Ndvi => format!("({n} - {r}) / ({n} + {r})", n = n(), r = r()),
            Index::Ndre => {
                let e = value(Part::RedEdge);
                format!("({n} - {e}) / ({n} + {e})", n = n())
            }
            Index::Ndwi => format!("({g} - {n}) / ({g} + {n})", g = g(), n = n()),
            Index::Savi => format!("1.5 * ({n} - {r}) / ({n} + {r} + 0.5)", n = n(), r = r()),
            Index::Evi => format!(
                "2.5 * ({n} - {r}) / ({n} + 6 * {r} - 7.5 * {b} + 1)",
                n = n(),
                r = r(),
                b = b()
            ),
            Index::Vari => format!("({g} - {r}) / ({g} + {r} - {b})", g = g(), r = r(), b = b()),
            Index::Exg => format!(
                "(2 * {g} - {r} - {b}) / ({r} + {g} + {b})",
                g = g(),
                r = r(),
                b = b()
            ),
            Index::Gli => format!(
                "(2 * {g} - {r} - {b}) / (2 * {g} + {r} + {b})",
                g = g(),
                r = r(),
                b = b()
            ),
        }
    }
}

/// The formula of an index over files, which names them by their letters, A for the first.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    pub text: String,
    /// The file, counted from 0, and the band, counted from 1, of each part.
    pub bands: Vec<(Part, usize, usize)>,
}

/// The formula of an index over files: with the bands `given` for some parts, as `4` for a band of the first file or `B@2`, and
/// the others found as [`choose`] finds them, also by the parts kept in the style beside each file. Refuses bands that hold
/// no reflectance for an index that needs it, as [`check_reflectance`] does.
pub fn index_formula(
    index: Index,
    files: &[Named],
    given: &[(Part, &str)],
    reflectance: f64,
) -> Result<Made> {
    if files.is_empty() {
        return Err(Error::new("an index needs a file"));
    }
    if files.len() > 26 {
        return Err(Error::new("an index reads its bands from at most 26 files"));
    }
    let mut chosen: Vec<(Part, Option<(usize, usize)>)> =
        index.parts().iter().map(|&part| (part, None)).collect();
    for (part, text) in given {
        let Some(slot) = chosen.iter_mut().find(|(it, _)| it == part) else {
            return Err(Error::new(format!(
                "{} reads no {}",
                index.name(),
                part.name().to_lowercase()
            )));
        };
        if slot.1.is_some() {
            return Err(Error::new(format!(
                "{} is given twice",
                part.name().to_lowercase()
            )));
        }
        slot.1 = Some(band_named(text, files)?);
    }
    let kept: Vec<_> = files.iter().map(|file| kept_parts(file.raster)).collect();
    let mut candidates = Vec::new();
    let mut places = Vec::new();
    for (file, named) in files.iter().enumerate() {
        let bands = &named.raster.info().bands;
        for (index, about) in bands.iter().enumerate() {
            let band = index + 1;
            let kept = kept[file]
                .iter()
                .find(|(_, it)| *it == band)
                .map(|(part, _)| *part);
            candidates.push(Candidate {
                about,
                file_name: Some(named.name),
                is_alone: bands.len() == 1,
                kept,
            });
            places.push((file, band));
        }
    }
    let found = choose(index, &candidates);
    let place_of = |(file, band): (usize, usize)| format!("band {band} of {}", files[file].name);
    for (part, slot) in chosen.iter_mut().filter(|(_, it)| it.is_none()) {
        let choice = found
            .iter()
            .find(|(it, _)| it == part)
            .map(|(_, choice)| choice);
        let named = part.name().to_lowercase();
        *slot = Some(match choice {
            Some(Choice::Found(place, _)) => places[*place],
            Some(Choice::Several(several)) => {
                let all: Vec<String> = several
                    .iter()
                    .map(|place| place_of(places[*place]))
                    .collect();
                return Err(Error::new(format!(
                    "{} all say that they are {named}: say which one is",
                    all.join(", ")
                )));
            }
            _ => {
                return Err(Error::new(format!(
                    "no band says that it is {named}: say which one is"
                )));
            }
        });
    }
    let bands: Vec<(Part, usize, usize)> = (chosen.into_iter())
        .filter_map(|(part, slot)| slot.map(|(file, band)| (part, file, band)))
        .collect();
    let read: Vec<Read> = (bands.iter())
        .map(|&(_, file, band)| Read {
            name: files[file].name,
            raster: files[file].raster,
            band,
        })
        .collect();
    check_reflectance(index, &read, reflectance)?;
    let letter = |file: usize| char::from(b'A' + file as u8);
    let text = index.formula(
        |part| {
            let (_, file, band) = bands
                .iter()
                .find(|(it, _, _)| *it == part)
                .expect("each part is chosen");
            format!("{}@{band}", letter(*file))
        },
        reflectance,
    );
    Ok(Made { text, bands })
}

/// A band as a formula names one: `4` for a band of the first file, `B@2`, `"red.tif"@1`, or a file alone for its first band.
fn band_named(text: &str, files: &[Named]) -> Result<(usize, usize)> {
    let wrong = || {
        Error::new(format!(
            "\"{}\" names no band of the files: give a band of the first file, as 4, or a file and its band, as B@2",
            crate::error::printable(text)
        ))
    };
    let text = text.trim();
    let (name, band) = match text.rsplit_once('@') {
        Some((name, band)) => (
            name.trim(),
            band.trim().parse::<usize>().map_err(|_| wrong())?,
        ),
        None if text.bytes().all(|it| it.is_ascii_digit()) => {
            ("A", text.parse::<usize>().map_err(|_| wrong())?)
        }
        None => (text, 1),
    };
    let name = name
        .strip_prefix('"')
        .and_then(|it| it.strip_suffix('"'))
        .unwrap_or(name);
    let is_letter = name.len() == 1 && name.as_bytes()[0].is_ascii_alphabetic();
    let file = match is_letter {
        true => usize::from(name.as_bytes()[0].to_ascii_uppercase() - b'A'),
        false => files
            .iter()
            .position(|file| file.name == name)
            .ok_or_else(wrong)?,
    };
    let count = files.get(file).ok_or_else(wrong)?.raster.info().bands.len();
    if !(1..=count).contains(&band) {
        return Err(wrong());
    }
    Ok((file, band))
}

/// What the style beside a file says, when there is one that can be read.
fn kept_parts(raster: &Raster) -> Vec<(Part, usize)> {
    let file = raster.style_file().ok().filter(|file| file.exists());
    let style = file.and_then(|file| Style::load(&file).ok());
    style
        .map(|style| style.parts.into_iter().collect())
        .unwrap_or_default()
}

/// A band of a file that an index reads, by its name as people read it.
pub struct Read<'a> {
    pub name: &'a str,
    pub raster: &'a Raster,
    /// Counted from 1.
    pub band: usize,
}

/// Refuses bands that hold no reflectance, for an index whose constants suppose it: those of which half the values, times
/// `reflectance`, lie above 1. Taken from samples of a large file, as a histogram is.
pub fn check_reflectance(index: Index, bands: &[Read], reflectance: f64) -> Result<()> {
    if !index.needs_reflectance() {
        return Ok(());
    }
    if !(reflectance.is_finite() && reflectance > 0.0) {
        return Err(Error::new("the factor of reflectance is a number above 0"));
    }
    for read in bands {
        let (mut values, _) = read.raster.sampled(read.band, &Finish::default())?;
        if values.is_empty() {
            continue;
        }
        let middle = values.len() / 2;
        let (_, median, _) = values.select_nth_unstable_by(middle, f64::total_cmp);
        let (scale, offset) = read.raster.info().bands[read.band - 1].conversion;
        let typical = (*median * scale + offset) * reflectance;
        if typical > 1.0 {
            return Err(Error::new(format!(
                "{} supposes reflectance, from 0 to 1, but half the values of band {} of {} lie above {}: give the factor \
                 that makes them reflectance, such as 0.0001",
                index.name(),
                read.band,
                read.name,
                printed(typical),
            )));
        }
    }
    Ok(())
}

fn printed(value: f64) -> String {
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A band that may play a part.
#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    pub about: &'a BandInfo,
    /// The name of its file without its ending, which says the part of a file of one band, as in `red.tif`.
    pub file_name: Option<&'a str>,
    pub is_alone: bool,
    /// The part that a person said that it plays.
    pub kept: Option<Part>,
}

/// How a band was found to play a part, from the surest way on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sign {
    Kept,
    Role,
    Wavelength,
    Name,
}

/// The band that plays a part, as far as it can be found.
#[derive(Debug, Clone, PartialEq)]
pub enum Choice {
    /// Its place among the candidates, and how it was found.
    Found(usize, Sign),
    /// Their places, when as sure a sign names each of them.
    Several(Vec<usize>),
    Missing,
}

/// The part that a band plays as far as it says so itself, and how that was found.
pub fn part_of(candidate: &Candidate) -> Option<(Part, Sign)> {
    if let Some(part) = candidate.kept {
        return Some((part, Sign::Kept));
    }
    let about = candidate.about;
    let role = (about.role.as_deref())
        .and_then(|role| Part::ALL.into_iter().find(|part| part.role() == role));
    if let Some(part) = role {
        return Some((part, Sign::Role));
    }
    if let Some(part) = about.wavelength.and_then(Part::at) {
        return Some((part, Sign::Wavelength));
    }
    let name = (about.name.as_deref()).and_then(Part::named);
    let file = (candidate.file_name.filter(|_| candidate.is_alone)).and_then(Part::named);
    name.or(file).map(|part| (part, Sign::Name))
}

/// For each part that an index reads, the band that plays it: by the surest sign that any band gives for it, and among several
/// with wavelengths, the one nearest to the middle of the part.
pub fn choose(index: Index, candidates: &[Candidate]) -> Vec<(Part, Choice)> {
    let found: Vec<Option<(Part, Sign)>> = candidates.iter().map(part_of).collect();
    index
        .parts()
        .iter()
        .map(|&part| {
            let signs = found.iter().flatten().filter(|(it, _)| *it == part);
            let Some(surest) = signs.map(|(_, sign)| *sign).min() else {
                return (part, Choice::Missing);
            };
            let places: Vec<usize> = (found.iter().enumerate())
                .filter(|(_, it)| *it == &Some((part, surest)))
                .map(|(place, _)| place)
                .collect();
            let choice = match places[..] {
                [place] => Choice::Found(place, surest),
                _ if surest == Sign::Wavelength => {
                    let off = |place: &usize| {
                        let wavelength = candidates[*place].about.wavelength.unwrap_or(f64::NAN);
                        (wavelength - part.middle()).abs()
                    };
                    let nearest = places
                        .iter()
                        .min_by(|one, other| off(one).total_cmp(&off(other)));
                    Choice::Found(*nearest.unwrap_or(&places[0]), surest)
                }
                _ => Choice::Several(places),
            };
            (part, choice)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formula::Formula;

    fn band(name: Option<&str>, role: Option<&str>, wavelength: Option<f64>) -> BandInfo {
        BandInfo {
            data_type: "Float32".into(),
            name: name.map(str::to_owned),
            role: role.map(str::to_owned),
            wavelength,
            palette: None,
            nodata: None,
            block_size: (256, 256),
            overviews: 0,
            unit: None,
            unit_of_crs: None,
            conversion: (1.0, 0.0),
        }
    }

    fn alone(about: &BandInfo) -> Candidate<'_> {
        Candidate {
            about,
            file_name: None,
            is_alone: false,
            kept: None,
        }
    }

    #[test]
    fn names_say_a_part_by_their_words_and_never_by_numbers() {
        let cases = [
            ("NIR", Some(Part::NearInfrared)),
            ("Near-Infrared", Some(Part::NearInfrared)),
            ("near infrared (842 nm)", Some(Part::NearInfrared)),
            ("RedEdge", Some(Part::RedEdge)),
            ("red edge", Some(Part::RedEdge)),
            ("Red_Edge", Some(Part::RedEdge)),
            ("red", Some(Part::Red)),
            ("S2_red", Some(Part::Red)),
            ("Green band", Some(Part::Green)),
            ("BLUE", Some(Part::Blue)),
            ("B04", None),
            ("B8A", None),
            ("redness", None),
            ("red and green", None),
            ("", None),
        ];
        for (name, part) in cases {
            assert_eq!(Part::named(name), part, "{name}");
        }
    }

    #[test]
    fn a_wavelength_is_the_nearest_part_whose_range_holds_it() {
        // The bands of Sentinel-2, then a MicaSense camera's red edge, and what lies beyond them all.
        let cases = [
            (0.443, None),
            (0.490, Some(Part::Blue)),
            (0.560, Some(Part::Green)),
            (0.665, Some(Part::Red)),
            (0.705, Some(Part::RedEdge)),
            (0.740, Some(Part::RedEdge)),
            (0.783, Some(Part::NearInfrared)),
            (0.842, Some(Part::NearInfrared)),
            (0.865, Some(Part::NearInfrared)),
            (0.717, Some(Part::RedEdge)),
            (1.610, None),
        ];
        for (wavelength, part) in cases {
            assert_eq!(Part::at(wavelength), part, "{wavelength}");
        }
    }

    #[test]
    fn a_part_is_found_by_the_surest_sign_that_any_band_gives() {
        // A band that says "NIR" in its role beats one named so, and one a person chose beats both.
        let named = band(Some("nir"), None, None);
        let role = band(None, Some("NIR"), None);
        let red = band(Some("Red"), None, None);
        let mut candidates = vec![alone(&named), alone(&role), alone(&red)];
        let chosen = choose(Index::Ndvi, &candidates);
        assert_eq!(
            chosen,
            [
                (Part::NearInfrared, Choice::Found(1, Sign::Role)),
                (Part::Red, Choice::Found(2, Sign::Name)),
            ]
        );
        candidates[0].kept = Some(Part::NearInfrared);
        assert_eq!(
            choose(Index::Ndvi, &candidates)[0].1,
            Choice::Found(0, Sign::Kept)
        );

        // Two that are as sure are both offered; among wavelengths, the nearest to the middle wins.
        let other = band(None, Some("NIR"), None);
        let candidates = [alone(&role), alone(&other), alone(&red)];
        assert_eq!(
            choose(Index::Ndvi, &candidates)[0].1,
            Choice::Several(vec![0, 1])
        );
        let (b7, b8, b8a) = (
            band(None, None, Some(0.783)),
            band(None, None, Some(0.842)),
            band(None, None, Some(0.865)),
        );
        let candidates = [alone(&b7), alone(&b8a), alone(&b8), alone(&red)];
        assert_eq!(
            choose(Index::Ndvi, &candidates)[0].1,
            Choice::Found(2, Sign::Wavelength)
        );
        assert_eq!(choose(Index::Ndre, &candidates)[1].1, Choice::Missing);

        // A file of one band says its part by its name, but a file of several does not say it for each.
        let plain = band(None, None, None);
        let file = |is_alone| Candidate {
            about: &plain,
            file_name: Some("T32_B04_red"),
            is_alone,
            kept: None,
        };
        assert_eq!(part_of(&file(true)), Some((Part::Red, Sign::Name)));
        assert_eq!(part_of(&file(false)), None);
    }

    #[test]
    fn each_index_reads_its_parts_and_only_those() {
        for index in Index::ALL {
            let text = index.formula(|part| format!("\"{}@1\"", part.word()), 1.0);
            let formula = Formula::parse(&text).unwrap();
            let names: Vec<&str> = Part::ALL.iter().map(|part| part.word()).collect();
            let used: Vec<Part> = (formula.uses(&names).unwrap().iter())
                .map(|&place| Part::ALL[place])
                .collect();
            let mut wanted = index.parts().to_vec();
            wanted.sort();
            let mut used = used;
            used.sort();
            assert_eq!(used, wanted, "{}", index.name());
            assert_eq!(Index::of_word(index.word()), Some(index));
            assert_eq!(Index::of_word(index.name()), Some(index));
        }
    }

    #[test]
    fn only_indices_of_reflectance_take_the_factor() {
        let band = |part: Part| part.word().to_owned();
        assert_eq!(
            Index::Ndvi.formula(band, 0.0001),
            "(nir - red) / (nir + red)"
        );
        assert_eq!(
            Index::Savi.formula(band, 0.0001),
            "1.5 * ((nir * 0.0001) - (red * 0.0001)) / ((nir * 0.0001) + (red * 0.0001) + 0.5)"
        );
        assert_eq!(
            Index::Evi.formula(band, 1.0),
            "2.5 * (nir - red) / (nir + 6 * red - 7.5 * blue + 1)"
        );
    }
}
