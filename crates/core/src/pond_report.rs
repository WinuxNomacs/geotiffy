//! The report of the job "Find standing water": a map of the ponds with their numbers, what was set, a table for each group, the
//! places for ice, what nobody has seen from above, and what was seen on site. It is a [`Report`], which a writer turns into a file.

use crate::error::Result;
use crate::flow::{Holding, Pond, PondPlace};
use crate::job::OnProgress;
use crate::made_by::today;

use crate::map_picture::{Drawn, draw_map};
use crate::measures::Measures;
use crate::placed::{Affine, Area, PlacedRaster};
use crate::pond_checks::{PondCheck, PondState};
use crate::pond_picture::PondPicture;
use crate::rainfall::{AfterRain, RainedPond, Runoff};
use crate::raster::Raster;
use crate::relief::Light;
use crate::report::{Block, Dot, Figure, Report, ReportTable, grouped};
use crate::standing_water::{RainSurface, StandingWater};
use crate::stockpiles::count_text;
use crate::style::{Colours, Style};

/// The most pixels of the map along a side.
const MAP_SIDE: usize = 1100;
/// So many ponds have their number on the map, those that hold the most.
const MOST_NUMBERS: usize = 60;
/// A pond counts as not seen when more than this of it lies under trees or at the edge of the survey.
const MOSTLY: f64 = 0.5;
/// Water is darkest from this depth on, in metres.
const DARKEST: f64 = 0.3;
const SHALLOW: [f64; 3] = [150.0, 200.0, 245.0];
const DEEP: [f64; 3] = [15.0, 50.0, 110.0];
const ON_PATH: [u8; 3] = [240, 150, 20];

/// What the report is asked for.
#[derive(Default)]
pub struct PondReport<'a> {
    /// The rain that fell. `None` shows every pond full.
    pub after: Option<&'a AfterRain>,
    /// What was seen on site at each pond, in their order, for as many as it has.
    pub checks: &'a [Option<PondCheck>],
    /// How many places that were looked at on site hold no pond of this survey.
    pub lost: usize,
    /// At how many places water was said to leave.
    pub drains: usize,
    /// A picture of the site in colour, which the map shows under the water. Without one it shows the surface in grey.
    pub picture: Option<&'a Raster>,
    /// What the report shows sizes in: metric, unless it says otherwise.
    pub units: Option<Measures>,
}

/// One pond as the tables say it.
struct Told<'a> {
    pond: &'a Pond,
    now: RainedPond,
    check: Option<&'a PondCheck>,
}

impl Told<'_> {
    fn state(&self) -> PondState {
        self.check.map_or(PondState::NotChecked, |it| it.state)
    }

    fn is_there(&self) -> bool {
        self.state() != PondState::NotThere
    }

    fn on_path(&self) -> bool {
        self.check.is_some_and(|it| it.on_path)
    }
}

impl RainSurface {
    /// The report of the ponds of this surface. `water` and `runoff` are those of it.
    pub fn pond_report(
        &self,
        water: &StandingWater,
        runoff: &Runoff,
        asked: &PondReport,
        on_progress: OnProgress,
    ) -> Result<Report> {
        let units = asked.units.unwrap_or_default();
        let in_metres = water.in_metres();
        let (depth, rain) = (units.depth(), units.rain());
        let depth_text =
            |height: f64| format!("{:.1} {}", depth.of(height * self.unit), depth.name);
        let (square, cubic) = match in_metres {
            true => (units.area(), units.water()),
            false => units.of_results(false),
        };
        let size_text = |value: f64, unit: crate::measures::Unit| {
            let count = unit.of(value);
            let decimals = usize::from(count > 0.0 && count < 10.0);
            format!("{} {}", grouped(count, decimals), unit.name)
        };
        // What was typed, to the hundredth.
        let limit =
            |count: f64, unit: &str| format!("{} {unit}", plain((count * 100.0).round() / 100.0));
        let area_text = |area: f64| size_text(area, square);
        let water_text = |volume: f64| size_text(volume, cubic);
        let name = (self.info.path.file_name()).map_or_else(
            || self.info.path.display().to_string(),
            |it| it.to_string_lossy().into_owned(),
        );
        let told: Vec<Told> = (water.ponds().iter().enumerate())
            .map(|(index, pond)| Told {
                pond,
                now: match asked.after {
                    Some(after) => after.ponds[index],
                    None => RainedPond {
                        volume: pond.volume,
                        share: 1.0,
                        depth: pond.depth,
                        area: pond.area,
                    },
                },
                check: asked.checks.get(index).and_then(Option::as_ref),
            })
            .collect();
        let there: Vec<&Told> = told.iter().filter(|it| it.is_there()).collect();
        let stands: f64 = there.iter().map(|it| it.now.volume).sum();

        let mut blocks = vec![Block::Text(format!(
            "Where rain stands on the surface {name}, band {}: {}. Made with Geotiffy {} on {}.",
            self.band,
            match there.len() {
                0 => "no place holds water".to_owned(),
                count => format!(
                    "{} with {} of water",
                    count_text(count, "pond", "ponds"),
                    water_text(stands)
                ),
            },
            env!("CARGO_PKG_VERSION"),
            today()
        ))];
        blocks.push(Block::Text(
            "This is a look at the shape of the ground, and no study of its drainage. It is found from the heights of a survey from the air, with trees taken off and buildings kept: drains, pipes and gaps that the survey does not show are not in it unless they were set by hand, and it says where water ends up, not how long that takes.".into(),
        ));
        let mut set = match asked.after {
            None => "Every low spot is shown full, which is the most that can stand.".to_owned(),
            Some(after) => {
                let mut text = format!(
                    "After {} {} of rain, all at once",
                    plain((rain.of(after.rain.depth) * 100.0).round() / 100.0),
                    rain.name
                );
                if after.rain.soaks > 0.0 {
                    text += &format!(
                        ", of which {:.0} % soaks into soft ground, which is an estimate",
                        after.rain.soaks * 100.0
                    );
                }
                let gone: f64 = (told.iter().filter(|it| !it.is_there()))
                    .map(|it| it.now.volume)
                    .sum();
                text += &format!(
                    ": {} fell, {} stand in the ponds",
                    water_text(after.fell),
                    water_text(after.stands - gone)
                );
                for (what, volume) in [
                    ("soaked in", after.soaked),
                    ("stand in smaller hollows", after.elsewhere + gone),
                    ("ran off", after.left),
                ] {
                    if volume > 0.0 {
                        text += &format!(", {} {what}", water_text(volume));
                    }
                }
                text + "."
            }
        };
        if asked.drains > 0 {
            set += &format!(
                " Water leaves at {} that {} set by hand.",
                count_text(asked.drains, "place", "places"),
                if asked.drains == 1 { "was" } else { "were" }
            );
        }
        set += &format!(
            " Hollows less deep than {} or smaller than {} are left out{}.",
            limit(depth.of(water.least.depth * self.unit), depth.name),
            limit(square.of(water.least.area), square.name),
            match water.smaller() {
                0 => String::new(),
                smaller => format!(": {}", count_text(smaller, "of them", "of them")),
            }
        );
        blocks.push(Block::Text(set));
        if told.is_empty() {
            return Ok(Report {
                title: format!("Standing water: {name}"),
                blocks,
            });
        }
        blocks.push(Block::Figure(self.map(
            (water, runoff, asked),
            &told,
            &name,
            on_progress,
        )?));

        let held = |it: &Told| match it.pond.held_by {
            Some(Holding::Step(height)) => {
                format!("an edge {} high", depth_text(height / self.unit))
            }
            Some(Holding::Rise(_)) => "ground that rises gently".to_owned(),
            None => "not known".to_owned(),
        };
        let on_site = |it: &Told| {
            let mut said = Vec::new();
            match it.state() {
                PondState::Confirmed => said.push("confirmed"),
                PondState::NotThere => said.push("not there"),
                PondState::NotChecked => {}
            }
            if it.on_path() {
                said.push("on a path");
            }
            said.join(", ")
        };
        let measured =
            |it: &Told| (it.check.and_then(|it| it.measured)).map_or(String::new(), depth_text);
        let note = |it: &Told| {
            it.check
                .map_or(String::new(), |it| it.note.trim().to_owned())
        };
        let is_unseen = |it: &Told| it.pond.unseen > MOSTLY;
        for (place, title) in [
            (PondPlace::Ground, "On the ground"),
            (PondPlace::AgainstBuilding, "Against a building"),
            (PondPlace::Roof, "On a roof"),
        ] {
            let mut group: Vec<&&Told> =
                (there.iter()).filter(|it| it.pond.place == place).collect();
            if group.is_empty() {
                continue;
            }
            group.sort_by_key(|it| is_unseen(it));
            let mut titles = vec!["Pond", "Depth", "Measured on site", "Area", "Water"];
            if asked.after.is_some() {
                titles.push("Full");
            }
            titles.extend(["Held by", "Seen from above", "On site", "Note"]);
            let rows = group.iter().map(|it| {
                let mut row = vec![
                    it.pond.number.to_string(),
                    depth_text(it.now.depth),
                    measured(it),
                    area_text(it.now.area),
                    water_text(it.now.volume),
                ];
                if asked.after.is_some() {
                    row.push(format!("{:.0} %", it.now.share * 100.0));
                }
                row.extend([
                    held(it),
                    match is_unseen(it) {
                        true => "mostly not".to_owned(),
                        false => "yes".to_owned(),
                    },
                    on_site(it),
                    note(it),
                ]);
                row
            });
            blocks.push(Block::Heading(format!("{title} ({})", group.len())));
            blocks.push(Block::Table(ReportTable {
                titles: titles.into_iter().map(str::to_owned).collect(),
                rows: rows.collect(),
            }));
        }

        let on_paths: Vec<&&Told> = there.iter().filter(|it| it.on_path()).collect();
        if !on_paths.is_empty() {
            blocks.push(Block::Heading("Places for ice".into()));
            blocks.push(Block::Text(
                "These ponds lie where people walk, so that their water is a danger when it freezes. An edge that holds one is a place to trip as well.".into(),
            ));
            let rows = on_paths.iter().map(|it| {
                vec![
                    it.pond.number.to_string(),
                    match it.check.and_then(|it| it.measured) {
                        Some(depth) => format!("{}, measured on site", depth_text(depth)),
                        None => depth_text(it.now.depth),
                    },
                    area_text(it.now.area),
                    match it.pond.held_by {
                        Some(Holding::Step(_)) => format!("{}: a place to trip", held(it)),
                        _ => held(it),
                    },
                    note(it),
                ]
            });
            blocks.push(Block::Table(ReportTable {
                titles: ["Pond", "Depth", "Area", "Held by", "Note"]
                    .map(str::to_owned)
                    .into(),
                rows: rows.collect(),
            }));
        }

        let unseen: Vec<&&Told> = there.iter().filter(|it| is_unseen(it)).collect();
        if !unseen.is_empty() {
            let of_them: f64 = unseen.iter().map(|it| it.now.volume).sum();
            let share = match stands > 0.0 {
                true => format!(", with {:.0} % of the water", of_them / stands * 100.0),
                false => String::new(),
            };
            blocks.push(Block::Heading("Not seen from above".into()));
            blocks.push(Block::Text(format!(
                "{} of the {} {} mostly under trees or at the edge of the survey{share}. Nobody has seen the ground there, so {} partly a guess, and {} a look on site. On the map they are hatched.",
                unseen.len(),
                there.len(),
                if unseen.len() == 1 { "lies" } else { "lie" },
                if unseen.len() == 1 { "it is" } else { "they are" },
                if unseen.len() == 1 { "needs" } else { "need" },
            )));
        }

        let gone: Vec<&Told> = told.iter().filter(|it| !it.is_there()).collect();
        if !gone.is_empty() || asked.lost > 0 {
            blocks.push(Block::Heading("Looked for on site, and not there".into()));
        }
        if !gone.is_empty() {
            blocks.push(Block::Text(
                "The survey shows a hollow at these places, and no water was found there. They are not counted above, and the map shows them without water.".into(),
            ));
            let rows = gone.iter().map(|it| {
                vec![
                    it.pond.number.to_string(),
                    depth_text(it.pond.depth),
                    area_text(it.pond.area),
                    held(it),
                    note(it),
                ]
            });
            blocks.push(Block::Table(ReportTable {
                titles: [
                    "Pond",
                    "Depth when full",
                    "Area when full",
                    "Held by",
                    "Note",
                ]
                .map(str::to_owned)
                .into(),
                rows: rows.collect(),
            }));
        }
        if asked.lost > 0 {
            blocks.push(Block::Text(format!(
                "{} that {} looked at on site {} no pond of this survey, and {} not in this report.",
                count_text(asked.lost, "place", "places"),
                if asked.lost == 1 { "was" } else { "were" },
                if asked.lost == 1 { "holds" } else { "hold" },
                if asked.lost == 1 { "is" } else { "are" },
            )));
        }
        Ok(Report {
            title: format!("Standing water: {name}"),
            blocks,
        })
    }

    /// The map: the water in blues by its depth, over the picture of the site or the surface in grey, with the numbers of the ponds.
    fn map(
        &self,
        (water, runoff, asked): (&StandingWater, &Runoff, &PondReport),
        told: &[Told],
        name: &str,
        on_progress: OnProgress,
    ) -> Result<Figure> {
        let cells = self.picture(water, runoff, None, MAP_SIDE, on_progress)?;
        let depths = match asked.after {
            Some(after) => cells.after(after),
            None => cells.when_full(runoff),
        };
        let mut rgba = self
            .under(&cells, asked.picture)
            .unwrap_or_else(|| vec![235; cells.width * cells.height * 4]);
        let width = cells.width;
        for (index, depth) in depths.iter().enumerate() {
            if depth.is_nan() || !told[cells.ponds[index] as usize - 1].is_there() {
                continue;
            }
            let (column, row) = (index % width, index / width);
            let is_hatch = cells.unseen[index] && (column + row) % 6 < 2;
            let deep = (f64::from(*depth) * self.unit / DARKEST)
                .clamp(0.0, 1.0)
                .sqrt();
            let pixel = &mut rgba[index * 4..index * 4 + 4];
            for (channel, (shallow, darkest)) in SHALLOW.into_iter().zip(DEEP).enumerate() {
                let blue = match is_hatch {
                    true => 240.0,
                    false => shallow + (darkest - shallow) * deep,
                };
                pixel[channel] = (f64::from(pixel[channel]) * 0.15 + blue * 0.85).round() as u8;
            }
            pixel[3] = 255;
        }
        let to_pixels = Affine(cells.transform).inverse();
        let place = |pond: &Pond| to_pixels.as_ref().map(|it| it.apply(pond.deepest));
        let there = || told.iter().filter(|it| it.is_there());
        let labels = there()
            .take(MOST_NUMBERS)
            .filter_map(|it| Some((it.pond.number.to_string(), place(it.pond)?)));
        let dots = there().filter(|it| it.on_path()).filter_map(|it| {
            Some(Dot {
                place: place(it.pond)?,
                colour: ON_PATH,
            })
        });
        let dots: Vec<Dot> = dots.collect();
        let mut caption = format!(
            "The ponds of {name}, {}. Darker is deeper, and darkest from {:.0} {} on.",
            match asked.after {
                Some(_) => "after the rain",
                None => "each full",
            },
            asked.units.unwrap_or_default().depth().of(DARKEST),
            asked.units.unwrap_or_default().depth().name,
        );
        if there().count() > MOST_NUMBERS {
            caption += &format!(" The {MOST_NUMBERS} that hold the most have their numbers.");
        }
        if !dots.is_empty() {
            caption += " A dot marks a pond on a path.";
        }
        Ok(Figure {
            picture: crate::picture::Picture {
                width,
                height: cells.height,
                rgba,
            },
            outlines: Vec::new(),
            dots,
            labels: labels.collect(),
            caption,
        })
    }

    /// What the map shows under the water, on the cells of a picture of the ponds: the picture of the site, or else the surface in
    /// grey. `None` where the survey lies askew, or where that cannot be drawn.
    fn under(&self, cells: &PondPicture, picture: Option<&Raster>) -> Option<Vec<u8>> {
        let [west, across, x_down, north, y_across, down] = cells.transform;
        if x_down != 0.0 || y_across != 0.0 || across <= 0.0 || down >= 0.0 {
            return None;
        }
        let area = Area {
            west,
            south: north + down * cells.height as f64,
            east: west + across * cells.width as f64,
            north,
        };
        let crs = self.info.crs.as_ref();
        let (raster, style): (Raster, Style) = match picture {
            Some(picture) => (picture.again().ok()?, picture.first_style().ok()?),
            None => {
                let surface =
                    Raster::open_layer(&self.info.path, self.info.layer.as_deref()).ok()?;
                let relief = Colours::Relief {
                    band: self.band,
                    light: Light::USUAL,
                };
                (surface, relief.into())
            }
        };
        let placed = PlacedRaster::new(raster, crs).ok()?;
        let style = placed.find_ranges(&style, area).unwrap_or(style);
        let layer = Drawn::Raster {
            raster: &placed,
            style: &style,
            opacity: 1.0,
            shade: None,
        };
        let drawing = draw_map(&[layer], area, cells.width, cells.height).ok()?;
        let mut rgba = drawing.picture.rgba;
        // Paler, so that the water stands out, and white where there is nothing.
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let opacity = f64::from(pixel[3]) / 255.0;
            for channel in &mut pixel[..3] {
                let shown = f64::from(*channel) * opacity + 255.0 * (1.0 - opacity);
                *channel = (shown * 0.7 + 255.0 * 0.3).round() as u8;
            }
            pixel[3] = 255;
        }
        Some(rgba)
    }
}

/// Without the digits that come only from binary numbers.
fn plain(number: f64) -> String {
    crate::identify::number_text((number * 1e6).round() / 1e6)
}
