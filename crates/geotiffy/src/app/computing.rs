//! The tools of the panel "Analyse" that compute a new file: formulas, tables of new values, the removal of small patches, the
//! shape of the ground, statistics around each pixel, what is not ground, colours, contours, polygons, lining up, and where
//! water runs.

use crate::app::keyboard::Following;
use eframe::egui::text::{CCursor, CCursorRange, LayoutJob};
use eframe::egui::{self, Ui};
use geotiffy_core::{
    Candidate as Signs, Channel, Choice, Colours, ContourLines, ContourOptions, Formula,
    GroundFilter, Index, Levels, Light, LineFile, LiveOf, Numbers, Part, Patches, Polygonize, Ramp,
    Reclassification, Row, Rule, Statistic, Style, Task, Terrain, Under, UniqueValues, choose,
};

use super::heights::{CONVERT, Mismatched};
use super::layers::{Action, note, warning};
use super::making::{
    Around, FlowMade, Maker, Making, Model, Recipe, field, lines_text, numbers_of, sized_field,
};
use super::panels;
use super::sizes::{self, Grid, Typed};
use super::sources::Candidate;
use super::styling::{band_name, choice, show_light};
use super::summing::{Shapes, Surveys};

/// What a formula can use: as it is listed, what it puts into the formula, and what it does.
const FUNCTIONS: [(&str, &str, &str); 30] = [
    (
        "if(test, then, else)",
        "if()",
        "One of two values. Only the one that is taken has to be there",
    ),
    (
        "ifmissing(a, other)",
        "ifmissing()",
        "Another value where there is no data",
    ),
    ("nodata", "nodata", "No value at all"),
    ("a AND b", " AND ", "1 when both are true, otherwise 0"),
    ("a OR b", " OR ", "1 when one is true, otherwise 0"),
    ("NOT a", "NOT ", "1 when it is not true, otherwise 0"),
    ("min(a, b, ...)", "min()", "The lowest"),
    ("max(a, b, ...)", "max()", "The highest"),
    (
        "mean(a, b, ...)",
        "mean()",
        "The mean of the values that have data",
    ),
    (
        "median(a, b, ...)",
        "median()",
        "The middle one of the values that have data",
    ),
    (
        "sum(a, b, ...)",
        "sum()",
        "The sum of the values that have data",
    ),
    (
        "stdev(a, b, ...)",
        "stdev()",
        "How far the values that have data lie from their mean",
    ),
    (
        "range(a, b, ...)",
        "range()",
        "The highest minus the lowest of the values that have data",
    ),
    (
        "count(a, b, ...)",
        "count()",
        "How many of the values have data",
    ),
    ("abs(a)", "abs()", "The value without its sign"),
    (
        "round(a, step)",
        "round()",
        "To whole numbers, or to multiples of the step",
    ),
    (
        "rescale(a, low, high, newlow, newhigh)",
        "rescale()",
        "Moves a range onto another one",
    ),
    (
        "sqrt(a)",
        "sqrt()",
        "The square root. No data for negative values",
    ),
    (
        "ln(a)",
        "ln()",
        "The natural logarithm. No data for values up to 0",
    ),
    (
        "log10(a)",
        "log10()",
        "The logarithm to base 10. No data for values up to 0",
    ),
    ("exp(a)", "exp()", "e to the power of the value"),
    ("sin(a)", "sin()", "Of an angle in radians"),
    ("cos(a)", "cos()", "Of an angle in radians"),
    ("tan(a)", "tan()", "Of an angle in radians"),
    ("asin(a)", "asin()", "The angle in radians"),
    ("acos(a)", "acos()", "The angle in radians"),
    ("atan(a)", "atan()", "The angle in radians"),
    (
        "atan2(y, x)",
        "atan2()",
        "The angle of a direction in radians",
    ),
    ("pi", "pi", "3.14159..."),
    ("a ^ b", "^", "To the power of"),
];

const TYPE_A_FORMULA: &str = "Type a formula, such as \"surface@1\" - \"ground@1\". The buttons put in the bands of the layers.";

/// What the user has typed for each of the tools.
pub struct Computing {
    formula: String,
    /// The index that the formula is made for, until it is changed by hand.
    index: Option<Index>,
    /// The formula as the index made it.
    generated: String,
    /// What the values are multiplied by to be reflectance, for the indices that need it.
    reflectance: String,
    /// From, up to and the new value.
    rows: Vec<[String; 3]>,
    keeps_others: bool,
    smallest: String,
    with_corners: bool,
    terrain: Terrain,
    /// In metres, as typed. Empty takes the eight pixels around.
    over: Typed,
    /// Kept while something else than the hillshade is chosen.
    light: Light,
    /// What "Around each pixel" works out.
    statistic: Statistic,
    /// In metres, as typed.
    within: Typed,
    /// What "What is not ground" is told, as typed: the widest building or tree and the height above the ground in metres, the
    /// steepest ground in percent, the cells in metres and what the slope adds. Empty takes the usual one.
    widest: Typed,
    steepest: String,
    above: Typed,
    cell: Typed,
    slope_adds: String,
    contours: ContourForm,
    /// The size in pixels below which polygons are left out. Empty keeps all.
    leave_out: String,
    areas: LineFile,
    /// The farthest shift to look for when lining up. Empty leaves it to the engine.
    farthest: Typed,
    /// The size in pixels below which areas of cut and fill are not numbered. Empty numbers all.
    smallest_area: String,
    /// What "Water flow" writes.
    flow_made: FlowMade,
    /// The least area that streams drain.
    stream_area: Typed,
    /// Whether a formula or the terrain becomes a live layer, and not a file.
    is_live: bool,
    pub making: Making,
}

/// The band of a layer that a tool works on.
#[derive(Clone, Copy)]
pub struct Chosen<'a, 'b> {
    pub raster: &'a Candidate<'b>,
    pub band: usize,
}

/// What the user has typed and chosen about contours.
pub struct ContourForm {
    /// Whether they are at equal distances, and not at the heights that are typed.
    has_equal_steps: bool,
    interval: String,
    base: String,
    heights: String,
    /// Whether every fifth is marked as an index line, and the length in metres, as typed, of the shortest ring kept.
    marks_index: bool,
    shortest_ring: Typed,
    lines: LineFile,
}

impl ContourForm {
    pub fn new(lines: LineFile) -> Self {
        ContourForm {
            has_equal_steps: true,
            interval: String::new(),
            base: String::new(),
            heights: String::new(),
            marks_index: false,
            shortest_ring: Typed::default(),
            lines,
        }
    }

    fn show_heights(&mut self, ui: &mut Ui, usual: Option<f64>) {
        let name = |has_equal_steps: bool| match has_equal_steps {
            true => "At equal distances",
            false => "At typed heights",
        };
        choice(ui, "Lines:", name(self.has_equal_steps), |ui| {
            for has_equal_steps in [true, false] {
                let text = name(has_equal_steps);
                ui.selectable_value(&mut self.has_equal_steps, has_equal_steps, text);
            }
        });
        if self.has_equal_steps {
            self.show_interval(ui, usual);
            let hint = "A height that has a line. The others are counted from it";
            field(ui, "From:", &mut self.base, "0", hint);
        } else {
            let hint = "In the units of the values, with spaces or semicolons between them";
            field(ui, "Heights:", &mut self.heights, "100 250 500", hint);
        }
    }

    fn show_interval(&mut self, ui: &mut Ui, usual: Option<f64>) {
        let empty = usual.map_or_else(String::new, |usual| usual.to_string());
        let hint = "The height from one line to the next, in the units of the values";
        field(ui, "Every:", &mut self.interval, &empty, hint);
    }

    fn show_marking(&mut self, ui: &mut Ui) {
        ui.checkbox(&mut self.marks_index, "Mark every fifth line")
            .on_hover_text(
                "As an index line, counted from the height that has a line or from the lowest typed: on the layer INDEX of \
                 a drawing, and with 1 in the column \"index\" of the other files",
            );
        let hint = "Lines that end where they begin and are shorter than this on the ground are left out: specks";
        self.shortest_ring.show_in(length_unit(ui));
        sized_field(
            ui,
            "Leave out rings shorter than:",
            &mut self.shortest_ring,
            "keep all",
            hint,
        );
    }

    fn show_kind(&mut self, ui: &mut Ui) {
        choice(ui, "File:", lines_text(self.lines), |ui| {
            for kind in LineFile::ALL {
                ui.selectable_value(&mut self.lines, kind, lines_text(kind));
            }
        });
        note(
            ui,
            match self.lines {
                LineFile::GeoJson => "In longitudes and latitudes, as every GeoJSON file.",
                LineFile::Shapefile => {
                    "Several files that belong together. The height is in the column ELEV."
                }
                LineFile::GeoPackage => {
                    "One file, with the lines as its layer \"contours\". The height is in the column ELEV."
                }
                LineFile::Dxf => {
                    "Lines at their heights. DXF has no place for the coordinate system, so note which one it is."
                }
            },
        );
    }

    /// `usual` is the height from one line to the next when none is typed.
    fn recipe(&self, band: usize, usual: Option<f64>) -> Result<Recipe, String> {
        Ok(Recipe::Contours {
            band,
            levels: self.levels(usual)?,
            marking: self.marking()?,
            kind: self.lines,
        })
    }

    /// The heights of the lines, or why what is typed names none.
    fn levels(&self, usual: Option<f64>) -> Result<Levels, String> {
        let number = |text: &str| {
            let read = text.parse().ok().filter(|it: &f64| it.is_finite());
            read.ok_or_else(|| format!("\"{text}\" is not a number."))
        };
        if !self.has_equal_steps {
            let texts = (self.heights).split(|it: char| it.is_whitespace() || it == ';');
            let heights: Result<Vec<f64>, String> =
                texts.filter(|text| !text.is_empty()).map(number).collect();
            return match heights? {
                heights if heights.is_empty() => Err("Type the heights of the lines.".into()),
                heights => Ok(Levels::At(heights)),
            };
        }
        let interval = match self.interval.trim() {
            "" => usual.ok_or("Type the height from one line to the next.")?,
            text => number(text)?,
        };
        if interval <= 0.0 {
            return Err("The height from one line to the next has to be more than 0.".into());
        }
        let base = match self.base.trim() {
            "" => 0.0,
            text => number(text)?,
        };
        Ok(Levels::Every { interval, base })
    }

    /// Which contours are marked and left out, or why what is typed says none.
    fn marking(&self) -> Result<ContourOptions, String> {
        let shortest_ring = (self.shortest_ring.positive())
            .map_err(|_| "The length of the shortest ring has to be a number above 0.")?;
        Ok(ContourOptions {
            // The lines that the style "Contour lines" draws heavier.
            index_every: self.marks_index.then_some(ContourLines::HEAVIER as usize),
            shortest_ring,
        })
    }
}

impl Computing {
    pub fn new() -> Self {
        Computing {
            formula: String::new(),
            index: None,
            generated: String::new(),
            reflectance: String::new(),
            rows: vec![Default::default()],
            keeps_others: true,
            smallest: "10".into(),
            with_corners: false,
            terrain: Terrain::Slope { in_percent: false },
            over: Typed::default(),
            light: Light::USUAL,
            statistic: Statistic::Median,
            within: Typed::default(),
            widest: Typed::default(),
            steepest: String::new(),
            above: Typed::default(),
            cell: Typed::default(),
            slope_adds: String::new(),
            contours: ContourForm::new(LineFile::GeoJson),
            leave_out: String::new(),
            areas: LineFile::GeoPackage,
            farthest: Typed::default(),
            smallest_area: String::new(),
            flow_made: FlowMade::default(),
            stream_area: Typed::default(),
            is_live: false,
            making: Making::new(Maker::Analysis),
        }
    }

    #[cfg(test)]
    pub fn formula(&self) -> &str {
        &self.formula
    }

    #[cfg(test)]
    pub fn rows(&self) -> &[[String; 3]] {
        &self.rows
    }

    pub fn show_formula(
        &mut self,
        ui: &mut Ui,
        rasters: &[Candidate],
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        let names = names(rasters);
        let called: Vec<&str> = names.iter().map(String::as_str).collect();
        self.show_index(ui, rasters, &names, actions);
        self.edit_formula(ui, rasters, &called);
        // Changed by hand.
        if self.index.is_some() && self.formula != self.generated {
            self.index = None;
        }
        let look = self.index.map(look_of);
        let read = Formula::parse(&self.formula)
            .and_then(|formula| formula.uses(&called).map(|used| (formula, used)));
        let first = match &read {
            Ok((_, used)) => &rasters[used[0]],
            Err(_) => &rasters[0],
        };
        self.show_result(ui);
        if self.is_live {
            let live = match read {
                Err(_) if self.formula.trim().is_empty() => {
                    note(ui, TYPE_A_FORMULA);
                    Err(String::new())
                }
                Err(mistake) => Err(format!("The formula is wrong {mistake}.")),
                // It keeps only the layers that it reads.
                Ok((formula, used)) => match formula.for_used(&used) {
                    Some(formula) => Ok(LiveOf {
                        recipe: geotiffy_core::Recipe::Formula(formula),
                        sources: (used.iter())
                            .map(|&index| (names[index].clone(), rasters[index].layer()))
                            .collect(),
                    }),
                    None => {
                        Err("A live layer reads at most 26 layers by their letters.".to_owned())
                    }
                },
            };
            let text = format!(
                "Worked out while the map is drawn, on the pixels of {}, and again when a layer that it reads is edited.",
                first.name
            );
            note(ui, &text);
            let formula = self.formula.trim();
            let name = match (self.index, formula.chars().count() <= 40) {
                (Some(index), _) => index.name().to_owned(),
                (None, true) => formula.to_owned(),
                (None, false) => "Calculated".to_owned(),
            };
            return self.show_live_end(ui, live, name, look, actions);
        }
        self.making.begin(("calculate", None), 0);
        self.making.look = look;
        self.show_new_file(ui, first, around, "What suits", None, actions);
        match read {
            Err(_) if self.formula.trim().is_empty() => {
                self.making.rest();
                note(ui, TYPE_A_FORMULA);
            }
            Err(mistake) => {
                self.making.rest();
                warning(ui, &format!("The formula is wrong {mistake}."));
            }
            Ok((formula, used)) => {
                let place = |index| used.iter().position(|it| *it == index).unwrap_or(0);
                let sources = used.iter().map(|it| rasters[*it].source.clone());
                let recipe = Recipe::Compute {
                    task: Box::new(Task::Calculate(formula)),
                    names: (names.iter().enumerate())
                        .map(|(index, name)| (name.clone(), place(index)))
                        .collect(),
                };
                self.making.ask(recipe, sources.collect(), around);
            }
        }
        self.show_end(ui, actions);
    }

    /// The index, the bands that play its parts, and the formula that they make.
    fn show_index(
        &mut self,
        ui: &mut Ui,
        rasters: &[Candidate],
        names: &[String],
        actions: &mut Vec<Action>,
    ) {
        let text = |index: Option<Index>| index.map_or("A formula", Index::name);
        choice(ui, "Index:", text(self.index), |ui| {
            for index in [None].into_iter().chain(Index::ALL.map(Some)) {
                let option = ui.selectable_value(&mut self.index, index, text(index));
                if let Some(index) = index {
                    option.on_hover_text(index.about());
                }
            }
        });
        let Some(index) = self.index else {
            return;
        };
        note(ui, index.about());
        // Every band of every layer, in the order of the layers.
        let bands: Vec<(usize, usize)> = (rasters.iter().enumerate())
            .flat_map(|(at, raster)| (1..=raster.info.bands.len()).map(move |band| (at, band)))
            .collect();
        let signs: Vec<Signs> = (bands.iter())
            .map(|&(at, band)| signs_of(&rasters[at], band))
            .collect();
        let label = |&(at, band): &(usize, usize)| {
            let raster = &rasters[at];
            match raster.info.bands.len() {
                1 => raster.name.to_owned(),
                _ => format!("{}, band {}", raster.name, band_name(raster.info, band)),
            }
        };
        let mut found = Vec::new();
        for (part, chosen) in choose(index, &signs) {
            let at = match chosen {
                Choice::Found(at, _) => Some(at),
                _ => None,
            };
            let shown = at.map_or_else(|| "Choose a band".to_owned(), |at| label(&bands[at]));
            choice(ui, &format!("{}:", part.name()), &shown, |ui| {
                for (place, band) in bands.iter().enumerate() {
                    if ui
                        .selectable_label(at == Some(place), label(band))
                        .clicked()
                    {
                        let layer = rasters[band.0].layer();
                        actions.push(Action::KeepPart(layer, part, band.1));
                    }
                }
            });
            let name = part.name().to_lowercase();
            match chosen {
                Choice::Several(_) => note(
                    ui,
                    &format!("Several bands say that they are {name}: choose one."),
                ),
                Choice::Missing => {
                    note(ui, &format!("No band says that it is {name}: choose one."))
                }
                Choice::Found(..) => {}
            }
            found.push((part, at.map(|at| bands[at])));
        }
        let mut factor = Some(1.0);
        if index.needs_reflectance() {
            let hint = "The formula supposes reflectance, from 0 to 1. Files of whole numbers often hold it times 10 000, \
                        which a factor of 0.0001 undoes";
            field(
                ui,
                "Reflectance is the value times:",
                &mut self.reflectance,
                "1",
                hint,
            );
            factor = match self.reflectance.trim() {
                "" => Some(1.0),
                text => text
                    .parse()
                    .ok()
                    .filter(|it: &f64| it.is_finite() && *it > 0.0),
            };
            match factor {
                None => warning(ui, "The factor of reflectance has to be a number above 0."),
                Some(1.0) => {
                    let whole = found
                        .iter()
                        .filter_map(|(_, band)| *band)
                        .find(|(at, band)| {
                            let about = &rasters[*at].info.bands[band - 1];
                            !about.data_type.contains("Float") && about.conversion.0 == 1.0
                        });
                    if let Some((at, band)) = whole {
                        let text = format!(
                            "{} holds whole numbers, which are seldom reflectance: give the factor that makes them so.",
                            label(&(at, band))
                        );
                        warning(ui, &text);
                    }
                }
                Some(_) => {}
            }
        }
        let chosen: Option<Vec<(Part, (usize, usize))>> = (found.into_iter())
            .map(|(part, band)| Some((part, band?)))
            .collect();
        let formula = match (chosen, factor) {
            (Some(chosen), Some(factor)) => {
                let reference = |part: Part| {
                    let (at, band) = (chosen.iter())
                        .find_map(|(it, band)| (*it == part).then_some(*band))
                        .unwrap_or((0, 1));
                    format!("\"{}@{band}\"", names[at])
                };
                index.formula(reference, factor)
            }
            _ => String::new(),
        };
        self.formula.clone_from(&formula);
        self.generated = formula;
    }

    /// The text, and buttons that put something into it where the cursor is.
    fn edit_formula(&mut self, ui: &mut Ui, rasters: &[Candidate], names: &[&str]) {
        let label = ui.label("Formula:");
        let id = ui.scope_id().with("formula");
        // Underlines what cannot be read.
        let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, width: f32| {
            let text = text.as_str();
            let wrong = Formula::parse(text).and_then(|formula| formula.uses(names).map(|_| ()));
            let wrong = wrong.map_or_else(|mistake| mistake.place, |()| 0..0);
            let font = egui::TextStyle::Monospace.resolve(ui.style());
            let plain = egui::TextFormat::simple(font, ui.visuals().text_color());
            let marked = egui::TextFormat {
                underline: egui::Stroke::new(2.0, ui.visuals().error_fg_color),
                ..plain.clone()
            };
            let mut job = LayoutJob::default();
            job.wrap.max_width = width;
            for (part, format) in [
                (&text[..wrong.start], &plain),
                (&text[wrong.clone()], &marked),
                (&text[wrong.end..], &plain),
            ] {
                if !part.is_empty() {
                    job.append(part, 0.0, format.clone());
                }
            }
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let edit = egui::TextEdit::multiline(&mut self.formula)
            .id(id)
            .desired_rows(3)
            .desired_width(f32::INFINITY)
            .layouter(&mut layouter);
        ui.add(edit).labelled_by(label.id);

        let mut put = None;
        let height = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical()
            .id_salt("bands for the formula")
            .max_height(height * 5.0)
            .show_following(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.menu_button("Functions", |ui| {
                        egui::ScrollArea::vertical().show_following(ui, |ui| {
                            for (shown, text, hint) in FUNCTIONS {
                                if ui.button(shown).on_hover_text(hint).clicked() {
                                    put = Some(text.to_owned());
                                    ui.close();
                                }
                            }
                        });
                    });
                    for (raster, name) in rasters.iter().zip(names) {
                        let label = format!("Use the values of {name}");
                        let count = raster.info.bands.len();
                        if count == 1 {
                            let button = ui.button(*name);
                            panels::name(&button, &label);
                            if button.clicked() {
                                put = Some(format!("\"{name}@1\""));
                            }
                            continue;
                        }
                        let menu = ui.menu_button(*name, |ui| {
                            egui::ScrollArea::vertical().show_following(ui, |ui| {
                                for band in 1..=count {
                                    let text = format!("Band {}", band_name(raster.info, band));
                                    if ui.button(text).clicked() {
                                        put = Some(format!("\"{name}@{band}\""));
                                        ui.close();
                                    }
                                }
                            });
                        });
                        panels::name(&menu.response, &label);
                    }
                });
            });
        if let Some(text) = put {
            self.put_in(ui, id, &text);
        }
    }

    /// Puts a text where the cursor is, or in place of what is selected.
    fn put_in(&mut self, ui: &Ui, id: egui::Id, text: &str) {
        let context = ui.ctx();
        let mut state = egui::TextEdit::load_state(context, id).unwrap_or_default();
        let end = self.formula.chars().count();
        let range = match state.cursor.char_range() {
            Some(range) => {
                let (one, other) = (range.primary.index.0, range.secondary.index.0);
                one.min(other).min(end)..one.max(other).min(end)
            }
            None => end..end,
        };
        let byte = |place: usize| {
            let mut letters = self.formula.char_indices();
            letters.nth(place).map_or(self.formula.len(), |(at, _)| at)
        };
        let bytes = byte(range.start)..byte(range.end);
        self.formula.replace_range(bytes, text);
        // Between the brackets of a function.
        let inside = usize::from(text.ends_with("()"));
        let cursor = CCursor::new(range.start + text.chars().count() - inside);
        (state.cursor).set_char_range(Some(CCursorRange::one(cursor)));
        state.store(context, id);
        context.memory_mut(|memory| memory.request_focus(id));
    }

    pub fn show_table(
        &mut self,
        ui: &mut Ui,
        chosen: Chosen,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        let Chosen { raster, band } = chosen;
        self.edit_rows(ui);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Add a row").clicked() {
                let from = self.rows.last().map_or("", |row| &row[1]).to_owned();
                self.rows.push([from, String::new(), String::new()]);
            }
            let hint =
                "A CSV file. Each line holds from, up to and the new value, or an old and a new value";
            if ui.button("Load a table").on_hover_text(hint).clicked() {
                actions.push(Action::LoadTable);
            }
            let classes = match &raster.style.colours {
                Colours::Classes(classes) if classes.channel.band == band => Some(classes),
                _ => None,
            };
            let button = egui::Button::new("Take the classes of the layer");
            let button = ui
                .add_enabled(classes.is_some(), button)
                .on_hover_text("The limits in its style, numbered from 1")
                .on_disabled_hover_text("Its style does not show this band in classes");
            if button.clicked()
                && let Some(classes) = classes
            {
                let about = &raster.info.bands[band - 1];
                self.use_rows(&Reclassification::rows_of(classes, about));
            }
        });
        let name = |keeps: bool| match keeps {
            true => "Stay as they are",
            false => "Become no data",
        };
        choice(ui, "Others:", name(self.keeps_others), |ui| {
            for keeps in [true, false] {
                ui.selectable_value(&mut self.keeps_others, keeps, name(keeps));
            }
        });
        self.making.begin(("reclassify", Some(raster.layer())), 0);
        self.show_new_file(ui, raster, around, "What suits", None, actions);
        let task = self.table().map(|table| Task::Reclassify { band, table });
        self.use_one(ui, raster, around, task);
        self.show_end(ui, actions);
    }

    fn edit_rows(&mut self, ui: &mut Ui) {
        const TITLES: [&str; 3] = ["From", "Up to", "New value"];
        let height = ui.spacing().interact_size.y;
        let width = ((ui.available_width() - 64.0) / 3.0).clamp(48.0, 120.0);
        ui.horizontal(|ui| {
            for title in TITLES {
                let size = egui::vec2(width, height);
                let left = egui::Layout::left_to_right(egui::Align::Center);
                ui.allocate_ui_with_layout(size, left, |ui| {
                    ui.set_min_width(width);
                    ui.strong(title);
                });
            }
        });
        let mut removed = None;
        egui::ScrollArea::vertical()
            .id_salt("rows of the table")
            .max_height(height * 10.0)
            .show_rows_following(ui, height, self.rows.len(), |ui, places| {
                for place in places {
                    ui.horizontal(|ui| {
                        let empty = ["lowest", "highest", "no data"];
                        for (column, text) in self.rows[place].iter_mut().enumerate() {
                            let edit = egui::TextEdit::singleline(text)
                                .id_salt((place, column))
                                .hint_text(empty[column])
                                .min_size(egui::vec2(width, 0.0))
                                .desired_width(width - 8.0);
                            let edit = ui.add(edit);
                            let name = format!("{} in row {}", TITLES[column], place + 1);
                            let context = ui.ctx();
                            context.accesskit_node_builder(edit.id, |node| node.set_label(name));
                        }
                        let button = ui.small_button("×").on_hover_text("Remove this row");
                        panels::name(&button, &format!("Remove row {}", place + 1));
                        if button.clicked() {
                            removed = Some(place);
                        }
                    });
                }
            });
        if let Some(place) = removed {
            self.rows.remove(place);
        }
        note(
            ui,
            "A value on a limit belongs to the row that begins there.",
        );
    }

    /// Fills the table, in place of what it holds.
    pub fn use_rows(&mut self, rows: &[Row]) {
        let text = |value: Option<f64>| value.map_or_else(String::new, |value| value.to_string());
        let rows = (rows.iter()).map(|row| [text(row.from), text(row.to), text(row.new)]);
        self.rows = rows.collect();
    }

    /// What is typed, or why that is no table.
    fn table(&self) -> Result<Reclassification, String> {
        let mut rows = Vec::with_capacity(self.rows.len());
        for (index, texts) in self.rows.iter().enumerate() {
            let number = index + 1;
            if texts.iter().all(|text| text.trim().is_empty()) {
                return Err(format!("Row {number} is empty."));
            }
            let mut values = [None; 3];
            for (value, text) in values.iter_mut().zip(texts) {
                let text = text.trim();
                if !text.is_empty() {
                    let read = text.parse().ok().filter(|it: &f64| it.is_finite());
                    let wrong = || format!("\"{text}\" in row {number} is not a number.");
                    *value = Some(read.ok_or_else(wrong)?);
                }
            }
            let [from, to, new] = values;
            rows.push(Row { from, to, new });
        }
        Reclassification::new(rows, self.keeps_others)
            .map_err(|error| format!("It cannot be done: {error}."))
    }

    pub fn show_patches(
        &mut self,
        ui: &mut Ui,
        chosen: Chosen,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        let hint = "The number of pixels from which on a patch stays";
        field(ui, "Keep from:", &mut self.smallest, "pixels", hint);
        ui.checkbox(&mut self.with_corners, "Corners connect pixels too");
        note(
            ui,
            "Patches of fewer pixels get the value of the largest one beside them. For classes and other whole numbers.",
        );
        let Chosen { raster, band } = chosen;
        self.making.begin(("patches", Some(raster.layer())), 0);
        let own = numbers_of(raster.info, band);
        self.show_new_file(ui, raster, around, "Same as the file", own, actions);
        let task = match self.smallest.trim().parse() {
            Ok(smallest) => Ok(Task::RemovePatches {
                band,
                patches: Patches {
                    smallest,
                    with_corners: self.with_corners,
                },
            }),
            Err(_) => Err("The size from which on patches stay has to be a whole number.".into()),
        };
        self.use_one(ui, raster, around, task);
        self.show_end(ui, actions);
    }

    pub fn show_terrain(
        &mut self,
        ui: &mut Ui,
        chosen: Chosen,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        let Chosen { raster, band } = chosen;
        let in_percent = self.terrain == Terrain::Slope { in_percent: true };
        let all = [
            Terrain::Slope { in_percent },
            Terrain::Aspect,
            Terrain::Hillshade(self.light),
            Terrain::Ruggedness,
            Terrain::Roughness,
            Terrain::Position,
            Terrain::ProfileCurvature,
            Terrain::PlanCurvature,
            Terrain::MeanCurvature,
        ];
        choice(ui, "Find:", terrain_text(self.terrain).0, |ui| {
            for terrain in all {
                ui.selectable_value(&mut self.terrain, terrain, terrain_text(terrain).0);
            }
        });
        note(ui, terrain_text(self.terrain).1);
        let about = (raster.info.bands.get(band - 1)).and_then(|band| band.about_heights());
        if let Some(text) = about.filter(|_| self.terrain.needs_metres()) {
            note(ui, &text);
        }
        match &mut self.terrain {
            Terrain::Slope { in_percent } => {
                ui.checkbox(in_percent, "In percent")
                    .on_hover_text("100 percent is as steep as 45 degrees");
            }
            Terrain::Hillshade(light) => {
                show_light(ui, light, raster.info);
                self.light = *light;
            }
            _ => {}
        }
        let can_be_over = self.terrain.can_be_over_a_distance();
        if can_be_over {
            let hint = "On each side of a pixel: a surface is fitted to the heights within it, so that bumps \
                        smaller than that count for little. Empty takes a pixel and the eight around it";
            self.over.show_in(length_unit(ui));
            sized_field(
                ui,
                "Over a distance of:",
                &mut self.over,
                "the eight around",
                hint,
            );
        }
        let over = match can_be_over {
            false => Ok(None),
            true => (self.over.positive())
                .map_err(|_| "The distance has to be a number above 0.".to_owned()),
        };
        let needs_distances = matches!(
            self.terrain,
            Terrain::Slope { .. }
                | Terrain::Aspect
                | Terrain::Hillshade(_)
                | Terrain::ProfileCurvature
                | Terrain::PlanCurvature
                | Terrain::MeanCurvature
        ) || over.as_ref().is_ok_and(Option::is_some);
        if needs_distances && raster.info.crs.is_none() {
            let text = "The file has no coordinate system, so the width of its pixels is taken to be in metres.";
            note(ui, text);
        }
        self.show_result(ui);
        if self.is_live {
            let text = match over {
                Ok(Some(_)) => {
                    "Worked out while the map is drawn, and again when the layer is edited. Zoomed out, it looks the \
                     same until the pixels are larger than the distance."
                }
                _ => {
                    "Worked out while the map is drawn, and again when the layer is edited. Zoomed out, it is worked \
                     out on larger pixels, where slopes look gentler."
                }
            };
            note(ui, text);
            let terrain = self.terrain;
            let live = over.clone().map(|over| LiveOf {
                recipe: geotiffy_core::Recipe::Terrain {
                    band,
                    terrain,
                    over,
                },
                sources: vec![(raster.name.to_owned(), raster.layer())],
            });
            let name = format!("{} of {}", terrain_text(terrain).0, raster.name);
            return self.show_live_end(ui, live, name, None, actions);
        }
        self.making.begin(("terrain", Some(raster.layer())), 0);
        self.show_new_file(ui, raster, around, "What suits", None, actions);
        let terrain = self.terrain;
        let task = over.map(|over| Task::Terrain {
            band,
            terrain,
            over,
        });
        self.use_one(ui, raster, around, task);
        self.show_end(ui, actions);
    }

    pub fn show_around(
        &mut self,
        ui: &mut Ui,
        chosen: Chosen,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        let Chosen { raster, band } = chosen;
        choice(ui, "Find:", statistic_text(self.statistic).0, |ui| {
            for statistic in Statistic::ALL {
                let name = statistic_text(statistic).0;
                ui.selectable_value(&mut self.statistic, statistic, name);
            }
        });
        note(ui, statistic_text(self.statistic).1);
        let hint = "The pixels whose middles lie this far or less from that of a pixel, on the ground, count \
                    for it. Those without data are left out, and a pixel without data stays without";
        self.within.show_in(length_unit(ui));
        sized_field(ui, "Within:", &mut self.within, "a distance", hint);
        let within = match self.within.positive() {
            Ok(Some(within)) => Ok(within),
            Ok(None) => Err("Type how far around each pixel counts.".to_owned()),
            Err(_) => Err("The distance has to be a number above 0.".to_owned()),
        };
        if raster.info.crs.is_none() {
            let text = "The file has no coordinate system, so the width of its pixels is taken to be in metres.";
            note(ui, text);
        }
        self.show_result(ui);
        let statistic = self.statistic;
        if self.is_live {
            let text = "Worked out while the map is drawn, and again when the layer is edited. Zoomed out, it looks the \
                        same until the pixels are larger than the distance.";
            note(ui, text);
            let live = within.clone().map(|within| LiveOf {
                recipe: geotiffy_core::Recipe::Around {
                    band,
                    statistic,
                    within,
                },
                sources: vec![(raster.name.to_owned(), raster.layer())],
            });
            let name = format!("{} of {}", statistic_text(statistic).0, raster.name);
            return self.show_live_end(ui, live, name, None, actions);
        }
        self.making.begin(("around", Some(raster.layer())), 0);
        self.show_new_file(ui, raster, around, "What suits", None, actions);
        let task = within.map(|within| Task::Around {
            band,
            statistic,
            within,
        });
        self.use_one(ui, raster, around, task);
        self.show_end(ui, actions);
    }

    pub fn show_not_ground(
        &mut self,
        ui: &mut Ui,
        chosen: Chosen,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        let Chosen { raster, band } = chosen;
        self.ask_widest(ui);
        self.ask_steepest(ui);
        self.ask_above(ui);
        note(
            ui,
            "Marks with 1 what stands on the ground, such as buildings and trees, after Pingel's SMRF. Correct the mask in the panel \
             Edit, then fill the pixels it marks in the surface to get the bare ground.",
        );
        note_about_metres(ui, raster);
        self.making.begin(("not-ground", Some(raster.layer())), 0);
        self.making.look = Some(Style::from(Colours::Values(UniqueValues::new(1))));
        ui.separator();
        egui::CollapsingHeader::new("Area, cells and storage")
            .id_salt("the new file")
            .show(ui, |ui| {
                let model = Model::of(raster.name, raster.info);
                self.making.show_area(ui, model, around, actions);
                note(ui, "The mask has the pixels of the file.");
                self.ask_cells(ui);
                self.making.show_storage(ui);
                self.show_start_over(ui);
            });
        ui.separator();
        let task = self
            .ground_filter()
            .map(|filter| Task::NotGround { band, filter });
        self.use_one(ui, raster, around, task);
        self.show_end(ui, actions);
    }

    /// What the job "Clean to bare ground" asks about what stands on the ground.
    pub fn show_standing(&mut self, ui: &mut Ui, chosen: Chosen) {
        self.ask_widest(ui);
        self.ask_above(ui);
        egui::CollapsingHeader::new("More")
            .id_salt("more about what stands on the ground")
            .show(ui, |ui| {
                self.ask_steepest(ui);
                self.ask_cells(ui);
            });
        note_about_metres(ui, chosen.raster);
    }

    /// Has the mask of what is not ground foretold for that job, which chooses nothing else about it. It is seen through.
    pub fn ask_for_marks(&mut self, chosen: Chosen, filter: GroundFilter, around: Around) {
        let Chosen { raster, band } = chosen;
        (self.making).begin(("job-not-ground", Some(raster.layer())), 0);
        let mut values = UniqueValues::new(1);
        values.others = [0; 4];
        values.add(1.0, None);
        values.values_mut()[0].colour = [230, 30, 30, 150];
        self.making.look = Some(Style::from(Colours::Values(values)));
        let recipe = Recipe::Compute {
            task: Box::new(Task::NotGround { band, filter }),
            names: vec![(raster.name.to_owned(), 0)],
        };
        (self.making).ask(recipe, vec![raster.source.clone()], around);
    }

    /// Has the ground without what a layer marks foretold.
    pub fn ask_for_ground(
        &mut self,
        chosen: Chosen,
        marks: &Candidate,
        under: Under,
        around: Around,
    ) {
        let Chosen { raster, band } = chosen;
        (self.making).begin(("job-ground", Some(raster.layer())), 0);
        let sources = vec![raster.source.clone(), marks.source.clone()];
        (self.making).ask(Recipe::BareGround { band, under }, sources, around);
    }

    fn ask_widest(&mut self, ui: &mut Ui) {
        let hint = "Across. Anything wider, such as a large hall, is taken for ground";
        let measures = sizes::measures(ui.ctx());
        let empty = sizes::usual_text(measures, 2.0 * GroundFilter::default().window);
        self.widest.show_in(measures.length());
        sized_field(
            ui,
            "Widest building or tree:",
            &mut self.widest,
            &empty,
            hint,
        );
    }

    fn ask_steepest(&mut self, ui: &mut Ui) {
        let hint = "In percent, where 100 percent is as steep as 45 degrees. What rises more steeply stands on the ground";
        let usual = (GroundFilter::default().slope * 1e4).round() / 100.0;
        let empty = format!("{usual} %");
        field(ui, "Ground slopes up to:", &mut self.steepest, &empty, hint);
    }

    fn ask_above(&mut self, ui: &mut Ui) {
        let hint =
            "What lies this much or less above or below the ground is ground, and more on slopes";
        let measures = sizes::measures(ui.ctx());
        let empty = sizes::usual_text(measures, GroundFilter::default().threshold);
        self.above.show_in(measures.length());
        sized_field(
            ui,
            "Higher than the ground by:",
            &mut self.above,
            &empty,
            hint,
        );
    }

    fn ask_cells(&mut self, ui: &mut Ui) {
        let usual = GroundFilter::default();
        let hint = "The ground is worked out on cells this wide, from the lowest pixel in each";
        let measures = sizes::measures(ui.ctx());
        let empty = sizes::usual_text(measures, usual.cell);
        self.cell.show_in(measures.length());
        sized_field(ui, "Cells of:", &mut self.cell, &empty, hint);
        let hint = "So many times the slope of the ground is added to the height above it, since a small shift \
                    gives a large difference on a slope";
        let empty = usual.scalar.to_string();
        field(ui, "The slope adds:", &mut self.slope_adds, &empty, hint);
    }

    /// What is typed for "What is not ground", or why it is not a number. The engine says what is out of range.
    pub fn ground_filter(&self) -> Result<GroundFilter, String> {
        let usual = GroundFilter::default();
        let read = |text: &str, what: &str| match text.trim() {
            "" => Ok(None),
            text => (text.parse::<f64>().ok())
                .filter(|it| it.is_finite())
                .map(Some)
                .ok_or_else(|| format!("{what} has to be a number.")),
        };
        let length = |typed: &Typed, what: &str| match typed.is_empty() {
            true => Ok(None),
            false => {
                (typed.metric().map(Some)).ok_or_else(|| format!("{what} has to be a number."))
            }
        };
        let percent = read(&self.steepest, "The slope of the ground")?;
        Ok(GroundFilter {
            // The engine takes half the width.
            window: length(&self.widest, "The widest building or tree")?
                .map_or(usual.window, |widest| widest / 2.0),
            slope: percent.map_or(usual.slope, |percent| percent / 100.0),
            threshold: length(&self.above, "The height above the ground")?
                .unwrap_or(usual.threshold),
            scalar: read(&self.slope_adds, "What the slope adds")?.unwrap_or(usual.scalar),
            cell: length(&self.cell, "The size of the cells")?.unwrap_or(usual.cell),
        })
    }

    pub fn show_colours(
        &mut self,
        ui: &mut Ui,
        raster: &Candidate,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        note(
            ui,
            "A picture of every pixel, in the colours that the map shows now. Change them in the panel Style.",
        );
        self.making.begin(("colours", Some(raster.layer())), 0);
        ui.separator();
        egui::CollapsingHeader::new("Area, pixels and storage")
            .id_salt("the new file")
            .show(ui, |ui| {
                self.show_place(ui, raster, around, actions, true);
                self.making.show_storage(ui);
                self.show_start_over(ui);
            });
        ui.separator();
        let task = Ok(Task::Colour(Box::new(raster.style.clone())));
        self.use_one(ui, raster, around, task);
        self.show_end(ui, actions);
    }

    pub fn show_contours(
        &mut self,
        ui: &mut Ui,
        chosen: Chosen,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        let usual = usual_interval(chosen);
        self.contours.show_heights(ui, usual);
        self.contours.show_marking(ui);
        self.contours.show_kind(ui);
        (self.making).begin(("contours", Some(chosen.raster.layer())), 0);
        ui.separator();
        egui::CollapsingHeader::new("Area and pixels")
            .id_salt("the new file")
            .show(ui, |ui| {
                self.show_place_of_lines(ui, chosen, around, actions)
            });
        ui.separator();
        let recipe = self.contours.recipe(chosen.band, usual);
        self.ask_for_contours(ui, chosen, recipe, around);
        let hint = "Writes the lines to a file, which becomes a layer";
        (self.making).show_end(ui, "Write to a file", hint, actions);
    }

    /// The same for a job, whose lines are always at equal distances from 0. The form is its own.
    pub fn show_contours_of_job(
        &mut self,
        ui: &mut Ui,
        chosen: Chosen,
        form: &mut ContourForm,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        let usual = usual_interval(chosen);
        form.show_interval(ui, usual);
        form.show_kind(ui);
        (self.making).begin(("job-contours", Some(chosen.raster.layer())), 0);
        egui::CollapsingHeader::new("More")
            .id_salt("more about the lines")
            .show(ui, |ui| {
                form.show_marking(ui);
                self.show_place_of_lines(ui, chosen, around, actions);
            });
        self.ask_for_contours(ui, chosen, form.recipe(chosen.band, usual), around);
        let hint = "Writes the lines to a file and adds them to the map";
        (self.making).show_end(ui, "Write the contours", hint, actions);
    }

    /// Lines are drawn on the pixels of their raster.
    fn show_place_of_lines(
        &mut self,
        ui: &mut Ui,
        chosen: Chosen,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        self.show_place(ui, chosen.raster, around, actions, false);
        note(ui, "Larger pixels give smoother and fewer lines.");
        self.show_start_over(ui);
    }

    fn ask_for_contours(
        &mut self,
        ui: &mut Ui,
        chosen: Chosen,
        recipe: Result<Recipe, String>,
        around: Around,
    ) {
        match recipe {
            Ok(recipe) => (self.making).ask(recipe, vec![chosen.raster.source.clone()], around),
            Err(problem) => {
                self.making.rest();
                warning(ui, &problem);
            }
        }
    }

    pub fn show_polygons(
        &mut self,
        ui: &mut Ui,
        chosen: Chosen,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        let hint = "Polygons of fewer pixels are left out. Empty keeps all";
        field(
            ui,
            "Leave out smaller than:",
            &mut self.leave_out,
            "pixels",
            hint,
        );
        ui.checkbox(&mut self.with_corners, "Corners connect pixels too");
        choice(ui, "File:", lines_text(self.areas), |ui| {
            for kind in [LineFile::GeoPackage, LineFile::Shapefile, LineFile::GeoJson] {
                ui.selectable_value(&mut self.areas, kind, lines_text(kind));
            }
        });
        note(
            ui,
            match self.areas {
                LineFile::GeoJson => {
                    "In longitudes and latitudes, as every GeoJSON file. The value is in the column DN."
                }
                LineFile::Shapefile => {
                    "Several files that belong together. The value is in the column DN."
                }
                _ => {
                    "One file, with the polygons as its layer \"polygons\". The value is in the column DN."
                }
            },
        );
        note(
            ui,
            "Each group of pixels of one value that touch becomes a polygon, with holes where others lie inside. For classes and other whole numbers, and a million polygons at most.",
        );
        let Chosen { raster, band } = chosen;
        self.making.begin(("polygons", Some(raster.layer())), 0);
        ui.separator();
        egui::CollapsingHeader::new("Area and pixels")
            .id_salt("the new file")
            .show(ui, |ui| {
                // Polygons are drawn on the pixels of their raster.
                self.show_place(ui, raster, around, actions, false);
                note(ui, "Larger pixels give fewer and coarser polygons.");
                self.show_start_over(ui);
            });
        ui.separator();
        let smallest = match self.leave_out.trim() {
            "" => Ok(1),
            text => text.parse().ok().filter(|&it: &usize| it >= 1).ok_or(
                "The size below which polygons are left out has to be a whole number of pixels.",
            ),
        };
        match smallest {
            Ok(smallest) => {
                let how = Polygonize {
                    with_corners: self.with_corners,
                    smallest,
                    ..Default::default()
                };
                let recipe = Recipe::Polygons {
                    band,
                    how,
                    kind: self.areas,
                };
                (self.making).ask(recipe, vec![raster.source.clone()], around);
            }
            Err(problem) => {
                self.making.rest();
                warning(ui, problem);
            }
        }
        let hint = "Writes the polygons to a file, which becomes a layer";
        (self.making).show_end(ui, "Write to a file", hint, actions);
    }

    /// "Number the areas": the patches of cut and fill written to a file.
    pub fn show_change_areas(
        &mut self,
        ui: &mut Ui,
        surveys: Surveys,
        after: &Candidate,
        before: &Candidate,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        ui.separator();
        ui.strong("Number the areas");
        note(
            ui,
            "Each patch of cut and each of fill whose pixels touch becomes an area, numbered by its volume, the largest first. They are written to a file, which becomes a layer, and listed in the panel Results.",
        );
        let hint =
            "Smaller ones are not numbered, and their volume is said apart. Empty numbers all";
        field(
            ui,
            "Smallest area:",
            &mut self.smallest_area,
            "pixels",
            hint,
        );
        choice(ui, "File:", lines_text(self.areas), |ui| {
            for kind in [LineFile::GeoPackage, LineFile::Shapefile, LineFile::GeoJson] {
                ui.selectable_value(&mut self.areas, kind, lines_text(kind));
            }
        });
        self.making.begin(("change areas", Some(after.layer())), 0);
        let smallest = match self.smallest_area.trim() {
            "" => Ok(1),
            text => text.parse().ok().filter(|&it: &usize| it >= 1).ok_or(
                "The size below which areas are not numbered has to be a whole number of pixels.",
            ),
        };
        match smallest {
            Ok(smallest) => {
                let recipe = Recipe::ChangeAreas {
                    surveys: Box::new(surveys),
                    smallest,
                    kind: self.areas,
                };
                let sources = vec![after.source.clone(), before.source.clone()];
                self.making.ask(recipe, sources, around);
            }
            Err(problem) => {
                self.making.rest();
                warning(ui, problem);
            }
        }
        let hint = "Writes the areas to a file, which becomes a layer with their numbers";
        (self.making).show_end(ui, "Write the areas", hint, actions);
    }

    /// `onto` is the band to line it up with and the ground that did not change, or what is still missing.
    pub fn show_lineup(
        &mut self,
        ui: &mut Ui,
        chosen: Chosen,
        onto: Result<(Chosen, Option<Shapes>), &'static str>,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        let hint = "Empty looks a 32nd of the overlap far, and 64 pixels at most";
        let usual = "a 32nd of the overlap";
        let grid = Grid::of(chosen.raster.info.crs.as_ref());
        self.farthest.show_in(grid.shown(sizes::measures(ui.ctx())));
        sized_field(ui, "Farthest shift:", &mut self.farthest, usual, hint);
        note(
            ui,
            "Finds how far the layer lies from the other, from the slopes of the ground that both show, and writes a copy moved onto it. Its pixels stay as they are.",
        );
        let Chosen { raster, band } = chosen;
        self.making.begin(("lineup", Some(raster.layer())), 0);
        ui.separator();
        egui::CollapsingHeader::new("Storage")
            .id_salt("the new file")
            .show(ui, |ui| {
                self.making.show_storage(ui);
                self.show_start_over(ui);
            });
        ui.separator();
        let farthest = (self.farthest.positive())
            .map(|_| self.farthest.of_grid(&grid))
            .map_err(|_| "The farthest shift has to be a number more than 0.");
        match (onto, farthest) {
            (Ok((other, unchanged)), Ok(farthest)) => {
                let recipe = Recipe::LineUp {
                    band,
                    other_band: other.band,
                    farthest,
                    unchanged,
                };
                let sources = vec![raster.source.clone(), other.raster.source.clone()];
                self.making.ask(recipe, sources, around);
            }
            (Err(missing), _) => {
                self.making.rest();
                note(ui, missing);
            }
            (_, Err(problem)) => {
                self.making.rest();
                warning(ui, problem);
            }
        }
        let hint = "Writes the lined up copy to a file, which becomes a layer";
        (self.making).show_end(ui, "Write to a file", hint, actions);
    }

    /// Describes a copy of a layer moved onto another one, with its heights as they are, for a job.
    pub fn ask_to_line_up(&mut self, chosen: Chosen, other: Chosen, around: Around) {
        let layer = chosen.raster.layer();
        self.making.begin(("lineup", Some(layer)), 0);
        let recipe = Recipe::LineUp {
            band: chosen.band,
            other_band: other.band,
            farthest: None,
            unchanged: None,
        };
        let sources = vec![chosen.raster.source.clone(), other.raster.source.clone()];
        self.making.ask(recipe, sources, around);
    }

    /// Describes a copy of a survey whose heights count from what those of the other one do, with the button that writes it.
    /// Returns whether there can be one.
    pub fn show_conversion(
        &mut self,
        ui: &mut Ui,
        chosen: Chosen,
        mismatched: &Mismatched,
        around: Around,
        actions: &mut Vec<Action>,
    ) -> bool {
        let Some(recipe) = mismatched.recipe(chosen.band) else {
            self.making.rest();
            return false;
        };
        let raster = chosen.raster;
        self.making.begin(("heights", Some(raster.layer())), 0);
        (self.making).ask(recipe, vec![raster.source.clone()], around);
        let hint = "Writes a copy of the later survey whose heights count from what those of the earlier one do. The copy is then compared";
        self.making.show_end(ui, CONVERT, hint, actions);
        true
    }

    /// "Water flow": where water runs over the whole layer, one of its files at a time.
    pub fn show_flow(
        &mut self,
        ui: &mut Ui,
        chosen: Chosen,
        around: Around,
        actions: &mut Vec<Action>,
    ) {
        choice(ui, "Make:", flow_made_text(self.flow_made).0, |ui| {
            for made in FlowMade::ALL {
                ui.selectable_value(&mut self.flow_made, made, flow_made_text(made).0);
            }
        });
        note(ui, flow_made_text(self.flow_made).1);
        let stream_area = match self.flow_made.follows_streams() {
            true => {
                let hint = "Left empty, the area of about 1000 pixels, rounded";
                let empty = "about 1000 pixels";
                (self.stream_area).show_in(sizes::measures(ui.ctx()).land());
                sized_field(
                    ui,
                    "Streams drain at least:",
                    &mut self.stream_area,
                    empty,
                    hint,
                );
                (self.stream_area.positive())
                    .map_err(|_| "The area that streams drain has to be a number more than 0.")
            }
            false => Ok(None),
        };
        note(
            ui,
            "Hollows are filled first, so that all water runs off somewhere. Over level ground it goes the shortest way to lower ground, away from higher ground. Pixels without data and the edge of the layer let it out.",
        );
        let Chosen { raster, band } = chosen;
        self.making.begin(("flow", Some(raster.layer())), 0);
        self.making.look = look_of_flow(self.flow_made);
        ui.separator();
        match stream_area {
            Ok(stream_area) => {
                let recipe = Recipe::Flow {
                    band,
                    made: self.flow_made,
                    stream_area,
                };
                (self.making).ask(recipe, vec![raster.source.clone()], around);
            }
            Err(problem) => {
                self.making.rest();
                warning(ui, problem);
            }
        }
        self.show_end(ui, actions);
    }

    /// Asks for what comes of one layer, or says why that cannot be done.
    fn use_one(
        &mut self,
        ui: &mut Ui,
        raster: &Candidate,
        around: Around,
        task: Result<Task, String>,
    ) {
        match task {
            Ok(task) => {
                let recipe = Recipe::Compute {
                    task: Box::new(task),
                    names: vec![(raster.name.to_owned(), 0)],
                };
                (self.making).ask(recipe, vec![raster.source.clone()], around);
            }
            Err(problem) => {
                self.making.rest();
                warning(ui, &problem);
            }
        }
    }

    /// How the file is written. Seldom needed, so it begins closed.
    fn show_new_file(
        &mut self,
        ui: &mut Ui,
        model: &Candidate,
        around: Around,
        same: &str,
        own: Option<Numbers>,
        actions: &mut Vec<Action>,
    ) {
        ui.separator();
        egui::CollapsingHeader::new("Area, pixels and storage")
            .id_salt("the new file")
            .show(ui, |ui| {
                self.show_place(ui, model, around, actions, true);
                self.making.show_numbers(ui, same, own);
                self.making.show_storage(ui);
                self.show_start_over(ui);
            });
        ui.separator();
    }

    /// Which part of the layer, and on which pixels.
    fn show_place(
        &mut self,
        ui: &mut Ui,
        model: &Candidate,
        around: Around,
        actions: &mut Vec<Action>,
        offers_like: bool,
    ) {
        let model = Model::of(model.name, model.info);
        self.making.show_area(ui, model, around, actions);
        self.making.show_grid(ui, model, around, offers_like);
    }

    fn show_start_over(&mut self, ui: &mut Ui) {
        if ui.button("Start over").clicked() {
            self.making.start_over();
        }
    }

    /// Whether the result is a file or a live layer.
    fn show_result(&mut self, ui: &mut Ui) {
        let text = |is_live: bool| match is_live {
            true => "A layer on the map",
            false => "A file",
        };
        choice(ui, "Result:", text(self.is_live), |ui| {
            for is_live in [false, true] {
                ui.selectable_value(&mut self.is_live, is_live, text(is_live));
            }
        });
    }

    /// The button that adds a live layer, or why it cannot be added. An empty reason says nothing.
    fn show_live_end(
        &mut self,
        ui: &mut Ui,
        live: Result<LiveOf, String>,
        name: String,
        look: Option<Style>,
        actions: &mut Vec<Action>,
    ) {
        self.making.rest();
        ui.separator();
        if let Err(problem) = &live
            && !problem.is_empty()
        {
            warning(ui, problem);
        }
        let button = ui.add_enabled(live.is_ok(), egui::Button::new("Add to the map"));
        let hint =
            "Adds a layer that is worked out from the others while it is drawn. No file is written";
        if button.on_hover_text(hint).clicked()
            && let Ok(live) = live
        {
            actions.push(Action::AddLive(Box::new(live), name, look.map(Box::new)));
        }
    }

    fn show_end(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let hint = "Writes a new file and adds it to the map. Those of the layers stay as they are";
        (self.making).show_end(ui, "Write to a file", hint, actions);
    }
}

fn note_about_metres(ui: &mut Ui, raster: &Candidate) {
    if let Some(text) = (raster.info.bands.iter()).find_map(|band| band.about_heights()) {
        note(ui, &text);
    }
    if raster.info.crs.is_none() {
        let text = "The file has no coordinate system, so the width of its pixels is taken to be in metres.";
        note(ui, text);
    }
}

/// What it is called, and what it says.
fn terrain_text(terrain: Terrain) -> (&'static str, &'static str) {
    match terrain {
        Terrain::Slope { .. } => ("Slope", "How steep the ground is."),
        Terrain::Aspect => (
            "Aspect",
            "The direction in which the ground falls, in degrees clockwise from the top of the map. Level ground has none.",
        ),
        Terrain::Hillshade(_) => ("Hillshade", "Light and shadow, from 1 to 255."),
        Terrain::Ruggedness => (
            "Ruggedness",
            "How much the heights around a pixel differ from its own, after Riley.",
        ),
        Terrain::Roughness => (
            "Roughness",
            "The highest of a pixel and the eight around it, less the lowest.",
        ),
        Terrain::Position => (
            "Position",
            "How much higher a pixel lies than the mean of those around it. Negative in valleys.",
        ),
        Terrain::ProfileCurvature => (
            "Profile curvature",
            "How the ground bends along the way it falls, in 1/m: above 0 where it is convex, as over the brow of a hill, \
             below 0 where it is concave, as at the foot of a slope.",
        ),
        Terrain::PlanCurvature => (
            "Plan curvature",
            "How the contour lines bend, in 1/m: above 0 on a spur, where water spreads out, below 0 in a valley, where \
             it gathers.",
        ),
        Terrain::MeanCurvature => (
            "Mean curvature",
            "How the ground bends in every direction, on the mean, in 1/m: above 0 on a hilltop, below 0 in a hollow.",
        ),
    }
}

/// What it is called, and what it says.
fn statistic_text(statistic: Statistic) -> (&'static str, &'static str) {
    match statistic {
        Statistic::Mean => ("Mean", "The mean of the values around each pixel."),
        Statistic::Median => (
            "Median",
            "The middle one of the values around each pixel, or the mean of the two in the middle. Single wrong values \
             count for nothing.",
        ),
        Statistic::Lowest => ("Lowest", "The lowest of the values around each pixel."),
        Statistic::Highest => ("Highest", "The highest of the values around each pixel."),
        Statistic::Range => (
            "Range",
            "The highest of the values around each pixel, less the lowest.",
        ),
        Statistic::Spread => (
            "Spread",
            "The standard deviation of the values around each pixel: how far they lie from their mean.",
        ),
        Statistic::MostCommon => (
            "Most common value",
            "The value that most pixels around each one have, the lowest of those that tie. For whole numbers, such \
             as classes.",
        ),
    }
}

/// A round height between lines that gives about twenty of them, where the style says which values the band has.
fn usual_interval(chosen: Chosen) -> Option<f64> {
    let Chosen { raster, band } = chosen;
    let channel = (raster.style.channels().iter()).find(|channel| channel.band == band)?;
    let (scale, _) = raster.info.bands.get(band - 1)?.conversion;
    let range = channel.range?;
    let step = (range.high() - range.low()) * scale.abs() / 20.0;
    if !(step.is_finite() && step > 0.0) {
        return None;
    }
    let size = step.log10().floor() as i32;
    let rounds = [1.0, 2.0, 5.0, 10.0].map(|digit| {
        // A division gives 0.2, where a product would give 0.2 and some more.
        match size < 0 {
            true => digit / 10_f64.powi(-size),
            false => digit * 10_f64.powi(size),
        }
    });
    rounds.into_iter().find(|round| *round >= step)
}

/// The colours that suit an index.
fn look_of(index: Index) -> Style {
    let (ramp, is_reversed) = index.ramp();
    Style::from(Colours::Ramp {
        channel: Channel::new(1, Rule::USUAL),
        ramp,
        is_reversed,
        light: None,
    })
}

/// What a file of "Water flow" is called, and what it holds.
/// What lengths on the ground are typed in.
fn length_unit(ui: &Ui) -> geotiffy_core::Unit {
    sizes::measures(ui.ctx()).length()
}

fn flow_made_text(made: FlowMade) -> (&'static str, &'static str) {
    match made {
        FlowMade::Drained => (
            "Drained area",
            "The area whose water runs through each pixel, its own included: large along streams, small on ridges. In square metres where the layer has a coordinate system.",
        ),
        FlowMade::Directions => (
            "Direction of flow",
            "Where the water of each pixel goes, to the next pixel downhill: 1 to the east, 2 to the south-east, and so on clockwise to 128 to the north-east, and 0 where it leaves the layer.",
        ),
        FlowMade::Filled => (
            "Filled heights",
            "The heights with every hollow filled up to where it would spill over.",
        ),
        FlowMade::Streams => (
            "Streams",
            "Lines along the pixels that drain at least the area below, from one join to the next, darker as their order (Strahler) rises: 1 where nothing joins a stream, and one more where two of the same order meet. In a GeoPackage.",
        ),
        FlowMade::Basins => (
            "Basins",
            "Each pixel has the number of its basin, the land that drains to one outlet of a stream. Land that drains elsewhere, such as along the edge, has none.",
        ),
        FlowMade::BasinOutlines => (
            "Basin outlines",
            "A polygon around each basin, the land that drains to one outlet of a stream, with its number. In a GeoPackage.",
        ),
    }
}

/// How the new layer is drawn: streams stand out on the drained area, and each direction has its own colour.
fn look_of_flow(made: FlowMade) -> Option<Style> {
    match made {
        // Most pixels drain little, so the brightest few in a hundred are left out of the ramp.
        FlowMade::Drained => Some(Style::from(Colours::Ramp {
            channel: Channel::new(
                1,
                Rule::Percentiles {
                    low: 0.0,
                    high: 99.0,
                },
            ),
            ramp: Ramp::Davos,
            is_reversed: true,
            light: None,
        })),
        FlowMade::Directions | FlowMade::Basins => {
            Some(Style::from(Colours::Values(UniqueValues::new(1))))
        }
        FlowMade::Filled | FlowMade::Streams | FlowMade::BasinOutlines => None,
    }
}

/// What a band says about the part of the light that it plays.
fn signs_of<'a>(raster: &'a Candidate, band: usize) -> Signs<'a> {
    let kept = (raster.style.parts.iter()).find_map(|(part, it)| (*it == band).then_some(*part));
    Signs {
        about: &raster.info.bands[band - 1],
        file_name: raster.info.path.file_stem().and_then(|it| it.to_str()),
        is_alone: raster.info.bands.len() == 1,
        kept,
    }
}

/// What a formula calls the layers: their names, changed where it could not read them or tell them apart.
fn names(rasters: &[Candidate]) -> Vec<String> {
    let mut names: Vec<String> = Vec::with_capacity(rasters.len());
    for raster in rasters {
        let name = raster.name.replace('"', "'");
        let mut unique = name.clone();
        let mut number = 2;
        while names.contains(&unique) {
            unique = format!("{name} ({number})");
            number += 1;
        }
        names.push(unique);
    }
    names
}
