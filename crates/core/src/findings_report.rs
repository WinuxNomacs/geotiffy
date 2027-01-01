//! The report of findings, for whoever has to act on them: how many there are of each level, a map with their numbers, a list,
//! and then each finding with its photos. It is a [`Report`], which a writer turns into a file. And the findings as a table of
//! text, for a spreadsheet.
//!
//! A photo goes into the report as its pixels alone: where it was taken, the camera and all else that it holds stay behind.

use std::fs::File;
use std::io::Write as _;
use std::path::Path;

use crate::crs::{Crs, convert_points};
use crate::error::{Error, Result};
use crate::findings::{Finding, FindingState, Findings, LimitIs, MeasuredBy, plain_name};
use crate::made_by::today;
use crate::map_picture::{Drawn, draw_map};
use crate::new_file::NewFile;
use crate::photos::{photo_facts, photo_folder, photo_picture};
use crate::picture::{Picture, lossy};
use crate::placed::{Area, PlacedRaster};
use crate::raster::Raster;
use crate::report::{Block, Dot, Figure, Photo, Report, ReportTable};

/// The most pixels of the map along a side.
const MAP_SIDE: usize = 1000;
/// The most pixels of a photo along a side, which is enough for half a page of paper.
const PHOTO_SIDE: usize = 1400;
const PHOTO_QUALITY: u8 = 85;
/// Around the findings on the map, as a share of what they span.
const MARGIN: f64 = 0.08;

/// How many findings a page of the printed report holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PerPage {
    /// Each finding on a page of its own.
    One,
    Two,
    /// As many as fit. A finding that says so still begins a new page.
    #[default]
    AsFit,
}

impl PerPage {
    pub const ALL: [PerPage; 3] = [PerPage::AsFit, PerPage::One, PerPage::Two];

    /// As scripts name it.
    pub fn name(self) -> &'static str {
        match self {
            PerPage::One => "1",
            PerPage::Two => "2",
            PerPage::AsFit => "fit",
        }
    }

    pub fn named(name: &str) -> Option<PerPage> {
        let name = name.trim().to_lowercase();
        PerPage::ALL.into_iter().find(|it| it.name() == name)
    }

    /// How high a photo of a finding with so many of them is on paper at most, in millimetres: so that two findings with a
    /// row of photos fit a page of A4 or Letter, or one finding with two rows.
    fn tallest_photo(self, photos: usize) -> u16 {
        match (self, photos) {
            (PerPage::One, 0 | 1) => 110,
            (PerPage::One | PerPage::AsFit, _) => 70,
            (PerPage::Two, _) => 45,
        }
    }
}

/// What the report is asked for.
#[derive(Default)]
pub struct FindingsReport<'a> {
    /// What stands at its top. Nothing for "Findings".
    pub title: &'a str,
    /// The file of the findings, beside which their photos are. Without it the photos are only named.
    pub file: Option<&'a Path>,
    /// What the map shows under the numbers: a picture of the site, or its surface. Without it they stand on white.
    pub under: Option<&'a Raster>,
    pub per_page: PerPage,
}

impl Findings {
    /// The colour of a finding, as red, green and blue: the more serious, the redder, and what is done with is grey or green.
    pub fn colour(&self, finding: &Finding) -> [u8; 3] {
        match finding.state {
            FindingState::Fixed => [110, 110, 110],
            FindingState::CheckedAgain => [40, 130, 75],
            FindingState::Open => {
                let levels = self.levels();
                let level = finding.level.as_ref();
                let Some(index) = level.and_then(|level| levels.iter().position(|it| it == level))
                else {
                    return [70, 100, 150];
                };
                let share = match levels.len() {
                    0 | 1 => 1.0,
                    count => index as f32 / (count - 1) as f32,
                };
                let between = |from: f32, to: f32| (from + (to - from) * share) as u8;
                [
                    between(215.0, 190.0),
                    between(150.0, 30.0),
                    between(20.0, 40.0),
                ]
            }
        }
    }

    /// The report of these findings.
    pub fn report(&self, asked: &FindingsReport) -> Result<Report> {
        let all = self.all();
        let title = match asked.title.trim() {
            "" => "Findings",
            title => title,
        };
        let count = |state: FindingState| all.iter().filter(|it| it.state == state).count();
        let mut first = match all.len() {
            0 => "There are no findings".to_owned(),
            1 => "1 finding".to_owned(),
            count => format!("{count} findings"),
        };
        if !all.is_empty() {
            let states =
                FindingState::ALL.map(|state| format!("{} {}", count(state), state.name()));
            first += &format!(": {}", states.join(", "));
        }
        if let Some(name) = asked.file.and_then(Path::file_name) {
            first += &format!(", of {}", name.to_string_lossy());
        }
        first += &format!(
            ". Made with Geotiffy {} on {}.",
            env!("CARGO_PKG_VERSION"),
            today()
        );
        let mut blocks = vec![Block::Text(first)];
        let survey = self.survey();
        let facts = [
            ("Surveyed on", &survey.surveyed),
            ("Equipment", &survey.equipment),
            ("Conditions", &survey.conditions),
        ];
        let facts: Vec<Vec<String>> = (facts.iter().filter(|(_, text)| !text.is_empty()))
            .map(|(name, text)| vec![(*name).to_owned(), (*text).clone()])
            .collect();
        if !facts.is_empty() {
            blocks.push(Block::Heading("The survey".into()));
            blocks.push(Block::Table(ReportTable {
                titles: vec!["".into(), "".into()],
                rows: facts,
            }));
        }
        if all.is_empty() {
            return Ok(Report {
                title: title.to_owned(),
                blocks,
            });
        }
        blocks.push(Block::Heading("How serious".into()));
        blocks.push(Block::Table(self.by_level()));
        if let Some(map) = self.map(asked)? {
            blocks.push(Block::Heading("Where they are".into()));
            blocks.push(Block::Figure(map));
        }
        blocks.push(Block::Heading("All findings".into()));
        blocks.push(Block::Table(self.list()));

        let mut on_page = 0;
        for (index, finding) in all.iter().enumerate() {
            let full = match asked.per_page {
                PerPage::One => on_page >= 1,
                PerPage::Two => on_page >= 2,
                PerPage::AsFit => false,
            };
            // The first one begins the pages of the findings, after those of the summary.
            if index == 0 || full || finding.new_page {
                blocks.push(Block::NewPage);
                on_page = 0;
            }
            on_page += 1;
            blocks.push(Block::Together(self.one(index, finding, asked)));
        }
        Ok(Report {
            title: title.to_owned(),
            blocks,
        })
    }

    /// How many findings each level has, the most serious first, by their state.
    fn by_level(&self) -> ReportTable {
        let mut titles = vec!["How serious".to_owned()];
        titles.extend(FindingState::ALL.map(|state| capital(state.name())));
        titles.push("All".into());
        let levels = self.levels().iter().rev().map(Some).chain([None]);
        let row = |name: String, of: &dyn Fn(&Finding) -> bool| {
            let counts = FindingState::ALL.map(|state| {
                let these = self.all().iter().filter(|it| it.state == state && of(it));
                these.count()
            });
            let mut row = vec![name];
            row.extend(counts.map(|count| count.to_string()));
            row.push(counts.iter().sum::<usize>().to_string());
            (row, counts.iter().sum::<usize>())
        };
        let mut rows = Vec::new();
        for level in levels {
            let name = level.cloned().unwrap_or_else(|| "Not said".to_owned());
            let (cells, count) = row(name, &|it| it.level.as_ref() == level);
            if count > 0 || level.is_some() {
                rows.push(cells);
            }
        }
        rows.push(row("All".into(), &|_| true).0);
        ReportTable { titles, rows }
    }

    /// Every finding in a row.
    fn list(&self) -> ReportTable {
        let titles = [
            "No.",
            "Finding",
            "How serious",
            "State",
            "What to do",
            "Who does it",
            "Measured",
        ];
        let rows = self.all().iter().enumerate().map(|(index, finding)| {
            vec![
                (index + 1).to_string(),
                finding.title.clone(),
                finding.level.clone().unwrap_or_default(),
                capital(finding.state.name()),
                finding.to_do.clone(),
                finding.who.clone(),
                measured_text(finding).unwrap_or_default(),
            ]
        });
        ReportTable {
            titles: titles.map(str::to_owned).to_vec(),
            rows: rows.collect(),
        }
    }

    /// One finding: its number and title, what is known of it, its note and its photos.
    fn one(&self, index: usize, finding: &Finding, asked: &FindingsReport) -> Vec<Block> {
        let heading = Block::Subheading(format!("{}. {}", index + 1, finding.title));
        let mut blocks = Vec::new();
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut row = |name: &str, text: String| {
            if !text.is_empty() {
                rows.push(vec![name.to_owned(), text]);
            }
        };
        row("How serious", finding.level.clone().unwrap_or_default());
        row("State", capital(finding.state.name()));
        row("Kind", finding.kind.clone());
        row("What to do", finding.to_do.clone());
        row("Who does it", finding.who.clone());
        row("Measured", measured_text(finding).unwrap_or_default());
        row("Limit from", finding.limit_from.clone());
        row("Found on", finding.found.clone());
        blocks.push(Block::Table(ReportTable {
            titles: vec!["".into(), "".into()],
            rows,
        }));
        if !finding.note.is_empty() {
            blocks.push(Block::Text(finding.note.clone()));
        }
        let tallest = asked.per_page.tallest_photo(finding.photos.len());
        let mut photos = Vec::new();
        for name in &finding.photos {
            photos.push(match asked.file.map(|file| photo(file, name, tallest)) {
                Some(Ok(photo)) => Block::Photo(photo),
                Some(Err(error)) => Block::Text(format!("The photo {name} is not shown: {error}.")),
                None => Block::Text(format!("Photo: {name}")),
            });
        }
        // Two on a page have their photos beside what is known, since each has half a page and no more.
        match asked.per_page {
            PerPage::Two if !photos.is_empty() => vec![heading, Block::Beside(blocks, photos)],
            _ => {
                blocks.insert(0, heading);
                blocks.extend(photos);
                blocks
            }
        }
    }

    /// The findings as numbered dots, over what was given to lie under them.
    fn map(&self, asked: &FindingsReport) -> Result<Option<Figure>> {
        let Some(around) = Area::around(self.all().iter().map(|it| it.place)) else {
            return Ok(None);
        };
        let under = match asked.under {
            Some(raster) => Some(PlacedRaster::new(raster.again()?, self.crs())?),
            None => None,
        };
        let under = under.filter(PlacedRaster::has_position);
        let area = match &under {
            Some(under) => around.with(&under.extent()),
            None => around,
        };
        let area = area.with_a_size();
        let (wide, high) = (area.width() * MARGIN, area.height() * MARGIN);
        let area = Area {
            west: area.west - wide,
            east: area.east + wide,
            south: area.south - high,
            north: area.north + high,
        };
        let longest = area.width().max(area.height());
        let side =
            |length: f64| ((length / longest * MAP_SIDE as f64).round() as usize).max(MAP_SIDE / 4);
        let (width, height) = (side(area.width()), side(area.height()));
        let mut rgba = vec![255; width * height * 4];
        if let Some(under) = &under {
            let style = under.raster().first_style()?;
            let style = under.find_ranges(&style, area).unwrap_or(style);
            let layer = Drawn::Raster {
                raster: under,
                style: &style,
                opacity: 1.0,
                shade: None,
            };
            let drawn = draw_map(&[layer], area, width, height)?.picture.rgba;
            // A little paler, so that the numbers stand out, and white where there is nothing.
            for (pixel, drawn) in rgba
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(drawn.as_chunks::<4>().0)
            {
                let opacity = f64::from(drawn[3]) / 255.0;
                for channel in 0..3 {
                    let shown = f64::from(drawn[channel]) * opacity + 255.0 * (1.0 - opacity);
                    pixel[channel] = (shown * 0.8 + 255.0 * 0.2).round() as u8;
                }
            }
        }
        let place = |(x, y): (f64, f64)| {
            (
                (x - area.west) / area.width() * width as f64,
                (area.north - y) / area.height() * height as f64,
            )
        };
        let dots = self.all().iter().map(|finding| Dot {
            place: place(finding.place),
            colour: self.colour(finding),
        });
        let labels = (self.all().iter().enumerate())
            .map(|(index, finding)| ((index + 1).to_string(), place(finding.place)));
        let mut caption = "Each finding at its place, with its number.".to_owned();
        if asked.under.is_some() && under.is_none() {
            caption += " What was to lie under them has no place on a map, so they stand alone.";
        }
        caption +=
            " The redder a dot, the more serious. Grey is fixed, and green was checked again.";
        Ok(Some(Figure {
            picture: Picture {
                width,
                height,
                rgba,
            },
            outlines: Vec::new(),
            dots: dots.collect(),
            labels: labels.collect(),
            caption,
        }))
    }

    /// The findings as a table of text, with a comma between the cells: one row for each, under the names of the columns.
    /// The places are in the coordinates of the file and, where it says which those are, in degrees of WGS 84 as well.
    pub fn csv(&self) -> String {
        let places: Vec<(f64, f64)> = self.all().iter().map(|it| it.place).collect();
        let degrees = (self.crs().zip(Crs::from_epsg(4326).ok()))
            .and_then(|(own, wgs)| convert_points(own, &wgs, &places).ok())
            .unwrap_or_else(|| vec![None; places.len()]);
        let titles = [
            "number",
            "title",
            "kind",
            "level",
            "state",
            "to_do",
            "who",
            "measured",
            "unit",
            "measured_by",
            "limit",
            "limit_is",
            "limit_from",
            "passes",
            "found",
            "note",
            "x",
            "y",
            "longitude",
            "latitude",
            "photos",
        ];
        // The mark that tells a spreadsheet that the text is UTF-8.
        let mut text = String::from("\u{feff}");
        text += &titles.join(",");
        text += "\r\n";
        let number = |value: Option<f64>| value.map_or(String::new(), |it| it.to_string());
        for (index, (finding, degrees)) in self.all().iter().zip(degrees).enumerate() {
            let with_number = |text: &str, with: Option<f64>| match with {
                Some(_) => cell(text),
                None => String::new(),
            };
            let cells = [
                (index + 1).to_string(),
                cell(&finding.title),
                cell(&finding.kind),
                cell(finding.level.as_deref().unwrap_or_default()),
                cell(finding.state.name()),
                cell(&finding.to_do),
                cell(&finding.who),
                number(finding.measured),
                cell(&finding.unit),
                with_number(finding.measured_by.name(), finding.measured),
                number(finding.limit),
                with_number(finding.limit_is.name(), finding.limit),
                cell(&finding.limit_from),
                (finding.passes()).map_or(String::new(), |passes| {
                    if passes { "yes" } else { "no" }.to_owned()
                }),
                cell(&finding.found),
                cell(&finding.note),
                finding.place.0.to_string(),
                finding.place.1.to_string(),
                number(degrees.map(|it| it.0)),
                number(degrees.map(|it| it.1)),
                cell(&finding.photos.join("; ")),
            ];
            text += &cells.join(",");
            text += "\r\n";
        }
        text
    }

    /// Writes [`Findings::csv`] as a file, whose name ends in `.csv`. A failure leaves an existing one as it was.
    pub fn save_csv(&self, file: &Path, sources: &[&Path], overwrite: bool) -> Result<()> {
        let save = || {
            if !(file.extension()).is_some_and(|ending| ending.eq_ignore_ascii_case("csv")) {
                return Err(Error::new("its name must end in .csv"));
            }
            let new = NewFile::create(file, sources, overwrite)?;
            File::create_new(new.path())
                .and_then(|mut file| file.write_all(self.csv().as_bytes()))
                .map_err(|error| Error::new(error.to_string()))?;
            new.finish()
        };
        save()
            .map_err(|error: Error| error.context(format_args!("cannot write {}", file.display())))
    }
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

/// A measurement against its limit, as people read it: `3.5 in, on site; at most 2 in: fails`.
fn measured_text(finding: &Finding) -> Option<String> {
    let with_unit = |value: f64| match finding.unit.is_empty() {
        true => value.to_string(),
        false => format!("{value} {}", finding.unit),
    };
    let measured = finding.measured.map(|value| {
        let by = match finding.measured_by {
            MeasuredBy::Survey => "on the survey",
            MeasuredBy::Site => "on site",
        };
        format!("{}, {by}", with_unit(value))
    });
    let limit = finding.limit.map(|value| {
        let is = match finding.limit_is {
            LimitIs::AtMost => "at most",
            LimitIs::AtLeast => "at least",
        };
        format!("{is} {}", with_unit(value))
    });
    let passes = finding.passes().map(|passes| match passes {
        true => "passes",
        false => "fails",
    });
    match (measured, limit, passes) {
        (Some(measured), Some(limit), Some(passes)) => {
            Some(format!("{measured}; {limit}: {passes}"))
        }
        (Some(measured), _, _) => Some(measured),
        (None, Some(limit), _) => Some(format!("Not measured; {limit}")),
        (None, None, _) => None,
    }
}

/// A photo of a finding as the report holds it: upright, no larger than paper needs, and nothing but pixels.
fn photo(findings: &Path, name: &str, tallest: u16) -> Result<Photo> {
    let file = photo_folder(findings).join(plain_name(name)?);
    if !file.is_file() {
        return Err(Error::new("it is not in the folder of photos any more"));
    }
    let taken = photo_facts(&file)?.taken;
    let picture = photo_picture(&file, PHOTO_SIDE)?;
    // JPEG has no opacity: what is see-through in a PNG is white.
    let colours: Vec<u8> = (picture.rgba.as_chunks::<4>().0.iter())
        .flat_map(|[red, green, blue, opacity]| {
            let opacity = u32::from(*opacity);
            [red, green, blue]
                .map(|it| ((u32::from(*it) * opacity + 255 * (255 - opacity)) / 255) as u8)
        })
        .collect();
    let size = (picture.width, picture.height);
    let jpeg = lossy("JPEG", &colours, 3, size, PHOTO_QUALITY)?;
    let caption = match taken.is_empty() {
        true => name.to_owned(),
        false => format!("{name}, taken {taken}"),
    };
    Ok(Photo {
        jpeg,
        width: picture.width,
        height: picture.height,
        caption,
        tallest,
    })
}

/// A text as a cell of a table with commas. One that a spreadsheet would take for a formula begins with an apostrophe, so
/// that a title from a file never runs anything there.
fn cell(text: &str) -> String {
    let is_formula = text.starts_with(['=', '+', '-', '@', '\t', '\r']);
    let text = match is_formula {
        true => format!("'{text}"),
        false => text.to_owned(),
    };
    match text.contains([',', '"', '\n', '\r']) {
        true => format!("\"{}\"", text.replace('"', "\"\"")),
        false => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_keeps_commas_and_quotes_and_is_never_a_formula() {
        assert_eq!(cell("plain"), "plain");
        assert_eq!(cell("a, b"), "\"a, b\"");
        assert_eq!(cell("the \"gate\""), "\"the \"\"gate\"\"\"");
        assert_eq!(cell("two\nlines"), "\"two\nlines\"");
        assert_eq!(
            cell("=HYPERLINK(\"http://x\",\"y\")"),
            "\"'=HYPERLINK(\"\"http://x\"\",\"\"y\"\")\""
        );
        assert_eq!(
            [cell("+1"), cell("-1"), cell("@sum")],
            ["'+1", "'-1", "'@sum"]
        );
    }

    #[test]
    fn a_measurement_reads_with_its_limit_and_whether_it_passes() {
        let mut finding = Finding {
            measured: Some(3.5),
            unit: "in".into(),
            measured_by: MeasuredBy::Site,
            ..Finding::default()
        };
        assert_eq!(measured_text(&finding).unwrap(), "3.5 in, on site");
        finding.limit = Some(2.0);
        assert_eq!(
            measured_text(&finding).unwrap(),
            "3.5 in, on site; at most 2 in: fails"
        );
        finding.limit_is = LimitIs::AtLeast;
        finding.unit.clear();
        finding.measured_by = MeasuredBy::Survey;
        assert_eq!(
            measured_text(&finding).unwrap(),
            "3.5, on the survey; at least 2: passes"
        );
        finding.measured = None;
        assert_eq!(measured_text(&finding).unwrap(), "Not measured; at least 2");
        assert_eq!(measured_text(&Finding::default()), None);
    }
}
