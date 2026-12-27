//! The dialog "Points from a table": how a CSV or TXT file is read as points, before it becomes a layer.

use crate::app::keyboard::Following;
use std::path::PathBuf;

use eframe::egui::{self, Id, RichText, Ui};
use geotiffy_core::{
    Area, Crs, DecimalMark, PointTable, Separator, TableGuess, TableLayout, TableSample,
    convert_points,
};

use super::App;
use super::jobs::Job;
use super::layers::warning;
use super::styling::choice;

/// How many rows of the table the dialog shows.
const ROWS_SHOWN: usize = 5;

/// The most letters of a field that it shows.
const LONGEST_FIELD: usize = 20;

/// Of the columns that hold numbers, so many are tried as the columns of the place when nothing names them.
const COLUMNS_TRIED: usize = 8;

/// A table that is being read, to ask how its rows become points.
pub struct ReadingTable {
    pub file: PathBuf,
    job: Job<Result<PointTable, String>>,
}

/// What the numbers of the table are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum System {
    /// That of the map, whatever it is or becomes.
    OfMap,
    Wgs84,
    /// The one with the code that was typed.
    Code,
}

/// The dialog, with the table in memory.
pub struct TableDialog {
    file: PathBuf,
    table: PointTable,
    guess: TableGuess,
    east: Option<usize>,
    north: Option<usize>,
    height: Option<usize>,
    system: System,
    code: String,
    /// The coordinate system of the code, or why it is none.
    of_code: Option<Result<Crs, String>>,
    rows: Vec<Vec<String>>,
    /// The coordinate system of the map, and where its layers are, as when the dialog opened.
    map: Option<Crs>,
    everything: Option<Area>,
    seen: Option<Seen>,
}

/// What the first rows are as points, read as the dialog says now.
struct Seen {
    sample: TableSample,
    /// How many of them lie where the layers of the map are. `None` without layers, or when that cannot be told.
    on_map: Option<usize>,
}

enum Change {
    Separator(Separator),
    Decimal(DecimalMark),
    Header(bool),
    East(usize),
    North(usize),
    Height(Option<usize>),
    System(System),
    Code,
}

pub fn separator_name(separator: Separator) -> &'static str {
    match separator {
        Separator::Comma => "Commas",
        Separator::Semicolon => "Semicolons",
        Separator::Tab => "Tabs",
        Separator::Spaces => "Spaces",
    }
}

fn decimal_name(decimal: DecimalMark) -> &'static str {
    match decimal {
        DecimalMark::Point => "A point, as in 12.5",
        DecimalMark::Comma => "A comma, as in 12,5",
    }
}

fn is_inside(area: &Area, (x, y): (f64, f64)) -> bool {
    (area.west..=area.east).contains(&x) && (area.south..=area.north).contains(&y)
}

fn wgs84() -> Option<Crs> {
    Crs::from_epsg(4326).ok()
}

impl TableDialog {
    fn new(file: PathBuf, table: PointTable, map: Option<Crs>, everything: Option<Area>) -> Self {
        let guess = table.guess(None, None);
        let mut dialog = TableDialog {
            file,
            table,
            east: None,
            north: None,
            height: None,
            guess,
            system: System::OfMap,
            code: String::new(),
            of_code: None,
            rows: Vec::new(),
            map,
            everything,
            seen: None,
        };
        dialog.take_guess();
        dialog
    }

    /// Starts from what the table seems to be.
    fn take_guess(&mut self) {
        let guess = &self.guess;
        (self.east, self.north, self.height) = (guess.east, guess.north, guess.height);
        let rows = ROWS_SHOWN + usize::from(guess.has_header);
        let mut rows = self.table.rows(guess.separator, rows);
        if guess.has_header && !rows.is_empty() {
            rows.remove(0);
        }
        self.rows = rows;
        self.find_places();
        self.look();
    }

    /// Where nothing names the columns of the place, takes those whose points fall on the layers of the map, and says
    /// what the numbers are in.
    fn find_places(&mut self) {
        let named = |column: Option<usize>, known: &[&str]| {
            let name = column.and_then(|column| self.guess.names.get(column));
            name.is_some_and(|name| known.iter().any(|it| name.eq_ignore_ascii_case(it)))
        };
        // Longitudes and latitudes are those of WGS 84, unless somebody says otherwise.
        let is_in_degrees = self.guess.has_header
            && named(self.east, &["lon", "long", "lng", "longitude"])
            && named(self.north, &["lat", "latitude"]);
        self.system = match is_in_degrees {
            true => System::Wgs84,
            false => System::OfMap,
        };
        if self.everything.is_none() || is_in_degrees {
            return;
        }
        let numbers: Vec<usize> = (self.guess.numbers.iter().copied())
            .take(COLUMNS_TRIED)
            .collect();
        let allowed = |known: Option<usize>, column: usize| known.is_none_or(|it| it == column);
        // The first that has the most: columns as they are named, and the system of the map, come first.
        let mut best = (0, self.east, self.north, System::OfMap);
        for &east in numbers.iter().filter(|&&it| allowed(self.east, it)) {
            for &north in numbers.iter().filter(|&&it| allowed(self.north, it)) {
                if east == north || Some(east) == self.height || Some(north) == self.height {
                    continue;
                }
                let layout = self.layout_of(east, north);
                let sample = self.table.sample(&layout);
                for system in [System::OfMap, System::Wgs84] {
                    let assumed = match system {
                        System::Wgs84 => wgs84(),
                        _ => None,
                    };
                    let hits = self.on_map(&sample.places, assumed.as_ref());
                    if hits.unwrap_or(0) > best.0 {
                        best = (hits.unwrap_or(0), Some(east), Some(north), system);
                    }
                }
            }
        }
        if best.0 > 0 {
            (_, self.east, self.north, self.system) = best;
        }
    }

    /// How many of these places lie where the layers of the map are, when their numbers are in a coordinate system, or
    /// in that of the map.
    fn on_map(&self, places: &[(f64, f64)], assumed: Option<&Crs>) -> Option<usize> {
        let everything = self.everything.as_ref()?;
        let count = |places: &mut dyn Iterator<Item = (f64, f64)>| {
            places.filter(|place| is_inside(everything, *place)).count()
        };
        match (assumed, &self.map) {
            (Some(assumed), Some(map)) if assumed != map => {
                let converted = convert_points(assumed, map, places).ok()?;
                Some(count(&mut converted.into_iter().flatten()))
            }
            _ => Some(count(&mut places.iter().copied())),
        }
    }

    fn layout_of(&self, east: usize, north: usize) -> TableLayout {
        TableLayout {
            separator: self.guess.separator,
            decimal: self.guess.decimal,
            has_header: self.guess.has_header,
            east,
            north,
            height: self.height,
        }
    }

    /// How the table is read, once the columns of the place are chosen and each is another.
    fn layout(&self) -> Option<TableLayout> {
        let (east, north) = (self.east?, self.north?);
        let is_twice = east == north || self.height.is_some_and(|it| it == east || it == north);
        (!is_twice).then(|| self.layout_of(east, north))
    }

    /// The coordinate system that was chosen for the numbers. `None` for that of the map.
    fn assumed(&self) -> Option<Crs> {
        match self.system {
            System::OfMap => None,
            System::Wgs84 => wgs84(),
            System::Code => self.of_code.clone()?.ok(),
        }
    }

    /// Reads the first rows as the dialog says now.
    fn look(&mut self) {
        self.seen = self.layout().map(|layout| {
            let sample = self.table.sample(&layout);
            let on_map = self.on_map(&sample.places, self.assumed().as_ref());
            Seen { sample, on_map }
        });
    }

    fn is_ready(&self) -> bool {
        let has_places = (self.seen.as_ref()).is_some_and(|seen| !seen.sample.places.is_empty());
        let has_system = self.system != System::Code || matches!(self.of_code, Some(Ok(_)));
        has_places && has_system
    }

    fn apply(&mut self, change: Change) {
        let guess = &self.guess;
        match change {
            // What stands between the fields decides everything else, so that is guessed again.
            Change::Separator(separator) => {
                self.guess = self.table.guess(Some(separator), None);
                return self.take_guess();
            }
            Change::Decimal(decimal) => {
                self.guess = self.table.guess(Some(guess.separator), Some(decimal));
                return self.take_guess();
            }
            Change::Header(has_header) => {
                let (separator, decimal) = (Some(guess.separator), Some(guess.decimal));
                self.guess = self.table.guess_as(separator, decimal, Some(has_header));
                return self.take_guess();
            }
            Change::East(column) => self.east = Some(column),
            Change::North(column) => self.north = Some(column),
            Change::Height(column) => self.height = column,
            Change::System(system) => self.system = system,
            Change::Code => {
                self.system = System::Code;
                let code = self.code.trim().trim_start_matches("EPSG:");
                self.of_code = match code {
                    "" => None,
                    code => Some(match code.parse() {
                        Ok(code) => Crs::from_epsg(code).map_err(|error| error.to_string()),
                        Err(_) => Err("A code is a number, such as 25832".into()),
                    }),
                };
            }
        }
        self.look();
    }

    /// Whether to add the layer (`true`) or to leave it (`false`). `None` while the user has not said.
    fn show(&mut self, ui: &mut Ui) -> Option<bool> {
        let mut change = None;
        ui.set_width(520.0);
        ui.heading("Points from a table");
        let name = self.file.file_name().unwrap_or_default().to_string_lossy();
        ui.label(name)
            .on_hover_text(self.file.display().to_string());
        ui.add_space(4.0);

        let guess = &self.guess;
        choice(ui, "Separator", separator_name(guess.separator), |ui| {
            for separator in Separator::ALL {
                let is_it = guess.separator == separator;
                if ui
                    .selectable_label(is_it, separator_name(separator))
                    .clicked()
                {
                    change = Some(Change::Separator(separator));
                }
            }
        });
        choice(ui, "Decimal mark", decimal_name(guess.decimal), |ui| {
            for decimal in DecimalMark::ALL {
                let is_it = guess.decimal == decimal;
                if ui.selectable_label(is_it, decimal_name(decimal)).clicked() {
                    change = Some(Change::Decimal(decimal));
                }
            }
        });
        let mut has_header = guess.has_header;
        if ui
            .checkbox(&mut has_header, "The first row names the columns")
            .changed()
        {
            change = Some(Change::Header(has_header));
        }

        ui.add_space(4.0);
        egui::ScrollArea::horizontal().show_following(ui, |ui| {
            egui::Grid::new("rows of the table")
                .striped(true)
                .show(ui, |ui| {
                    let short = |text: &str| match text.chars().count() > LONGEST_FIELD {
                        true => format!(
                            "{}...",
                            text.chars().take(LONGEST_FIELD).collect::<String>()
                        ),
                        false => text.to_owned(),
                    };
                    for name in &guess.names {
                        ui.label(RichText::new(short(name)).strong());
                    }
                    ui.end_row();
                    for row in &self.rows {
                        for field in row.iter().take(guess.names.len()) {
                            ui.label(short(field));
                        }
                        ui.end_row();
                    }
                });
        });
        ui.add_space(4.0);

        let name_of = |column: Option<usize>, without: &'static str| {
            let name = column.and_then(|column| guess.names.get(column));
            name.map_or(without, String::as_str)
        };
        let columns = guess.names.iter().enumerate();
        choice(ui, "Easting", name_of(self.east, "Choose a column"), |ui| {
            for (column, name) in columns.clone() {
                if ui
                    .selectable_label(self.east == Some(column), name)
                    .clicked()
                {
                    change = Some(Change::East(column));
                }
            }
        });
        choice(
            ui,
            "Northing",
            name_of(self.north, "Choose a column"),
            |ui| {
                for (column, name) in columns.clone() {
                    if ui
                        .selectable_label(self.north == Some(column), name)
                        .clicked()
                    {
                        change = Some(Change::North(column));
                    }
                }
            },
        );
        choice(ui, "Height", name_of(self.height, "None"), |ui| {
            if ui.selectable_label(self.height.is_none(), "None").clicked() {
                change = Some(Change::Height(None));
            }
            for (column, name) in columns.clone() {
                if ui
                    .selectable_label(self.height == Some(column), name)
                    .clicked()
                {
                    change = Some(Change::Height(Some(column)));
                }
            }
        });

        ui.separator();
        ui.label("Its numbers are in:");
        let of_map = match &self.map {
            Some(crs) => format!("The coordinate system of the map: {}", crs.name),
            None => "The coordinate system of the map, which has none yet".to_owned(),
        };
        let degrees = "WGS 84, as longitudes and latitudes (EPSG:4326)";
        for (system, text) in [(System::OfMap, of_map.as_str()), (System::Wgs84, degrees)] {
            if crate::app::look::radio(ui, self.system == system, text).clicked() {
                change = Some(Change::System(system));
            }
        }
        ui.horizontal(|ui| {
            let other = crate::app::look::radio(
                ui,
                self.system == System::Code,
                "Another, with the EPSG code:",
            );
            if other.clicked() {
                change = Some(Change::Code);
            }
            let edit = egui::TextEdit::singleline(&mut self.code).desired_width(80.0);
            if ui.add(edit).labelled_by(other.id).changed() {
                change = Some(Change::Code);
            }
            if let (System::Code, Some(Ok(crs))) = (self.system, &self.of_code) {
                ui.label(RichText::new(&crs.name).weak());
            }
        });
        if let (System::Code, Some(Err(problem))) = (self.system, &self.of_code) {
            warning(ui, problem);
        }

        ui.separator();
        self.show_what_is_seen(ui);
        ui.add_space(8.0);
        let answer = ui
            .horizontal(|ui| {
                let add = ui.add_enabled(self.is_ready(), egui::Button::new("Add as a layer"));
                if add.clicked() {
                    Some(true)
                } else if ui.button("Cancel").clicked() {
                    Some(false)
                } else {
                    None
                }
            })
            .inner;
        if let Some(change) = change {
            self.apply(change);
            ui.ctx().request_repaint();
        }
        answer
    }

    /// How many of the first rows are points, where they lie, and what keeps the table from becoming a layer.
    fn show_what_is_seen(&self, ui: &mut Ui) {
        let Some(seen) = &self.seen else {
            let text = match (self.east, self.north) {
                (Some(_), Some(_)) => "A column can be only one of easting, northing and height.",
                _ if self.guess.names.len() < 2 => {
                    "Read like this, the table has fewer than two columns. Try another separator."
                }
                _ => {
                    "Choose the columns of easting and northing: nothing in the table says which they are."
                }
            };
            return warning(ui, text);
        };
        let (rows, places) = (seen.sample.rows, &seen.sample.places);
        let of = match seen.sample.is_whole {
            true => "its",
            false => "the first",
        };
        if places.is_empty() {
            return warning(
                ui,
                &format!(
                    "None of {of} {rows} rows has numbers in the columns of easting and northing."
                ),
            );
        }
        let count = match places.len() == rows {
            true => format!("All of {of} {rows} rows are points."),
            false => format!(
                "{} of {of} {rows} rows are points. The others are left out.",
                places.len()
            ),
        };
        ui.label(count);
        let span = |of: fn(&(f64, f64)) -> f64| {
            let all = places.iter().map(of);
            let (low, high) = all.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), it| {
                (low.min(it), high.max(it))
            });
            format!("from {low} to {high}")
        };
        ui.label(format!(
            "Eastings {}, northings {}.",
            span(|place| place.0),
            span(|place| place.1)
        ));
        match seen.on_map {
            Some(0) => warning(
                ui,
                "None of them lies where the layers of the map are. Check the columns and the coordinate system.",
            ),
            Some(count) if count == places.len() => {
                ui.label("They lie where the layers of the map are.");
            }
            Some(count) => {
                ui.label(format!(
                    "{count} of them lie where the layers of the map are."
                ));
            }
            None => {}
        }
    }
}

impl App {
    /// Starts reading a table, to ask how its rows become points.
    pub(super) fn ask_about_table(&mut self, file: PathBuf, context: &egui::Context) {
        let path = file.clone();
        let job = Job::start(context, move || {
            PointTable::read(&path).map_err(|error| error.to_string())
        });
        self.reading_table = Some(ReadingTable { file, job });
    }

    /// Opens the dialog for a table that has been read.
    pub(super) fn receive_table(&mut self) {
        let Some(reading) = self.reading_table.take() else {
            return;
        };
        let failed = match reading.job.result() {
            None => return self.reading_table = Some(reading),
            Some(Some(Ok(table))) => {
                let (map, everything) = (self.map.crs().cloned(), self.everything());
                let dialog = TableDialog::new(reading.file, table, map, everything);
                return self.table_dialog = Some(dialog);
            }
            Some(Some(Err(message))) => message,
            Some(None) => format!("Opening {} stopped unexpectedly", reading.file.display()),
        };
        self.forget(&reading.file);
        self.messages.push(failed);
    }

    /// Shows the dialog, and makes the layer when the user says so.
    pub(super) fn show_table_dialog(&mut self, context: &egui::Context) {
        let Some(dialog) = &mut self.table_dialog else {
            return;
        };
        let modal =
            egui::Modal::new(Id::unique("points from a table")).show(context, |ui| dialog.show(ui));
        // Closed without an answer, the table is left.
        let closed = modal.should_close().then_some(false);
        let Some(is_wanted) = modal.inner.or(closed) else {
            return;
        };
        let Some(dialog) = self.table_dialog.take() else {
            return;
        };
        if let (true, Some(layout)) = (is_wanted, dialog.layout()) {
            let reading = dialog.table.reading(&layout);
            // What its numbers are in goes with the file, as with a file that a tool wrote.
            self.written_in.retain(|(known, _)| *known != dialog.file);
            let assumed = dialog.assumed();
            (self.written_in).extend(assumed.map(|crs| (dialog.file.clone(), crs)));
            self.open_vector(dialog.file, None, Some(reading), None, context);
        }
        context.request_repaint();
    }
}
