//! What the window shows sizes in: metric units or those of the United States, as "Settings" says. What a tool works out is shown
//! in them, and so are the fields beside it. What a file holds stays in the unit of the file.

use eframe::egui::{self, Id};
use geotiffy_core::{Crs, Measure, Measures, Unit, Units, metres_in};

use super::status::number_text;

/// Tells all that is drawn after it what to show sizes in.
pub fn show_in(context: &egui::Context, measures: Measures) {
    context.data_mut(|data| data.insert_temp(Id::NULL, measures));
}

/// What sizes are shown in.
pub fn measures(context: &egui::Context) -> Measures {
    context
        .data(|data| data.get_temp(Id::NULL))
        .unwrap_or_default()
}

/// The units of a new scale bar.
pub fn units_of_bars(measures: Measures) -> Units {
    match measures {
        Measures::Metric => Units::Metric,
        Measures::Us => Units::Imperial,
    }
}

pub fn length_text(measures: Measures, length: Option<Measure>) -> String {
    let Some(Measure { value, in_metres }) = length else {
        return "not known here".into();
    };
    if !in_metres {
        return format!("{value:.2} units of the map");
    }
    let unit = measures.suiting_length(value);
    let decimals = if unit.size >= 1000.0 { 3 } else { 2 };
    format!("{:.decimals$} {}", unit.of(value), unit.name)
}

pub fn area_text(measures: Measures, area: Option<Measure>) -> String {
    let Some(Measure { value, in_metres }) = area else {
        return "not known here".into();
    };
    if !in_metres {
        return format!("{value:.2} square units of the map");
    }
    let unit = measures.suiting_area(value);
    let decimals = if unit.size >= 1000.0 { 4 } else { 2 };
    format!("{:.decimals$} {}", unit.of(value), unit.name)
}

/// In cubic metres or yards, or in cubic units of a file that does not say enough for that.
pub fn volume_text(measures: Measures, volume: f64, in_metres: bool) -> String {
    with_few_decimals(volume, measures.of_results(in_metres).1)
}

/// In tonnes or tons, to the kilogram or so while that means something.
pub fn weight_text(measures: Measures, tonnes: f64) -> String {
    with_few_decimals(tonnes, measures.weight())
}

fn with_few_decimals(size: f64, unit: Unit) -> String {
    let count = unit.of(size);
    // Nobody knows a large one to the litre.
    let decimals = if count.abs() < 1e5 { 2 } else { 0 };
    format!("{count:.decimals$} {}", unit.name)
}

/// A number without the digits that converting it adds at its end.
pub fn plain_text(value: f64) -> String {
    number_text(format!("{value:.6e}").parse().unwrap_or(value))
}

/// A length in metres as an example or a usual value, without decimals that nobody would type.
pub fn usual_text(measures: Measures, metres: f64) -> String {
    let unit = measures.length();
    format!("{} {}", rounded(unit.of(metres), 2), unit.name)
}

/// The unit that a number is shown or typed in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shown {
    /// Empty when it is not known.
    pub name: String,
    /// What one of it is in the metric unit, unless that is not known.
    size: Option<f64>,
}

impl From<Unit> for Shown {
    fn from(unit: Unit) -> Self {
        Shown {
            name: unit.name.to_owned(),
            size: Some(unit.size),
        }
    }
}

impl Shown {
    /// `text` with the unit behind it.
    pub fn after(&self, text: &str) -> String {
        format!("{text} {}", self.name).trim_end().to_owned()
    }
}

/// How many metres one of the unit of the heights of a file is, which are in metres when it names none.
pub fn metres_of(unit: Option<&str>) -> f64 {
    size_in(unit, true).unwrap_or(1.0)
}

/// The unit of the distances of a grid, which tools take them in.
pub struct Grid {
    size: Option<f64>,
}

impl Grid {
    /// Without a coordinate system nothing says how large a unit is.
    pub fn of(crs: Option<&Crs>) -> Self {
        Grid {
            size: crs.map(Crs::metres_per_unit),
        }
    }

    /// What its distances are typed in.
    pub fn shown(&self, measures: Measures) -> Shown {
        match self.size {
            Some(_) => measures.length().into(),
            None => Shown::default(),
        }
    }
}

/// How many metres one of the unit of a file is, unless that is not known.
fn size_in(unit: Option<&str>, in_metres: bool) -> Option<f64> {
    match unit.map(str::trim).filter(|unit| !unit.is_empty()) {
        Some(unit) => metres_in(unit),
        None => in_metres.then_some(1.0),
    }
}

/// How differences of heights in the unit of a file are shown, such as the depth of a cut.
#[derive(Debug, Clone, PartialEq)]
pub struct Differences {
    pub shown: Shown,
    /// How many of the unit shown are one of the file.
    factor: f64,
}

impl Differences {
    /// Of a file with heights in `unit`, or in metres without one where `in_metres` says so.
    pub fn new(measures: Measures, unit: Option<&str>, in_metres: bool) -> Self {
        let (factor, name) = measures.differences(unit, in_metres);
        Differences {
            shown: Shown {
                name: name.unwrap_or_default(),
                size: size_in(unit, in_metres).map(|size| size / factor),
            },
            factor,
        }
    }

    /// A difference in the unit of the file, in that shown.
    pub fn of(&self, difference: f64) -> f64 {
        difference * self.factor
    }

    /// The same as text, to so many decimals at most and with its unit.
    pub fn text(&self, difference: f64, decimals: usize) -> String {
        self.shown.after(&rounded(self.of(difference), decimals))
    }
}

/// How many decimals show a difference of heights: two for one of a tenth or more, and for a smaller one as many as show two of
/// its digits.
pub fn decimals(difference: f64) -> usize {
    match difference.abs() {
        size if size.is_finite() && size > 0.0 => {
            (1.0 - size.log10().floor()).clamp(2.0, 8.0) as usize
        }
        _ => 2,
    }
}

/// To so many decimals, without the zeros at its end.
pub fn rounded(value: f64, decimals: usize) -> String {
    let rounded: f64 = format!("{value:.decimals$}").parse().unwrap_or(value);
    // Not -0.
    number_text(if rounded == 0.0 { 0.0 } else { rounded })
}

/// What is typed is no number, or not more than 0.
#[derive(Debug, PartialEq)]
pub struct NotPositive;

/// A size that the user types. It remembers the unit it was typed in, so that it can be converted when another is shown.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Typed {
    pub text: String,
    shown: Shown,
    /// What the text was converted from, while it is not typed over: the number and the size of its unit. It is what counts, so
    /// that another unit does not change the size in its last digits, and results stay those of what is typed.
    from: Option<(String, f64, f64)>,
}

impl Typed {
    /// From now on in another unit, with what is typed converted to it. Without a known unit it stays as it is.
    pub fn show_in(&mut self, shown: impl Into<Shown>) {
        let shown = shown.into();
        if let (Some((number, Some(from))), Some(to)) = (self.number(), shown.size)
            && self.shown.size != Some(to)
        {
            self.text = plain_text(match from == to {
                true => number,
                false => number * from / to,
            });
            self.from = Some((self.text.clone(), number, from));
        }
        self.shown = shown;
    }

    /// Empty when it is not known.
    pub fn unit(&self) -> &str {
        &self.shown.name
    }

    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// The number, and the size of its unit.
    fn number(&self) -> Option<(f64, Option<f64>)> {
        if let Some((_, number, size)) = self.from.as_ref().filter(|it| it.0 == self.text) {
            return Some((*number, Some(*size)));
        }
        let number = self.text.trim().parse().ok()?;
        f64::is_finite(number).then_some((number, self.shown.size))
    }

    /// What is typed in the metric unit, when it is a number.
    pub fn metric(&self) -> Option<f64> {
        let (number, size) = self.number()?;
        Some(number * size.unwrap_or(1.0))
    }

    /// What is typed as a difference of heights in the unit of a file, as `Differences::new` takes it.
    pub fn of_file(&self, unit: Option<&str>, in_metres: bool) -> Option<f64> {
        self.of_size(size_in(unit, in_metres))
    }

    /// What is typed as a distance in the unit of a grid.
    pub fn of_grid(&self, grid: &Grid) -> Option<f64> {
        self.of_size(grid.size)
    }

    fn of_size(&self, size: Option<f64>) -> Option<f64> {
        let (number, from) = self.number()?;
        Some(match (from, size) {
            (Some(from), Some(to)) if from != to => number * from / to,
            _ => number,
        })
    }

    /// The same as `metric`, for what has to be more than 0. Nothing when nothing is typed.
    pub fn positive(&self) -> Result<Option<f64>, NotPositive> {
        match self.is_empty() {
            true => Ok(None),
            false => (self.metric().filter(|it| *it > 0.0))
                .map(Some)
                .ok_or(NotPositive),
        }
    }

    /// What is typed as text in `shown`, with the unit.
    pub fn text_in(&self, shown: impl Into<Shown>) -> String {
        let mut typed = self.clone();
        typed.show_in(shown);
        typed.shown.after(typed.text.trim())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metres(value: f64) -> Option<Measure> {
        Some(Measure {
            value,
            in_metres: true,
        })
    }

    #[test]
    fn sizes_are_shown_in_the_unit_that_suits_them() {
        let metric = Measures::Metric;
        assert_eq!(length_text(metric, metres(12.345)), "12.35 m");
        assert_eq!(length_text(metric, metres(12_345.6)), "12.346 km");
        assert_eq!(area_text(metric, metres(99.0)), "99.00 m²");
        assert_eq!(area_text(metric, metres(25_000.0)), "2.5000 ha");
        assert_eq!(area_text(metric, metres(2.5e6)), "2.5000 km²");
        assert_eq!(volume_text(metric, 12.345, true), "12.35 m³");
        assert_eq!(weight_text(metric, 123_456.7), "123457 t");
        let of_the_map = Some(Measure {
            value: 3.0,
            in_metres: false,
        });
        assert_eq!(length_text(metric, of_the_map), "3.00 units of the map");
        assert_eq!(area_text(metric, None), "not known here");
    }

    #[test]
    fn sizes_are_shown_in_the_units_of_the_united_states() {
        let us = Measures::Us;
        assert_eq!(length_text(us, metres(30.48)), "100.00 ft");
        assert_eq!(length_text(us, metres(3_218.688)), "2.000 mi");
        assert_eq!(area_text(us, metres(9.290_304)), "100.00 ft²");
        assert_eq!(area_text(us, metres(40_468.564_224)), "10.0000 acres");
        assert_eq!(volume_text(us, 76.455_485_798_4, true), "100.00 yd³");
        assert_eq!(weight_text(us, 9.071_847_4), "10.00 tons");
        // Nothing says how large a unit of such a map is.
        assert_eq!(volume_text(us, 2.0, false), "2.00 cubic units");
    }

    #[test]
    fn what_is_typed_is_converted_with_the_unit_and_comes_back_as_it_was() {
        let mut typed = Typed::default();
        typed.show_in(Measures::Metric.length());
        typed.text = "0.1".into();
        typed.show_in(Measures::Us.length());
        assert_eq!((&*typed.text, typed.unit()), ("0.328084", "ft"));
        // Not 0.1000000032, which is what 0.328084 ft are.
        assert_eq!(typed.metric(), Some(0.1));
        typed.show_in(Measures::Metric.length());
        assert_eq!((&*typed.text, typed.unit()), ("0.1", "m"));
        // What is no number stays, for the message about it.
        typed.text = "a bit".into();
        typed.show_in(Measures::Us.length());
        assert_eq!(
            (typed.text_in(Measures::Us.length()), typed.metric()),
            ("a bit ft".into(), None)
        );
    }

    #[test]
    fn a_typed_difference_of_heights_is_told_in_the_unit_of_the_file() {
        let is_near = |one: Option<f64>, other: f64| (one.unwrap() - other).abs() < 1e-9;
        let of = |measures, unit, in_metres| Differences::new(measures, unit, in_metres);
        for (measures, unit, typed, in_file) in [
            (Measures::Us, Some("m"), "10", 3.048),
            (Measures::Us, None, "10", 3.048),
            (Measures::Metric, Some("ft"), "3.048", 10.0),
            (Measures::Us, Some("ft"), "10", 10.0),
            // Not a length, so nothing is converted.
            (Measures::Us, Some("°C"), "10", 10.0),
        ] {
            let differences = of(measures, unit, true);
            let mut field = Typed::default();
            field.show_in(differences.shown.clone());
            field.text = typed.into();
            assert!(is_near(field.of_file(unit, true), in_file), "{unit:?}");
        }
        assert_eq!(of(Measures::Us, Some("m"), true).text(3.048, 3), "10 ft");
        assert_eq!(of(Measures::Us, Some("°C"), true).text(2.5, 3), "2.5 °C");
        assert_eq!(of(Measures::Us, None, false).text(2.5, 3), "2.5");
    }
}
