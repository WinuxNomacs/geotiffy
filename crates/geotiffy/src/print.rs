use std::error::Error;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use clap::Args;
use geotiffy_core::{
    DOTS_PER_INCH, PrintedFiles, Printing, Project, Service, USUAL_DOTS_PER_INCH, Web,
    is_of_each_page,
};

use crate::output;

#[derive(Args)]
pub struct Arguments {
    /// The project whose layout to print. It is only read
    project: PathBuf,
    /// The file to write: a PDF when its name ends in .pdf, a PNG picture when it ends in .png. For an atlas, a name with
    /// {page} or {feature.COLUMN} in it makes a file of each page
    result: PathBuf,
    /// The layout to print, by its name. It may be left out when the project has only one
    #[arg(long, value_name = "NAME")]
    layout: Option<String>,
    /// How many pixels an inch of paper is, from 72 to 600
    #[arg(long, value_name = "DOTS", default_value_t = USUAL_DOTS_PER_INCH,
        value_parser = clap::value_parser!(u32).range(i64::from(*DOTS_PER_INCH.start())..=i64::from(*DOTS_PER_INCH.end())))]
    dpi: u32,
    /// Make the pictures of maps in a PDF JPEG, of this quality from 1 to 100, which makes the file smaller. They are
    /// lossless without it
    #[arg(long, value_name = "QUALITY", value_parser = clap::value_parser!(u8).range(1..=100))]
    jpeg: Option<u8>,
    /// Open the files of the project that lie on other computers, which Windows offers your login. Only for a project
    /// you trust
    #[arg(long)]
    other_computers: bool,
    /// Only this page of the layout's atlas, counted from 1
    #[arg(long, value_name = "NUMBER", value_parser = clap::value_parser!(u32).range(1..))]
    page: Option<u32>,
    /// Replace the result if it exists
    #[arg(long)]
    overwrite: bool,
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let is_pdf =
        (arguments.result.extension()).is_some_and(|ending| ending.eq_ignore_ascii_case("pdf"));
    if arguments.jpeg.is_some() && !is_pdf {
        return Err(
            "--jpeg is only for a PDF, whose name ends in .pdf: a PNG picture is lossless".into(),
        );
    }
    let project = Project::load(&arguments.project)?;
    let computers = project.other_computers(&std::path::absolute(&arguments.project)?);
    if !computers.is_empty() && !arguments.other_computers {
        return Err(format!(
            "the project {} names files on other computers: {}. If you trust it, give --other-computers",
            arguments.project.display(),
            computers.join(", ")
        )
        .into());
    }
    let layouts = &project.arranged.layouts;
    let layout = match (&arguments.layout, &layouts[..]) {
        (Some(name), _) => name.clone(),
        (None, [only]) => only.name.clone(),
        (None, []) => {
            return Err(
                format!("the project {} has no layouts", arguments.project.display()).into(),
            );
        }
        (None, _) => {
            let names: Vec<&str> = layouts.iter().map(|layout| layout.name.as_str()).collect();
            return Err(format!(
                "the project {} has several layouts: choose one with --layout: {}",
                arguments.project.display(),
                names.join(", ")
            )
            .into());
        }
    };
    let web = Web::new(Web::usual_cache());
    // A project never makes the program connect to an address of its own.
    let own: &[Service] = &[];
    let in_3d = |project: &Project, scene: &_, size, on_progress: geotiffy_core::OnProgress| {
        let card = geotiffy_scene::card(false)?;
        geotiffy_scene::picture_on(&card, project, scene, size, &web, own, on_progress)
    };
    let printing = Printing {
        dots_per_inch: arguments.dpi,
        date: local_date(),
        project: (arguments.project.file_stem())
            .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned()),
        web: &web,
        own,
        in_3d: Some(&in_3d),
        jpeg: arguments.jpeg,
        page: None,
    };
    let go_on = &mut |_| ControlFlow::Continue(());
    let sources: Vec<&Path> = [arguments.project.as_path()]
        .into_iter()
        .chain(project.files())
        .collect();
    let printed = project.print_files(
        &layout,
        &arguments.result,
        &sources,
        arguments.overwrite,
        &printing,
        arguments.page.map(|page| page as usize - 1),
        go_on,
    )?;
    let PrintedFiles {
        files,
        credits,
        notes,
        is_rough,
    } = printed;
    // A file of each page: which they are.
    if is_of_each_page(&arguments.result) {
        for file in &files {
            output::print(&format!("{}\n", file.display()))?;
        }
    }
    for note in &notes {
        output::note(note);
    }
    if !credits.is_empty() {
        output::note(format_args!(
            "the page shows map tiles: credit \"{}\" wherever it is shown",
            credits.join("; ")
        ));
    }
    if is_rough {
        output::note(
            "drawn roughly, from samples, since a file is large and has no overviews. `geotiffy overviews` builds them",
        );
    }
    Ok(())
}

/// The computer's date today, as 2026-12-25.
#[cfg(windows)]
pub(crate) fn local_date() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: GetLocalTime only fills the structure it is given.
    let now = unsafe {
        let mut now = std::mem::zeroed();
        GetLocalTime(&mut now);
        now
    };
    format!("{:04}-{:02}-{:02}", now.wYear, now.wMonth, now.wDay)
}

/// The computer's date today, as 2026-12-25.
#[cfg(unix)]
pub(crate) fn local_date() -> String {
    // SAFETY: time and localtime_r only fill what they are given.
    let now = unsafe {
        let seconds = libc::time(std::ptr::null_mut());
        let mut now: libc::tm = std::mem::zeroed();
        libc::localtime_r(&seconds, &mut now);
        now
    };
    format!(
        "{:04}-{:02}-{:02}",
        now.tm_year + 1900,
        now.tm_mon + 1,
        now.tm_mday
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The days from 1970-01-01 to a date (Howard Hinnant's `days_from_civil`).
    fn days_of(year: i64, month: i64, day: i64) -> i64 {
        let year = if month <= 2 { year - 1 } else { year };
        let era = year.div_euclid(400);
        let of_era = year - era * 400;
        let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
        let of_era_days = of_era * 365 + of_era / 4 - of_era / 100 + day_of_year;
        era * 146_097 + of_era_days - 719_468
    }

    #[test]
    fn the_date_of_today_is_that_of_the_computer_as_year_month_and_day() {
        assert_eq!(days_of(1970, 1, 1), 0);
        assert_eq!(days_of(2026, 12, 25), 20_812);
        let date = local_date();
        let parts: Vec<i64> = date.split('-').map(|part| part.parse().unwrap()).collect();
        assert!(date.len() == 10 && parts.len() == 3, "{date}");
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let utc_days = (seconds / 86_400) as i64;
        // Time zones are at most 14 hours from UTC.
        let local_days = days_of(parts[0], parts[1], parts[2]);
        assert!((local_days - utc_days).abs() <= 1, "{date}");
    }
}
