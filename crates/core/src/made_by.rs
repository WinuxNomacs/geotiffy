//! How a file was made: the program, the tool and its settings, the date and the files it read. A tool writes it into
//! the file it makes only when asked, since it names the files read and travels with the file. It names them without
//! their folders, which hold user names.
//!
//! It is kept as JSON in the metadata of the GeoTIFF, in a domain of its own: GDAL's tools copy only the default domain
//! from a source, so a file made without a record does not carry its source's as if it were its own.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use gdal::{Dataset, Metadata};
use serde::{Deserialize, Serialize};

use crate::crs::Crs;
use crate::error::printable;
use crate::raster::Raster;

/// The domain of the metadata that holds it, and its name there.
pub(crate) const DOMAIN: &str = "GEOTIFFY";
pub(crate) const ITEM: &str = "MADE_BY";

/// The longest record written, in bytes of JSON. GDAL keeps metadata in one tag of the TIFF, and other programs read
/// it whole; older steps are left out to stay below this.
pub const LONGEST_RECORD: usize = 32_000;

/// The most steps kept, this one included.
pub const MOST_RECORDED_STEPS: usize = 20;

/// The most names of files read that one step keeps. The rest are counted.
pub const MOST_NAMES: usize = 100;

/// A record longer than this is not read at all: it was not written by Geotiffy.
const LONGEST_READ: usize = 1 << 20;

/// One step: what made a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MadeBy {
    pub program: String,
    pub version: String,
    /// The tool, by the name of its command.
    pub tool: String,
    /// When, in UTC, as `2026-12-22T10:31:05Z`.
    pub date: String,
    /// The tool's settings, in words, in the order it gives them.
    #[serde(default)]
    pub settings: Vec<Setting>,
    /// The files read, by name only, each with its own record when it has one.
    #[serde(default)]
    pub read: Vec<FileRead>,
    /// How many more files were read than are named.
    #[serde(default)]
    pub more_read: usize,
    /// Whether the steps before this one were left out, to keep the record short.
    #[serde(default)]
    pub cut: bool,
}

/// One setting of a tool, in words.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Setting {
    pub name: String,
    pub value: String,
}

/// A file a tool read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileRead {
    pub name: String,
    #[serde(default)]
    pub made_by: Option<Box<MadeBy>>,
}

/// What a tool is about to write: the tool, its settings in words, and the files it reads. Each tool gives its own.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Recording {
    tool: String,
    settings: Vec<Setting>,
    read: Vec<FileRead>,
}

impl Recording {
    pub(crate) fn new(tool: &str) -> Self {
        Recording {
            tool: tool.to_owned(),
            settings: Vec::new(),
            read: Vec::new(),
        }
    }

    /// Adds a setting, in words.
    pub(crate) fn with(mut self, name: &str, value: impl Into<String>) -> Self {
        self.settings.push(Setting {
            name: name.to_owned(),
            value: value.into(),
        });
        self
    }

    /// Adds settings, in words.
    pub(crate) fn with_all(mut self, settings: Vec<Setting>) -> Self {
        self.settings.extend(settings);
        self
    }

    /// Puts these settings before the others.
    pub(crate) fn with_first(mut self, settings: Vec<Setting>) -> Self {
        self.settings.splice(0..0, settings);
        self
    }

    /// A raster the tool reads, with its own record.
    pub(crate) fn reading(mut self, raster: &Raster) -> Self {
        self.read.push(FileRead {
            name: name_of(&raster.info().path),
            made_by: MadeBy::of(raster.dataset()).map(Box::new),
        });
        self
    }

    /// Another file the tool reads, such as one of outlines.
    pub(crate) fn reading_file(mut self, file: &Path) -> Self {
        self.read.push(FileRead {
            name: name_of(file),
            made_by: None,
        });
        self
    }

    /// The record of a file made now.
    pub(crate) fn made(&self) -> MadeBy {
        let mut read = self.read.clone();
        let more_read = read.len().saturating_sub(MOST_NAMES);
        read.truncate(MOST_NAMES);
        let mut made = MadeBy {
            program: "Geotiffy".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            tool: self.tool.clone(),
            date: now(),
            settings: self.settings.clone(),
            read,
            more_read,
            cut: false,
        };
        made.bound();
        made
    }

    /// Writes the record into `dataset`, which must not be closed yet: GDAL writes its metadata as it closes it.
    pub(crate) fn write(&self, dataset: &mut Dataset) -> crate::Result<()> {
        let made = self.made();
        dataset
            .set_metadata_item(ITEM, &made.text(), DOMAIN)
            .map_err(|error| {
                crate::Error::new(format!(
                    "the record of how it was made cannot be written: {error}"
                ))
            })
    }

    /// For `gdal_translate`, which then writes it. Its copy goes through a VRT, whose other domains a GeoTIFF takes only when
    /// told.
    pub(crate) fn arguments(&self) -> Vec<String> {
        let made = self.made();
        [
            "-dmo".to_owned(),
            format!("{DOMAIN}:{ITEM}={}", made.text()),
            "-co".to_owned(),
            "COPY_SRC_MDD=YES".to_owned(),
        ]
        .into()
    }
}

impl MadeBy {
    /// The record a file holds, if it holds one that can be read. A damaged or foreign one counts as none.
    pub(crate) fn of(dataset: &Dataset) -> Option<MadeBy> {
        let text = dataset.metadata_item(ITEM, DOMAIN)?;
        MadeBy::from_text(&text)
    }

    /// Reads a record, keeping it within the bounds of one that Geotiffy writes.
    pub fn from_text(text: &str) -> Option<MadeBy> {
        if text.len() > LONGEST_READ {
            return None;
        }
        let mut made: MadeBy = serde_json::from_str(text).ok()?;
        made.bound();
        Some(made)
    }

    /// As JSON.
    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Whether steps were left out anywhere in it, to keep it short.
    pub fn is_cut(&self) -> bool {
        self.cut
            || (self.read.iter().filter_map(|read| read.made_by.as_deref())).any(MadeBy::is_cut)
    }

    /// The steps, this one included, along the longest chain of files read.
    pub fn steps(&self) -> usize {
        let before = self.read.iter().filter_map(|read| read.made_by.as_deref());
        1 + before.map(MadeBy::steps).max().unwrap_or(0)
    }

    /// Leaves out the oldest steps until the record is within its bounds. Names keep only what can be shown.
    fn bound(&mut self) {
        self.tidy();
        self.keep_steps(MOST_RECORDED_STEPS);
        let mut steps = self.steps();
        while steps > 1 && self.text().len() > LONGEST_RECORD {
            steps -= 1;
            self.keep_steps(steps);
        }
        // Only settings of one's own, such as a formula, can be this long. As many go as it takes, since writing the whole
        // record for each would take forever with many.
        while let too_many @ 1.. = self.text().len().saturating_sub(LONGEST_RECORD)
            && !self.settings.is_empty()
        {
            let mut left_out = 0;
            while left_out < too_many
                && let Some(setting) = self.settings.pop()
            {
                left_out += serde_json::to_string(&setting).map_or(0, |text| text.len() + 1);
            }
            self.cut = true;
        }
        while self.text().len() > LONGEST_RECORD && !self.read.is_empty() {
            self.read.pop();
            self.more_read += 1;
        }
    }

    /// Keeps this many steps, this one included.
    fn keep_steps(&mut self, steps: usize) {
        for read in &mut self.read {
            if steps <= 1 {
                if read.made_by.take().is_some() {
                    self.cut = true;
                }
            } else if let Some(before) = &mut read.made_by {
                before.keep_steps(steps - 1);
            }
        }
    }

    /// Takes out what a terminal or a window would show wrongly, and folders from names, in this step and those before.
    fn tidy(&mut self) {
        for text in [
            &mut self.program,
            &mut self.version,
            &mut self.tool,
            &mut self.date,
        ] {
            *text = printable(text);
        }
        self.read.truncate(MOST_NAMES);
        for setting in &mut self.settings {
            setting.name = printable(&setting.name);
            setting.value = printable(&setting.value);
        }
        for read in &mut self.read {
            read.name = name_of(Path::new(&printable(&read.name)));
            if let Some(before) = &mut read.made_by {
                before.tidy();
            }
        }
    }
}

/// A coordinate system in words: its name, and its EPSG code when it has one.
pub(crate) fn crs_words(crs: &Crs) -> String {
    match crs.epsg {
        Some(code) => format!("{} (EPSG:{code})", crs.name),
        None => crs.name.clone(),
    }
}

/// A place on a raster, given in its pixels, in words: in the coordinates of the raster when it has a position.
pub(crate) fn place_words(raster: &Raster, at: (f64, f64)) -> String {
    let number = crate::identify::number_text;
    match raster.transform() {
        Some(transform) => {
            let (x, y) = crate::placed::Affine(transform).apply(at);
            format!("{}, {}", number(x), number(y))
        }
        None => format!("column {}, row {}", number(at.0), number(at.1)),
    }
}

/// Takes the record out of a file opened to be changed, if it has one.
pub(crate) fn forget(dataset: &mut Dataset) -> crate::Result<()> {
    if !has_record(dataset) {
        return Ok(());
    }
    let (item, domain) = (c"MADE_BY", c"GEOTIFFY");
    // SAFETY: the handle belongs to `dataset`, and the texts end with a zero. A null value takes the item away.
    let outcome = unsafe {
        gdal_sys::GDALSetMetadataItem(
            dataset.c_dataset(),
            item.as_ptr(),
            std::ptr::null(),
            domain.as_ptr(),
        )
    };
    crate::compute::succeeded(outcome)
}

/// Whether a file holds a record, readable or not.
pub(crate) fn has_record(dataset: &Dataset) -> bool {
    dataset.metadata_item(ITEM, DOMAIN).is_some()
}

/// For `gdal_translate`, so that a copy of a file with a record does not carry it: only a direct copy of a GeoTIFF takes
/// every domain of its metadata, and this makes it go through a VRT, which takes the default one alone.
pub(crate) fn leave_out() -> Vec<String> {
    vec!["-dmo".to_owned(), format!("{DOMAIN}:{ITEM}=")]
}

/// A file's name without its folders.
pub fn name_of(file: &Path) -> String {
    let name = file
        .file_name()
        .map_or_else(|| file.as_os_str(), |name| name);
    // A name written on another system may use the other kind of slash.
    let name = name.to_string_lossy();
    name.rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// Now, in UTC, as `2026-12-22T10:31:05Z`.
fn now() -> String {
    let seconds = (SystemTime::now().duration_since(UNIX_EPOCH)).map_or(0, |it| it.as_secs());
    let time = seconds % 86_400;
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        date_of((seconds / 86_400) as i64),
        time / 3600,
        time / 60 % 60,
        time % 60
    )
}

/// The date of today where this computer is, as `2026-12-22`: a report made in the evening does not bear the date of tomorrow.
pub fn today() -> String {
    let seconds = (SystemTime::now().duration_since(UNIX_EPOCH)).map_or(0, |it| it.as_secs());
    let mut local = std::mem::MaybeUninit::zeroed();
    // SAFETY: GDAL reads the number of seconds and writes the parts of the date, both of which outlive the call. All of them are
    // whole numbers or pointers, for which zeroes are valid when it writes nothing.
    let local = unsafe {
        gdal_sys::VSILocalTime(&(seconds as gdal_sys::time_t), local.as_mut_ptr());
        local.assume_init()
    };
    match local.tm_mday {
        // No date has a day 0: it could not be told.
        0 => now()[..10].to_owned(),
        day => format!(
            "{:04}-{:02}-{day:02}",
            local.tm_year + 1900,
            local.tm_mon + 1
        ),
    }
}

/// The year, the month, the day, and the hour, the minute and the second of a time, given in seconds since 1970, where this
/// computer is. `None` when that cannot be told.
pub(crate) fn local_time(seconds: u64) -> Option<[i64; 6]> {
    let mut local = std::mem::MaybeUninit::zeroed();
    // SAFETY: as in `today`.
    let local = unsafe {
        gdal_sys::VSILocalTime(&(seconds as gdal_sys::time_t), local.as_mut_ptr());
        local.assume_init()
    };
    (local.tm_mday != 0).then(|| {
        [
            i64::from(local.tm_year) + 1900,
            i64::from(local.tm_mon) + 1,
            i64::from(local.tm_mday),
            i64::from(local.tm_hour),
            i64::from(local.tm_min),
            i64::from(local.tm_sec),
        ]
    })
}

/// The date so many days after 1970-01-01, as `2026-12-22`.
fn date_of(days: i64) -> String {
    let (year, month, day) = civil(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// The year, month and day so many days after 1970-01-01, in the Gregorian calendar (Howard Hinnant's `civil_from_days`).
pub(crate) fn civil(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days - era * 146_097;
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let day_of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(tool: &str, read: Vec<FileRead>) -> MadeBy {
        MadeBy {
            program: "Geotiffy".into(),
            version: "0.1.0".into(),
            tool: tool.into(),
            date: "2026-12-22T10:31:05Z".into(),
            settings: vec![],
            read,
            more_read: 0,
            cut: false,
        }
    }

    fn chain(steps: usize) -> MadeBy {
        let mut made = step(
            "calculate",
            vec![FileRead {
                name: "first.tif".into(),
                made_by: None,
            }],
        );
        for _ in 1..steps {
            made = step(
                "calculate",
                vec![FileRead {
                    name: "a.tif".into(),
                    made_by: Some(Box::new(made)),
                }],
            );
        }
        made
    }

    #[test]
    fn a_long_chain_of_steps_is_cut_and_says_so() {
        let made = MadeBy::from_text(&chain(30).text()).unwrap();
        assert_eq!(made.steps(), MOST_RECORDED_STEPS);
        let mut last = &made;
        while let Some(before) = last.read[0].made_by.as_deref() {
            assert!(!last.cut);
            last = before;
        }
        assert!(last.cut);
    }

    #[test]
    fn a_record_with_thousands_of_settings_is_cut_at_once() {
        let mut made = step("edit", vec![]);
        let setting = |number: usize| Setting {
            name: format!("Edit {number}"),
            value: String::new(),
        };
        made.settings = (0..20_000).map(setting).collect();
        let started = std::time::Instant::now();
        let read = MadeBy::from_text(&made.text()).unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert!(read.is_cut());
        // No more than has to go.
        let length = read.text().len();
        assert!((LONGEST_RECORD - 100..=LONGEST_RECORD).contains(&length));
        assert_eq!(read.settings[..], made.settings[..read.settings.len()]);
    }

    #[test]
    fn a_record_too_long_keeps_fewer_steps() {
        let wide = |made: MadeBy| {
            let read = (0..MOST_NAMES).map(|number| FileRead {
                name: format!("tile-{number:04}-with-a-long-name.tif"),
                made_by: Some(Box::new(made.clone())),
            });
            step("merge", read.collect())
        };
        let made = MadeBy::from_text(&wide(chain(5)).text()).unwrap();
        assert!(made.text().len() <= LONGEST_RECORD);
        assert!(made.is_cut());
        assert!(made.steps() < 6);
        assert_eq!(made.read.len() + made.more_read, MOST_NAMES);
    }

    #[test]
    fn names_from_a_record_lose_their_folders_and_control_characters() {
        let mut made = step(
            "calculate",
            vec![FileRead {
                name: "C:\\Users\\someone\\hills.tif".into(),
                made_by: None,
            }],
        );
        made.settings.push(Setting {
            name: "Formula".into(),
            value: "A\u{1b}[31m+1".into(),
        });
        let made = MadeBy::from_text(&made.text()).unwrap();
        assert_eq!(made.read[0].name, "hills.tif");
        assert_eq!(made.settings[0].value, "A [31m+1");
    }

    #[test]
    fn a_damaged_record_is_none() {
        assert_eq!(MadeBy::from_text("{\"program\": \"Geotiffy\""), None);
        assert_eq!(MadeBy::from_text(&"[".repeat(LONGEST_READ + 1)), None);
        assert_eq!(MadeBy::from_text(&"[".repeat(10_000)), None);
    }

    #[test]
    fn dates_are_those_of_the_calendar() {
        assert_eq!(date_of(0), "1970-01-01");
        assert_eq!(date_of(11_016), "2000-02-29");
        assert_eq!(date_of(20_809), "2026-12-22");
        assert_eq!(date_of(-1), "1969-12-31");
    }
}
