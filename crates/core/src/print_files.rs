//! A layout printed into files: a PDF or a PNG picture, and for an atlas either one PDF of all its pages or a file for each
//! page, named after it.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::atlas::AtlasPage;
use crate::error::{Error, Result};
use crate::job::OnProgress;
use crate::layout::{DOTS_PER_INCH, ProjectLayout};
use crate::new_file::NewFile;
use crate::page::{
    Printing, check_dots, check_lossless, check_mistakes, check_pdf, is_pdf, notes_of_pages,
    pages_to_print, print, print_pdf,
};
use crate::project::Project;

/// What a name of a file holds that makes a file of each page of an atlas.
const OF_EACH_PAGE: [&str; 2] = ["{page}", "{feature."];

/// The most bytes of a name of a file made of the fields of a page, without its ending: most systems allow 255 for all.
const LONGEST_NAME: usize = 200;

/// Names Windows keeps for devices, whatever their ending.
const DEVICES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// The files a layout was printed into.
#[derive(Debug)]
pub struct PrintedFiles {
    /// In the order of the pages.
    pub files: Vec<PathBuf>,
    /// Of the services whose tiles they show, each once.
    pub credits: Vec<String>,
    /// What could not be drawn as asked, each once: a note of some pages of an atlas says on which.
    pub notes: Vec<String>,
    /// Whether a picture of a map was drawn from samples, since a file is large and has no overviews.
    pub is_rough: bool,
}

/// Whether the name of a file, without its folder, asks for a file of each page of an atlas: it has `{page}` or
/// `{feature.COLUMN}` in it.
pub fn is_of_each_page(file: &Path) -> bool {
    (file.file_name().and_then(|name| name.to_str()))
        .is_some_and(|name| OF_EACH_PAGE.iter().any(|field| name.contains(field)))
}

impl Project {
    /// Prints its layout of this name into files, as [`Project::print_layout_files`] does: with `page`, counted from 0, only
    /// that page of its atlas.
    #[allow(clippy::too_many_arguments)]
    pub fn print_files(
        &self,
        layout: &str,
        file: &Path,
        sources: &[&Path],
        overwrite: bool,
        printing: &Printing,
        page: Option<usize>,
        on_progress: OnProgress,
    ) -> Result<PrintedFiles> {
        let layout = self.layout_named(layout)?;
        let Some(page) = page else {
            return self.print_layout_files(
                layout,
                file,
                sources,
                overwrite,
                printing,
                on_progress,
            );
        };
        let pages = match self.atlas_pages(layout, on_progress) {
            Ok(Some(pages)) => Ok(pages),
            Ok(None) => Err(Error::new(
                "it has no atlas, and so no pages to choose from",
            )),
            Err(error) => Err(error),
        }
        .map_err(|error| error.context(format_args!("cannot print the layout {}", layout.name)))?;
        let mut one = printing.clone();
        one.page = Some(AtlasPage {
            pages: &pages,
            page,
        });
        self.print_layout_files(layout, file, sources, overwrite, &one, on_progress)
    }

    /// Prints a layout of its layers into a file: a PDF when its name ends in .pdf, as [`Project::print_layout_pdf`]
    /// writes it, or a PNG picture when it ends in .png, as [`Project::print_layout`] draws it. Its name, but not its
    /// folder, may hold the fields `{page}`, `{pages}`, `{feature.COLUMN}`, `{layout}`, `{project}` and `{date}`, filled
    /// in as on the page, each made a name that every system can hold.
    ///
    /// An atlas is one PDF of all its pages, or the page that `printing` asks for; with `{page}` or `{feature.COLUMN}`
    /// in the name, a file of each page. A PNG picture holds one page. Every file is checked before the first is written:
    /// `sources` are the files it shows, which none may replace, and without `overwrite` none may exist.
    pub fn print_layout_files(
        &self,
        layout: &ProjectLayout,
        file: &Path,
        sources: &[&Path],
        overwrite: bool,
        printing: &Printing,
        on_progress: OnProgress,
    ) -> Result<PrintedFiles> {
        print_files(
            self,
            layout,
            file,
            sources,
            overwrite,
            printing,
            on_progress,
        )
        .map_err(|error| error.context(format_args!("cannot print the layout {}", layout.name)))
    }
}

fn print_files(
    project: &Project,
    layout: &ProjectLayout,
    file: &Path,
    sources: &[&Path],
    overwrite: bool,
    printing: &Printing,
    on_progress: OnProgress,
) -> Result<PrintedFiles> {
    let pdf = is_pdf(file);
    let png = (file.extension()).is_some_and(|ending| ending.eq_ignore_ascii_case("png"));
    if !pdf && !png {
        return Err(Error::new(format!(
            "cannot write {}: its name must end in .pdf or .png",
            file.display()
        )));
    }
    match pdf {
        true => check_pdf(printing)?,
        false => {
            check_dots(printing.dots_per_inch, &DOTS_PER_INCH).and(check_lossless(printing))?
        }
    }
    check_mistakes(project, layout)?;
    let mut made = None;
    let pages = pages_to_print(project, layout, printing, &mut made, true, on_progress)?;
    let of_each = layout.atlas.is_some() && is_of_each_page(file);
    if !of_each && png && pages.len() > 1 {
        return Err(Error::new(format!(
            "its atlas has {} pages, and a PNG picture holds one: put {{page}} in the name of the file for a file of each",
            pages.len()
        )));
    }
    let total = (pages.first().copied().flatten()).map_or(1, |page| page.pages.len());
    let files: Vec<(PathBuf, Vec<Option<AtlasPage>>)> = match of_each {
        true => (pages.iter())
            .map(|&page| Ok((page_file(file, layout, printing, page, total)?, vec![page])))
            .collect::<Result<_>>()?,
        false => {
            let named = pages
                .first()
                .copied()
                .flatten()
                .filter(|_| pages.len() == 1);
            vec![(page_file(file, layout, printing, named, total)?, pages)]
        }
    };
    let files = apart(files);
    for (name, _) in &files {
        NewFile::check(name, &[], sources, overwrite)
            .map_err(|error| error.context(format_args!("cannot write {}", name.display())))?;
    }
    let count = files.len();
    let mut printed = PrintedFiles {
        files: Vec::with_capacity(count),
        credits: Vec::new(),
        notes: Vec::new(),
        is_rough: false,
    };
    let mut noted: Vec<(String, Vec<usize>)> = Vec::new();
    for (index, (name, pages)) in files.into_iter().enumerate() {
        let mut on_file =
            |done: f64| on_progress((index as f64 + done.clamp(0.0, 1.0)) / count as f64);
        let number = pages
            .first()
            .copied()
            .flatten()
            .map_or(index, |page| page.page)
            + 1;
        let (credits, notes, is_rough) = match pdf {
            true => {
                let done = print_pdf(
                    project,
                    layout,
                    &name,
                    sources,
                    overwrite,
                    printing,
                    &pages,
                    &mut on_file,
                )?;
                (done.credits, done.notes, done.is_rough)
            }
            false => {
                let mut one = printing.clone();
                one.page = pages.first().copied().flatten();
                let (picture, ..) = print(project, layout, &one, None, &mut on_file).map_err(
                    |error| match one.page {
                        Some(page) => error.context(format_args!("its page {}", page.page + 1)),
                        None => error,
                    },
                )?;
                (picture.drawing.picture).save_png_credited(
                    &name,
                    sources,
                    overwrite,
                    &picture.credits,
                )?;
                (picture.credits, picture.notes, picture.drawing.is_rough)
            }
        };
        printed.is_rough |= is_rough;
        for credit in credits {
            if !printed.credits.contains(&credit) {
                printed.credits.push(credit);
            }
        }
        for note in notes {
            match noted.iter_mut().find(|(seen, _)| *seen == note) {
                Some((_, on)) => on.push(number),
                None => noted.push((note, vec![number])),
            }
        }
        printed.files.push(name);
    }
    printed.notes = notes_of_pages(noted, count);
    Ok(printed)
}

/// The name of the file of a page of an atlas of `pages`: its fields filled in. A name without fields stays as it is.
fn page_file(
    file: &Path,
    layout: &ProjectLayout,
    printing: &Printing,
    page: Option<AtlasPage>,
    pages: usize,
) -> Result<PathBuf> {
    let Some(name) =
        (file.file_name().and_then(|name| name.to_str())).filter(|name| name.contains('{'))
    else {
        return Ok(file.to_owned());
    };
    let filled = filled_name(name, layout, printing, page, pages)?;
    let (stem, ending) = match filled.rfind('.') {
        Some(at) => filled.split_at(at),
        None => (filled.as_str(), ""),
    };
    let number = page.map_or(0, |page| page.page) + 1;
    let mut stem = match stem.trim().is_empty() {
        true => number.to_string(),
        false => stem.to_owned(),
    };
    let device = stem.split('.').next().unwrap_or_default().trim_end();
    if DEVICES.iter().any(|it| it.eq_ignore_ascii_case(device)) {
        stem.insert(0, '_');
    }
    if stem.len() > LONGEST_NAME {
        let mut end = LONGEST_NAME;
        while !stem.is_char_boundary(end) {
            end -= 1;
        }
        stem.truncate(end);
    }
    Ok(file.with_file_name(format!("{stem}{ending}")))
}

/// A name with its fields filled in: `{page}`, `{pages}`, `{feature.COLUMN}`, `{layout}`, `{project}` and `{date}`. What
/// they become is made a part of a name that every system can hold. Anything else in braces stays as it is.
fn filled_name(
    name: &str,
    layout: &ProjectLayout,
    printing: &Printing,
    page: Option<AtlasPage>,
    pages: usize,
) -> Result<String> {
    let mut filled = String::new();
    let mut rest = name;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            break;
        };
        filled.push_str(&rest[..start]);
        let field = &after[..end];
        match field {
            "page" => filled.push_str(&(page.map_or(0, |page| page.page) + 1).to_string()),
            "pages" => filled.push_str(&pages.to_string()),
            "layout" => filled.push_str(&safe(&layout.name)),
            "project" => filled.push_str(&safe(&printing.project)),
            "date" => filled.push_str(&safe(&printing.date)),
            _ => match (field.strip_prefix("feature."), page) {
                (Some(column), Some(page)) => match page.pages.value(page.page, column) {
                    Some(value) => filled.push_str(&safe(&value)),
                    None => {
                        return Err(Error::new(format!(
                            "the name of the file names the column {column}, which the layer of the atlas does not have"
                        )));
                    }
                },
                (Some(_), None) => {
                    return Err(Error::new(format!(
                        "the name of the file has {{{field}}}, and the layout is not an atlas"
                    )));
                }
                (None, _) => filled.push_str(&rest[start..start + end + 2]),
            },
        }
        rest = &after[end + 1..];
    }
    filled.push_str(rest);
    Ok(filled)
}

/// A text made a part of a name of a file: what no system can hold in a name, a folder's separator above all, becomes `_`.
fn safe(text: &str) -> String {
    (text.chars())
        .map(|letter| match letter {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            letter if letter.is_control() => '_',
            letter => letter,
        })
        .collect()
}

/// Files of the same name, as a system that ignores case sees it, told apart by " (2)", " (3)" and on before their ending.
fn apart<T>(files: Vec<(PathBuf, T)>) -> Vec<(PathBuf, T)> {
    let key = |file: &Path| file.to_string_lossy().to_lowercase();
    let mut taken: HashSet<String> = HashSet::new();
    (files.into_iter())
        .map(|(file, pages)| {
            let mut name = file.clone();
            let mut number = 1;
            while !taken.insert(key(&name)) {
                number += 1;
                let stem = file.file_stem().unwrap_or_default().to_string_lossy();
                let ending = (file.extension()).map_or_else(String::new, |ending| {
                    format!(".{}", ending.to_string_lossy())
                });
                name = file.with_file_name(format!("{stem} ({number}){ending}"));
            }
            (name, pages)
        })
        .collect()
}
