//! The two systems that people read sizes in, metric and that of the United States, and what a size in metres is in each. Files,
//! tables and the results of the engine are in metres whatever is chosen: only what is shown is converted, once, here.

use serde::{Deserialize, Serialize};

use crate::relief::metres;

/// The international foot. It took the place of the US survey foot, 2 parts in a million longer, in 2023.
const FOOT: f64 = 0.3048;
const SQUARE_FOOT: f64 = FOOT * FOOT;
const MILE: f64 = 5280.0 * FOOT;
const ACRE: f64 = 43_560.0 * SQUARE_FOOT;
const SQUARE_MILE: f64 = MILE * MILE;
const CUBIC_YARD: f64 = 27.0 * FOOT * FOOT * FOOT;
const INCH: f64 = FOOT / 12.0;
/// The US liquid gallon, 231 cubic inches.
const GALLON: f64 = 231.0 * INCH * INCH * INCH;
/// 2000 pounds, in tonnes.
const US_TON: f64 = 0.907_184_74;

/// What sizes are shown in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Measures {
    /// Metres, square metres, hectares, cubic metres and tonnes.
    #[default]
    Metric,
    /// International feet, square feet, acres, cubic yards and tons of 2000 pounds.
    Us,
}

/// A unit that sizes are shown in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unit {
    /// Such as `yd³`.
    pub name: &'static str,
    /// How much one of it is in metres, square metres, cubic metres or tonnes.
    pub size: f64,
}

impl Unit {
    /// A size in metres, or square or cubic ones, or in tonnes, in this unit.
    pub fn of(self, size: f64) -> f64 {
        size / self.size
    }

    /// The size in metres, or square or cubic ones, or in tonnes, of so many of this unit.
    pub fn to_metric(self, count: f64) -> f64 {
        count * self.size
    }
}

/// A length for a message that does not know what its reader measures in, such as `5 m (16.41 ft)`. `round` is for the hundredths of a
/// foot: up for the least that will do and down for the most, so that what the message names is taken when it is typed.
pub(crate) fn length_in_both(metres: f64, round: fn(f64) -> f64) -> String {
    let feet = Measures::Us.length().of(metres);
    // What dividing adds in the last digits is no hundredth more.
    let feet = round((feet * 1e8).round() / 1e6) / 100.0;
    let text = crate::identify::number_text;
    format!("{} m ({} ft)", text(metres), text(feet))
}

/// How many metres one of a unit is that a file names, such as `ft` or `US survey foot`. `None` for what is no unit of length.
pub fn metres_in(unit: &str) -> Option<f64> {
    metres(unit).filter(|_| !unit.trim().is_empty())
}

const fn unit(name: &'static str, size: f64) -> Unit {
    Unit { name, size }
}

impl Measures {
    pub const ALL: [Measures; 2] = [Measures::Metric, Measures::Us];

    /// As commands and settings call it.
    pub fn name(self) -> &'static str {
        match self {
            Measures::Metric => "metric",
            Measures::Us => "us",
        }
    }

    pub fn of_name(name: &str) -> Option<Measures> {
        Measures::ALL.into_iter().find(|it| it.name() == name)
    }

    /// Of a distance, a depth or a difference of heights.
    pub fn length(self) -> Unit {
        match self {
            Measures::Metric => unit("m", 1.0),
            Measures::Us => unit("ft", FOOT),
        }
    }

    pub fn area(self) -> Unit {
        match self {
            Measures::Metric => unit("m²", 1.0),
            Measures::Us => unit("ft²", SQUARE_FOOT),
        }
    }

    /// Of the areas and volumes of a result, which is in units of the map when it is not in metres.
    pub fn of_results(self, in_metres: bool) -> (Unit, Unit) {
        match in_metres {
            true => (self.area(), self.volume()),
            false => (unit("square units", 1.0), unit("cubic units", 1.0)),
        }
    }

    /// Of land, such as what drains to a stream.
    pub fn land(self) -> Unit {
        match self {
            Measures::Metric => unit("ha", 10_000.0),
            Measures::Us => unit("acres", ACRE),
        }
    }

    pub fn volume(self) -> Unit {
        match self {
            Measures::Metric => unit("m³", 1.0),
            Measures::Us => unit("yd³", CUBIC_YARD),
        }
    }

    /// Of standing water.
    pub fn depth(self) -> Unit {
        match self {
            Measures::Metric => unit("cm", 0.01),
            Measures::Us => unit("in", INCH),
        }
    }

    pub fn rain(self) -> Unit {
        match self {
            Measures::Metric => unit("mm", 0.001),
            Measures::Us => unit("in", INCH),
        }
    }

    /// Of so little water as stands in a pond.
    pub fn water(self) -> Unit {
        match self {
            Measures::Metric => unit("L", 0.001),
            Measures::Us => unit("gal", GALLON),
        }
    }

    pub fn weight(self) -> Unit {
        match self {
            Measures::Metric => unit("t", 1.0),
            Measures::Us => unit("tons", US_TON),
        }
    }

    /// Of a density, in tonnes for each cubic metre.
    pub fn density(self) -> Unit {
        match self {
            Measures::Metric => unit("t/m³", 1.0),
            Measures::Us => unit("tons/yd³", US_TON / CUBIC_YARD),
        }
    }

    /// A density in tonnes for each cubic metre, in its unit here and without what converting it adds in the last digits.
    pub fn density_text(self, density: f64) -> String {
        let shown = self.density().of(density);
        crate::identify::number_text(match self {
            Measures::Metric => shown,
            Measures::Us => (shown * 1e6).round() / 1e6,
        })
    }

    /// The unit that suits a distance of so many metres.
    pub fn suiting_length(self, metres: f64) -> Unit {
        match self {
            Measures::Metric if metres.abs() >= 10_000.0 => unit("km", 1000.0),
            Measures::Us if metres.abs() >= MILE => unit("mi", MILE),
            _ => self.length(),
        }
    }

    /// The unit that suits an area of so many square metres.
    pub fn suiting_area(self, square_metres: f64) -> Unit {
        let size = square_metres.abs();
        match self {
            Measures::Metric if size >= 1e6 => unit("km²", 1e6),
            Measures::Us if size >= SQUARE_MILE => unit("mi²", SQUARE_MILE),
            Measures::Metric if size >= 10_000.0 => self.land(),
            Measures::Us if size >= ACRE => self.land(),
            _ => self.area(),
        }
    }

    /// What a report says of its units. Nothing for metric ones, which their short names say.
    pub(crate) fn explained(self) -> Option<&'static str> {
        match self {
            Measures::Metric => None,
            Measures::Us => Some(
                "A foot is the international one, 0.3048 m, a cubic yard is 27 cubic feet, and a ton is 2000 pounds.",
            ),
        }
    }

    /// How differences of heights in this unit of a file are shown: what they are multiplied by, and the unit then. A unit that
    /// is not known stays. Without a unit they are metres when `in_metres` says so, which a file without a coordinate system
    /// does not.
    pub fn differences(self, unit: Option<&str>, in_metres: bool) -> (f64, Option<String>) {
        let unit = unit.map(str::trim).filter(|unit| !unit.is_empty());
        if unit.is_none() && !in_metres {
            return (1.0, None);
        }
        match metres(unit.unwrap_or_default()) {
            // As the file calls them.
            Some(1.0) if self == Measures::Metric => (1.0, Some(unit.unwrap_or("m").to_owned())),
            Some(size) => (size / self.length().size, Some(self.length().name.into())),
            None => (1.0, unit.map(str::to_owned)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_near(one: f64, other: f64) -> bool {
        (one / other - 1.0).abs() < 1e-9
    }

    /// Reference: NIST Special Publication 811, appendix B.8, with the acre of the international foot.
    #[test]
    fn units_of_the_united_states_have_their_sizes() {
        let us = Measures::Us;
        for (unit, size) in [
            (us.length(), 0.3048),
            (us.area(), 0.092_903_04),
            (us.volume(), 0.764_554_857_984),
            (us.land(), 4_046.856_422_4),
            (us.weight(), 0.907_184_74),
            (us.depth(), 0.0254),
            (us.rain(), 0.0254),
            (us.water(), 0.003_785_411_784),
            (us.suiting_length(5000.0), 1_609.344),
            (us.suiting_area(1e8), 2_589_988.110_336),
            // 1.5 tons of gravel in a cubic yard are 1.78 tonnes in a cubic metre.
            (us.density(), 1.186_552_842_515_566),
        ] {
            assert!(is_near(unit.size, size), "{unit:?}, not {size}");
            assert!(is_near(unit.to_metric(unit.of(7.0)), 7.0));
        }
    }

    #[test]
    fn a_length_in_a_message_is_one_that_will_do_in_both_units() {
        assert_eq!(length_in_both(5.0, f64::ceil), "5 m (16.41 ft)");
        assert_eq!(length_in_both(5.0, f64::floor), "5 m (16.4 ft)");
        assert_eq!(length_in_both(0.3048, f64::ceil), "0.3048 m (1 ft)");
        assert_eq!(length_in_both(2.1336, f64::floor), "2.1336 m (7 ft)");
    }

    #[test]
    fn a_size_is_shown_in_the_unit_that_suits_it() {
        let lengths =
            |measures: Measures, all: [f64; 3]| all.map(|it| measures.suiting_length(it).name);
        assert_eq!(
            lengths(Measures::Metric, [5.0, 9_999.0, 10_000.0]),
            ["m", "m", "km"]
        );
        assert_eq!(
            lengths(Measures::Us, [5.0, 1_609.0, 1_610.0]),
            ["ft", "ft", "mi"]
        );
        let areas =
            |measures: Measures, all: [f64; 3]| all.map(|it| measures.suiting_area(it).name);
        assert_eq!(
            areas(Measures::Metric, [9_999.0, 10_000.0, 1e6]),
            ["m²", "ha", "km²"]
        );
        assert_eq!(
            areas(Measures::Us, [4_046.0, 4_047.0, 2.6e6]),
            ["ft²", "acres", "mi²"]
        );
    }

    #[test]
    fn differences_are_converted_once_from_the_unit_of_their_file() {
        let of = |measures: Measures, unit: Option<&str>| {
            let (factor, unit) = measures.differences(unit, true);
            (factor, unit.unwrap_or_default())
        };
        for measures in Measures::ALL {
            assert_eq!(measures.differences(None, false), (1.0, None));
        }
        let (factor, unit) = of(Measures::Us, Some("m"));
        assert!(is_near(factor, 3.280_839_895_013_123) && unit == "ft");
        assert_eq!(of(Measures::Us, None), (factor, "ft".into()));
        assert_eq!(of(Measures::Us, Some("ft")), (1.0, "ft".into()));
        // Two parts in a million.
        let (factor, unit) = of(Measures::Us, Some("US survey foot"));
        assert!((factor - 1.000_002).abs() < 1e-7 && unit == "ft");
        assert_eq!(of(Measures::Metric, Some("ft")), (0.3048, "m".into()));
        assert_eq!(of(Measures::Metric, Some("metre")), (1.0, "metre".into()));
        assert_eq!(of(Measures::Metric, None), (1.0, "m".into()));
        assert_eq!(of(Measures::Us, Some("dB")), (1.0, "dB".into()));
    }
}
