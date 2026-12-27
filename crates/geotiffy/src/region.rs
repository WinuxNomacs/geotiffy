//! The country that the system is set to, which tells the usual paper and units. It is the region that dates and numbers go by, not
//! the language: many people elsewhere use a system in American English.

use geotiffy_core::{Measures, Paper};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    /// Whether Letter and Tabloid are the usual papers, and not A4 and A3.
    has_letter: bool,
    /// Whether lengths are in feet and miles.
    has_feet: bool,
}

impl Region {
    /// That of the system. A test gives the same everywhere.
    pub fn of_system() -> Self {
        match cfg!(test) {
            true => Region::of(""),
            false => Region::of(&country().unwrap_or_default()),
        }
    }

    /// Of a country by its two letters. What is not known is metric.
    pub fn of(country: &str) -> Self {
        // Those that Unicode's CLDR gives US Letter.
        const LETTER: [&str; 14] = [
            "BZ", "CA", "CL", "CO", "CR", "GT", "MX", "NI", "PA", "PH", "PR", "SV", "US", "VE",
        ];
        let country = country.to_ascii_uppercase();
        Region {
            has_letter: LETTER.contains(&country.as_str()),
            has_feet: ["US", "PR"].contains(&country.as_str()),
        }
    }

    /// The usual paper, and the one twice as large.
    pub fn papers(self) -> [Paper; 2] {
        match self.has_letter {
            true => [Paper::Letter, Paper::Tabloid],
            false => [Paper::A4, Paper::A3],
        }
    }

    pub fn measures(self) -> Measures {
        match self.has_feet {
            true => Measures::Us,
            false => Measures::Metric,
        }
    }
}

#[cfg(windows)]
fn country() -> Option<String> {
    use windows_sys::Win32::Globalization::GetUserDefaultGeoName;
    let mut name = [0_u16; 16];
    // SAFETY: the function writes at most as many characters as it is told there is room for.
    let length = unsafe { GetUserDefaultGeoName(name.as_mut_ptr(), name.len() as i32) };
    // It counts the 0 at the end.
    let length = usize::try_from(length).ok()?.checked_sub(1)?;
    Some(String::from_utf16_lossy(name.get(..length)?))
}

#[cfg(target_os = "macos")]
fn country() -> Option<String> {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    // SAFETY: messages that these classes answer. The text is copied before anything can free it.
    unsafe {
        let locale: *mut AnyObject = msg_send![class!(NSLocale), currentLocale];
        let code: *mut AnyObject = msg_send![locale, countryCode];
        if code.is_null() {
            return None;
        }
        let bytes: *const std::ffi::c_char = msg_send![code, UTF8String];
        let text = (!bytes.is_null()).then(|| std::ffi::CStr::from_ptr(bytes))?;
        Some(text.to_string_lossy().into_owned())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn country() -> Option<String> {
    of_locales(["LC_ALL", "LC_MEASUREMENT", "LANG"].map(|name| std::env::var(name).ok()))
}

/// The country in the first name of a locale that is set, such as de_AT.UTF-8.
#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn of_locales(names: [Option<String>; 3]) -> Option<String> {
    let name = names.into_iter().flatten().find(|name| !name.is_empty())?;
    let (_, country) = name.split_once('_')?;
    let end = country.find(['.', '@']).unwrap_or(country.len());
    Some(country[..end].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_country_has_its_paper_and_its_units() {
        let of = |country| {
            (
                Region::of(country).papers()[0],
                Region::of(country).measures(),
            )
        };
        assert_eq!(of("us"), (Paper::Letter, Measures::Us));
        assert_eq!(of("CA"), (Paper::Letter, Measures::Metric));
        assert_eq!(of("DE"), (Paper::A4, Measures::Metric));
        assert_eq!(of(""), (Paper::A4, Measures::Metric));
    }

    #[test]
    fn the_first_locale_that_is_set_names_the_country() {
        let of = |names: [&str; 3]| of_locales(names.map(|name| Some(name.to_owned())));
        assert_eq!(
            of(["", "de_AT.UTF-8", "en_US.UTF-8"]).as_deref(),
            Some("AT")
        );
        assert_eq!(of(["", "", "en_US"]).as_deref(), Some("US"));
        assert_eq!(of(["", "", "ca_ES@valencia"]).as_deref(), Some("ES"));
        assert_eq!(of(["C.UTF-8", "", "en_US"]), None);
        assert_eq!(of_locales([None, None, None]), None);
    }

    /// Whatever the computer is set to, it is a code as Windows and macOS give it.
    #[test]
    #[cfg(any(windows, target_os = "macos"))]
    fn the_system_says_a_country_in_two_letters() {
        let country = country().expect("a country");
        // Some regions, such as "world" (001), are numbers.
        assert!(
            country.len() <= 3 && country.chars().all(|it| it.is_ascii_alphanumeric()),
            "{} characters",
            country.len()
        );
    }
}
