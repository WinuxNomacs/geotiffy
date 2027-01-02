//! A map with everything it is made of in one folder, or one zip, to hand to somebody else: the project, the files of its layers,
//! the pictures of its layouts, the findings and their photos. Nothing is changed where it lies, and every file goes as it is.

use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, OsString};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use gdal::GdalOpenFlags;

use crate::engine;
use crate::error::{Error, Result};
use crate::findings::Findings;
use crate::findings_report::{FindingsReport, PerPage};
use crate::job::OnProgress;
use crate::layout::ItemContent;
use crate::new_file::{NewFile, NewFolder, free_space, whole_name};
use crate::photo_marks::{Hidden, MARKS_SUFFIX, MarkKind, hidden, marks_file, photo_marks};
use crate::photos::{LONGEST_PHOTO_PICTURE, photo_folder};
use crate::project::{LayerContent, PROJECT_ENDING, Project};
use crate::raster::Raster;
use crate::style_file::STYLE_SUFFIX;
use crate::tiled::TiledRaster;
use crate::zip_out::ZipOut;

/// The folders of a pack: for the files of the layers, the pictures of the layouts, and the findings.
const FILES: &str = "files";
const PICTURES: &str = "pictures";
const FINDINGS: &str = "findings";

/// No more folders for files of the same name than this: each of more layers than a map can have could need one.
const MOST_SAME_NAMES: usize = 100_000;

/// Read and written at once.
const CHUNK: usize = 1 << 20;

/// A file that goes into a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedFile {
    /// Where it lies.
    pub from: PathBuf,
    /// Its name in the pack, with forward slashes.
    pub name: String,
    pub bytes: u64,
}

/// The report of the findings that a pack can hold, for who has no Geotiffy.
#[derive(Default)]
pub struct PackReport<'a> {
    /// What stands at its top. Nothing for "Findings".
    pub title: &'a str,
    pub per_page: PerPage,
    /// What its map shows under the numbers.
    pub under: Option<&'a Raster>,
}

/// What was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packed {
    /// The project in the pack, by its name there.
    pub project: String,
    /// The report and the table of the findings, by their names there.
    pub report: Option<(String, String)>,
    pub is_zip: bool,
    pub files: usize,
    pub bytes: u64,
}

/// What a pack of a map will hold, worked out before anything is copied.
#[derive(Debug)]
pub struct Packing {
    project: Project,
    files: Vec<PackedFile>,
    /// Where each file, or folder of tiles, of the project goes, by its whole name.
    moved: HashMap<OsString, String>,
    /// The folders of tiles, by their names in the pack.
    folders: Vec<String>,
    findings: Option<PathBuf>,
    photos: usize,
    /// Which of the files are photos with something hidden, written anew with that in their pixels.
    hidden: HashSet<usize>,
    /// Which of the files are photos that went without anything hidden when this was worked out.
    plain: HashSet<usize>,
    notes: Vec<String>,
}

/// Which names are taken in each folder of the pack, in small letters: a pack is opened where capitals make no difference too.
#[derive(Default)]
struct Taken(HashMap<String, HashSet<String>>);

impl Taken {
    /// The first of `top`, `top/2`, `top/3` and so on in which none of these names is taken. They are taken from then on.
    fn folder_for(&mut self, top: &str, names: &[String]) -> Result<String> {
        for number in 1..=MOST_SAME_NAMES {
            let folder = match number {
                1 => top.to_owned(),
                _ => format!("{top}/{number}"),
            };
            // The folder with a number is a name in `top` itself, as a folder of tiles called "2" is.
            if number > 1 && !self.take(top, &number.to_string()) && !self.0.contains_key(&folder) {
                continue;
            }
            let taken = self.0.entry(folder.clone()).or_default();
            if names
                .iter()
                .all(|name| !taken.contains(&name.to_lowercase()))
            {
                taken.extend(names.iter().map(|name| name.to_lowercase()));
                return Ok(folder);
            }
        }
        Err(Error::new("too many files have the same name"))
    }

    /// Takes a name in a folder, unless it is taken.
    fn take(&mut self, folder: &str, name: &str) -> bool {
        (self.0.entry(folder.to_owned()).or_default()).insert(name.to_lowercase())
    }
}

/// The files of folders, read once.
#[derive(Default)]
struct Folders(HashMap<PathBuf, Vec<String>>);

impl Folders {
    fn files(&mut self, folder: &Path) -> &[String] {
        self.0.entry(folder.to_owned()).or_insert_with(|| {
            let Ok(entries) = fs::read_dir(folder) else {
                return Vec::new();
            };
            let mut names: Vec<String> = entries
                .filter_map(|entry| entry.ok())
                .filter(|entry| entry.file_type().is_ok_and(|kind| !kind.is_dir()))
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect();
            names.sort();
            names
        })
    }
}

fn is_same_name(one: &str, other: &str) -> bool {
    match cfg!(any(windows, target_os = "macos")) {
        true => one.to_lowercase() == other.to_lowercase(),
        false => one == other,
    }
}

fn text_name(file: &Path) -> Result<String> {
    (file.file_name())
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .ok_or_else(|| Error::new(format!("the name of {} is not text", file.display())))
}

fn size_of(file: &Path) -> Result<u64> {
    match fs::metadata(file) {
        Ok(about) if about.is_file() => Ok(about.len()),
        Ok(_) => Err(Error::new(format!("{} is not a file", file.display()))),
        Err(error) => Err(Error::new(format!(
            "cannot read {}: {error}",
            file.display()
        ))),
    }
}

/// The files that belong to one and lie beside it: those that GDAL says it consists of (the parts of a Shapefile, a world
/// file, overviews), and those named after it whole that are kept for it ([`is_kept_beside`]). The second number counts files that GDAL names
/// elsewhere, as a virtual raster does.
fn belonging(file: &Path, folders: &mut Folders) -> (Vec<PathBuf>, usize) {
    let (Some(folder), Some(name)) = (file.parent(), file.file_name().and_then(|it| it.to_str()))
    else {
        return (Vec::new(), 0);
    };
    let prefix = format!("{name}.");
    let mut found: Vec<PathBuf> = (folders.files(folder).iter())
        .filter(|other| {
            (other.get(..prefix.len())).is_some_and(|start| is_same_name(start, &prefix))
                && is_kept_beside(&other[prefix.len()..])
        })
        .map(|other| folder.join(other))
        .collect();
    let mut elsewhere = 0;
    let (own, here) = (whole_name(file), whole_name(folder));
    for named in named_by_gdal(file) {
        if whole_name(&named) == own {
            continue;
        }
        let is_here = named.parent().is_some_and(|it| whole_name(it) == here);
        match is_here {
            true if named.is_file() => found.push(named),
            true => {}
            false => elsewhere += 1,
        }
    }
    let mut seen = HashSet::new();
    found.retain(|file| seen.insert(whole_name(file)));
    (found, elsewhere)
}

/// Whether what follows the whole name of a file, and a dot, is the ending of a file that is kept for it: its style, that of one
/// of its layers, overviews, a mask, and what GDAL notes about each. Anything else named after a file or a folder of tiles, such as
/// a copy, a zip or a document, is not of the map, and stays.
fn is_kept_beside(rest: &str) -> bool {
    let rest = rest.to_lowercase();
    let style = &STYLE_SUFFIX[1..];
    rest == style
        || rest.ends_with(STYLE_SUFFIX)
        || ["ovr", "msk", "aux.xml", "ovr.aux.xml", "msk.aux.xml"].contains(&rest.as_str())
}

/// Whether a file is a KML that places pictures on the ground, which lie in files of their own. A KMZ holds its pictures.
fn names_pictures(file: &Path) -> bool {
    // As much of a file as is looked at.
    const MOST: u64 = 16 * 1024 * 1024;
    let is_kml = (file.extension().and_then(|it| it.to_str()))
        .is_some_and(|ending| ending.eq_ignore_ascii_case("kml"));
    let mut text = Vec::new();
    let is_read = is_kml
        && File::open(file).is_ok_and(|opened| opened.take(MOST).read_to_end(&mut text).is_ok());
    is_read && String::from_utf8_lossy(&text).contains("<GroundOverlay")
}

/// The files that GDAL says a file consists of. None when it does not open it, which is no failure here.
fn named_by_gdal(file: &Path) -> Vec<PathBuf> {
    engine::start();
    let flags = GdalOpenFlags::GDAL_OF_RASTER | GdalOpenFlags::GDAL_OF_VECTOR;
    let Ok(Some(dataset)) = engine::open_read_only(file, flags, &[], &[]) else {
        engine::forget_error();
        return Vec::new();
    };
    let mut files = Vec::new();
    // SAFETY: the dataset is open. GDAL gives a list that ends with a null, of texts that end with a zero, or no list. It is
    // ours to free.
    unsafe {
        let list = gdal_sys::GDALGetFileList(dataset.c_dataset());
        if !list.is_null() {
            let mut at = list;
            while !(*at).is_null() {
                files.push(PathBuf::from(
                    CStr::from_ptr(*at).to_string_lossy().into_owned(),
                ));
                at = at.add(1);
            }
            gdal_sys::CSLDestroy(list);
        }
    }
    engine::forget_error();
    files
}

impl Project {
    /// What a pack of this map will hold. Looks at the files, and copies nothing. A layer whose file is gone is an error:
    /// a pack that lacks a part is not what was asked for.
    pub fn packing(&self) -> Result<Packing> {
        let mut packing = Packing {
            project: self.clone(),
            files: Vec::new(),
            moved: HashMap::new(),
            folders: Vec::new(),
            findings: None,
            photos: 0,
            hidden: HashSet::new(),
            plain: HashSet::new(),
            notes: Vec::new(),
        };
        let (mut taken, mut folders) = (Taken::default(), Folders::default());
        let mut elsewhere = Vec::new();
        for layer in &self.layers {
            let gone = |error: Error| error.context(format_args!("the layer {}", layer.name));
            match &layer.content {
                LayerContent::File { file, tiles, .. } if tiles.is_some() || file.is_dir() => {
                    (packing.add_tiles(file, tiles.as_deref(), &mut taken, &mut folders))
                        .map_err(gone)?;
                }
                LayerContent::File { file, .. } | LayerContent::Vector { file, .. } => {
                    let others = (packing.add_file(FILES, file, &mut taken, &mut folders))
                        .map_err(gone)?;
                    if others > 0 {
                        elsewhere.push(layer.name.clone());
                    }
                }
                LayerContent::Basemap(service) => packing.notes.push(match service.key {
                    Some(_) => format!(
                        "{} is drawn from the internet, also where the pack is opened",
                        layer.name
                    ),
                    None => format!(
                        "{} is a service that was added on this computer: it is not drawn elsewhere until it is added there",
                        layer.name
                    ),
                }),
                LayerContent::Live { .. } => {}
            }
        }
        for layer in &self.layers {
            if layer.file().is_some_and(names_pictures) {
                packing.notes.push(format!(
                    "{} is a KML file that names pictures, which are not in the pack: it shows without them there",
                    layer.name
                ));
            }
        }
        for name in elsewhere {
            packing.notes.push(format!(
                "{name} names files in other folders, which are not in the pack"
            ));
        }
        for picture in self.pictures() {
            if packing.moved.contains_key(&whole_name(picture)) {
                continue;
            }
            let name = text_name(picture)?;
            let bytes = size_of(picture).map_err(|error| error.context("a picture of a layout"))?;
            let folder = taken.folder_for(PICTURES, std::slice::from_ref(&name))?;
            packing.put(picture, format!("{folder}/{name}"), bytes);
        }
        if let Some(file) = &self.arranged.findings {
            packing.add_findings(file)?;
        }
        Ok(packing)
    }

    /// The pictures of its layouts.
    fn pictures(&self) -> impl Iterator<Item = &Path> {
        (self.arranged.layouts.iter())
            .flat_map(|layout| &layout.items)
            .filter_map(|item| match &item.content {
                ItemContent::Picture(picture) => Some(picture.file.as_path()),
                _ => None,
            })
    }
}

impl Packing {
    fn put(&mut self, from: &Path, name: String, bytes: u64) {
        self.moved.insert(whole_name(from), name.clone());
        self.files.push(PackedFile {
            from: from.to_owned(),
            name,
            bytes,
        });
    }

    /// A file with those that belong to it, which keep their names and lie beside it in the pack too. Gives how many files it
    /// names elsewhere.
    fn add_file(
        &mut self,
        top: &str,
        file: &Path,
        taken: &mut Taken,
        folders: &mut Folders,
    ) -> Result<usize> {
        let bytes = size_of(file)?;
        let (others, elsewhere) = belonging(file, folders);
        let folder = match self.moved.get(&whole_name(file)) {
            // It belongs to one that is in already, or is shown twice.
            Some(name) => name
                .rsplit_once('/')
                .map_or("", |(folder, _)| folder)
                .to_owned(),
            None => {
                let mut names = vec![text_name(file)?];
                for other in &others {
                    if !self.moved.contains_key(&whole_name(other)) {
                        names.push(text_name(other)?);
                    }
                }
                let folder = taken.folder_for(top, &names)?;
                self.put(file, format!("{folder}/{}", names[0]), bytes);
                for other in &others {
                    if !self.moved.contains_key(&whole_name(other)) {
                        let name = format!("{folder}/{}", text_name(other)?);
                        self.put(other, name, size_of(other)?);
                    }
                }
                return Ok(elsewhere);
            }
        };
        for other in &others {
            let name = text_name(other)?;
            if !self.moved.contains_key(&whole_name(other)) && taken.take(&folder, &name) {
                self.put(other, format!("{folder}/{name}"), size_of(other)?);
            }
        }
        Ok(elsewhere)
    }

    /// A folder of tiles: those that are one raster, each where it lies in the folder, with what belongs to it. What is named
    /// after the folder, as its style is, lies beside it.
    fn add_tiles(
        &mut self,
        folder: &Path,
        tiles: Option<&[PathBuf]>,
        taken: &mut Taken,
        folders: &mut Folders,
    ) -> Result<()> {
        if self.moved.contains_key(&whole_name(folder)) {
            return Ok(());
        }
        let tiles = match tiles {
            Some(tiles) => tiles.to_vec(),
            None => TiledRaster::of_folder(folder)?.tiles().to_vec(),
        };
        let (beside, _) = belonging(folder, folders);
        let mut names = vec![text_name(folder)?];
        for other in &beside {
            names.push(text_name(other)?);
        }
        let top = taken.folder_for(FILES, &names)?;
        let inside = format!("{top}/{}", names[0]);
        self.moved.insert(whole_name(folder), inside.clone());
        self.folders.push(inside.clone());
        for (other, name) in beside.iter().zip(&names[1..]) {
            if !self.moved.contains_key(&whole_name(other)) {
                self.put(other, format!("{top}/{name}"), size_of(other)?);
            }
        }
        let mut within = HashSet::new();
        for tile in &tiles {
            let mut all = vec![tile.clone()];
            all.extend(belonging(tile, folders).0);
            for file in all {
                let parts = (file.strip_prefix(folder).ok())
                    .map(|rest| rest.iter().map(|part| part.to_str()).collect());
                let Some(parts): Option<Vec<&str>> = parts.flatten() else {
                    let (tile, folder) = (file.display(), folder.display());
                    return Err(Error::new(format!(
                        "the tile {tile} does not lie in the folder {folder}, or its name is not text"
                    )));
                };
                let name = parts.join("/");
                if parts.is_empty() || !within.insert(name.to_lowercase()) {
                    continue;
                }
                self.put(&file, format!("{inside}/{name}"), size_of(&file)?);
            }
        }
        Ok(())
    }

    /// The file of findings, and the photos that its findings name. A photo that is gone is said, and left out.
    fn add_findings(&mut self, file: &Path) -> Result<()> {
        let cannot = |error: Error| error.context("the findings");
        let bytes = size_of(file).map_err(cannot)?;
        let findings = Findings::open(file).map_err(cannot)?;
        let name = text_name(file)?;
        self.put(file, format!("{FINDINGS}/{name}"), bytes);
        self.findings = Some(file.to_owned());
        let photos = photo_folder(file);
        let folder = text_name(&photos)?;
        let (mut seen, mut gone) = (HashSet::new(), 0);
        for photo in findings.all().iter().flat_map(|finding| &finding.photos) {
            // The engine refuses other names, but a file of another program may hold them.
            let is_plain =
                Path::new(photo).file_name().and_then(|it| it.to_str()) == Some(photo.as_str());
            if !is_plain || !seen.insert(photo.to_lowercase()) {
                continue;
            }
            let from = photos.join(photo);
            let Ok(bytes) = size_of(&from) else {
                gone += 1;
                continue;
            };
            // Marks that cannot be read may hide something: such a photo does not leave.
            let marks = photo_marks(&from).map_err(cannot)?;
            let hides = marks.iter().any(|mark| mark.kind == MarkKind::Blur);
            match hides {
                true => self.hidden.insert(self.files.len()),
                false => self.plain.insert(self.files.len()),
            };
            self.put(&from, format!("{FINDINGS}/{folder}/{photo}"), bytes);
            self.photos += 1;
            // What is drawn goes along as it is. With something hidden, only what stays changeable does, written anew.
            let kept = marks_file(&from);
            if let (false, Ok(bytes)) = (hides, size_of(&kept)) {
                self.put(
                    &kept,
                    format!("{FINDINGS}/{folder}/{photo}{MARKS_SUFFIX}"),
                    bytes,
                );
            }
        }
        match self.hidden.len() {
            0 => {}
            1 => self.notes.push(
                "1 photo goes with what is hidden in its pixels, and says only its place, its direction and its time".into(),
            ),
            count => self.notes.push(format!(
                "{count} photos go with what is hidden in their pixels, and say only their place, their direction and their time"
            )),
        }
        match self.photos - self.hidden.len() {
            0 => {}
            1 => self.notes.push(
                "1 photo goes as it is, with what it says of its place, its time and the camera".into(),
            ),
            count => self.notes.push(format!(
                "{count} photos go as they are, with what they say of their place, their time and the camera"
            )),
        }
        match gone {
            0 => {}
            1 => self.notes.push("1 photo of the findings is gone".into()),
            count => (self.notes).push(format!("{count} photos of the findings are gone")),
        }
        Ok(())
    }

    /// The files that go in, in the order they are written.
    pub fn files(&self) -> &[PackedFile] {
        &self.files
    }

    /// The bytes of all of them together.
    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|file| file.bytes).sum()
    }

    /// What who packs should know: what is not in the pack, and what the photos say.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// Whether the map has findings, of which a report can go along.
    pub fn has_findings(&self) -> bool {
        self.findings.is_some()
    }

    /// How many photos of findings go in.
    pub fn photos(&self) -> usize {
        self.photos
    }

    /// The bytes free where this result would be written, if the system says.
    pub fn free_space(result: &Path) -> Option<u64> {
        let result = std::path::absolute(result).ok()?;
        free_space(result.parent()?)
    }

    /// The project as it is in a pack that lies in `root`.
    fn project_in(&self, root: &Path) -> Result<Project> {
        let moved = |file: &Path| -> Result<PathBuf> {
            let name = (self.moved.get(&whole_name(file)))
                .ok_or_else(|| Error::new(format!("{} is not in the pack", file.display())))?;
            Ok(name
                .split('/')
                .fold(root.to_owned(), |path, part| path.join(part)))
        };
        let mut project = self.project.clone();
        for layer in &mut project.layers {
            match &mut layer.content {
                LayerContent::File { file, tiles, .. } => {
                    if let Some(tiles) = tiles {
                        let folder = moved(file)?;
                        for tile in tiles {
                            let rest = tile.strip_prefix(&*file).map_err(|_| {
                                Error::new(format!("{} is not in the pack", tile.display()))
                            })?;
                            *tile = folder.join(rest);
                        }
                    }
                    *file = moved(file)?;
                }
                LayerContent::Vector { file, .. } => *file = moved(file)?,
                LayerContent::Basemap(_) | LayerContent::Live { .. } => {}
            }
        }
        for item in (project.arranged.layouts.iter_mut()).flat_map(|layout| &mut layout.items) {
            if let ItemContent::Picture(picture) = &mut item.content {
                picture.file = moved(&picture.file)?;
            }
        }
        if let Some(file) = &mut project.arranged.findings {
            *file = moved(file)?;
        }
        Ok(project)
    }

    /// The report and the table of the findings, as texts.
    fn reported(&self, asked: &PackReport) -> Result<(String, String)> {
        let Some(file) = &self.findings else {
            return Err(Error::new("the map has no findings to report"));
        };
        let findings = Findings::open(file)?;
        let report = findings.report(&FindingsReport {
            title: asked.title,
            file: Some(file),
            under: asked.under,
            per_page: asked.per_page,
        })?;
        Ok((report.html()?, findings.csv()))
    }

    /// Writes the pack: a zip when the name ends in `.zip`, which holds one folder of its name, and else a folder. The project
    /// in it has the name of the pack. A folder that holds anything is never replaced, and a zip only when `overwrite`
    /// says so. A failure, or a stop, leaves nothing behind.
    pub fn save(
        &self,
        result: &Path,
        report: Option<&PackReport>,
        overwrite: bool,
        on_progress: OnProgress,
    ) -> Result<Packed> {
        self.write(result, report, overwrite, on_progress)
            .map_err(|error| match error.is_cancelled() {
                true => error,
                false => error.context(format_args!("cannot pack to {}", result.display())),
            })
    }

    fn write(
        &self,
        result: &Path,
        report: Option<&PackReport>,
        overwrite: bool,
        on_progress: OnProgress,
    ) -> Result<Packed> {
        let result = std::path::absolute(result).map_err(told)?;
        let is_zip = (result.extension()).is_some_and(|ending| ending.eq_ignore_ascii_case("zip"));
        let name = match is_zip {
            true => result.file_stem(),
            false => result.file_name(),
        };
        let Some(name) = name
            .and_then(|name| name.to_str())
            .filter(|it| !it.is_empty())
        else {
            return Err(Error::new("it has no name, or one that is not text"));
        };
        let reported = report.map(|asked| self.reported(asked)).transpose()?;
        let project_name = format!("{name}.{PROJECT_ENDING}");
        let report_names = (
            format!("{name}-report.html"),
            format!("{name}-findings.csv"),
        );
        let mut made: Vec<(&str, &str)> = Vec::new();
        if let Some((html, csv)) = &reported {
            made.push((&report_names.0, html));
            made.push((&report_names.1, csv));
        }
        // Counted again as photos with something hidden are written anew: how large they get is known only then.
        let (mut all, mut anew) = (0_u64, 0_usize);
        all += self.bytes() + made.iter().map(|(_, text)| text.len() as u64).sum::<u64>();
        if let Some(free) = Packing::free_space(&result)
            && free < all
        {
            return Err(Error::new(format!(
                "it needs {}, and the disk has {} free",
                bytes_text(all),
                bytes_text(free)
            )));
        }
        // What is made here is written in a moment, and is not counted.
        let (mut done, copied) = (0_u64, self.bytes());
        let mut on_bytes = |count: u64| {
            done += count;
            match on_progress(done as f64 / copied.max(1) as f64) {
                std::ops::ControlFlow::Continue(()) => Ok(()),
                std::ops::ControlFlow::Break(()) => Err(Error::cancelled()),
            }
        };
        if is_zip {
            let sources: Vec<&Path> = self.files.iter().map(|file| file.from.as_path()).collect();
            let new = NewFile::create(&result, &sources, overwrite)?;
            let mut zip = ZipOut::new(File::create_new(new.path()).map_err(told)?);
            // A project says of a folder of tiles that it is one, which it sees on the disk.
            let shape = tempfile::tempdir().map_err(told)?;
            for folder in &self.folders {
                fs::create_dir_all(within(shape.path(), folder)).map_err(told)?;
            }
            let project = self.project_in(shape.path())?.text(shape.path())?;
            let mut add = |inside: &str, text: &str| {
                let bytes = text.as_bytes();
                let name = format!("{name}/{inside}");
                let now = Some(SystemTime::now());
                zip.add(&name, now, bytes.len() as u64, &mut &bytes[..], &mut |_| {
                    Ok(())
                })
            };
            add(&project_name, &project)?;
            for (inside, text) in &made {
                add(inside, text)?;
            }
            for (at, file) in self.files.iter().enumerate() {
                let inside = format!("{name}/{}", file.name);
                if self.hidden.contains(&at) {
                    let photo = hidden_photo(&file.from)?;
                    let now = Some(SystemTime::now());
                    let mut quiet = |_| Ok(());
                    for (inside, bytes) in [
                        (inside.clone(), Some(&photo.photo)),
                        (format!("{inside}{MARKS_SUFFIX}"), photo.marks.as_ref()),
                    ] {
                        let Some(bytes) = bytes else { continue };
                        zip.add(
                            &inside,
                            now,
                            bytes.len() as u64,
                            &mut &bytes[..],
                            &mut quiet,
                        )?;
                        all += bytes.len() as u64;
                        anew += 1;
                    }
                    (all, anew) = (all - file.bytes, anew - 1);
                    on_bytes(file.bytes)?;
                    continue;
                }
                self.refuse_new_blur(at)?;
                let mut from = File::open(&file.from).map_err(cannot_read(&file.from))?;
                let changed = from.metadata().and_then(|about| about.modified()).ok();
                zip.add(&inside, changed, file.bytes, &mut from, &mut on_bytes)
                    .map_err(|error| named(error, &file.from))?;
            }
            zip.finish()?;
            new.finish()?;
        } else {
            let new = NewFolder::create(&result)?;
            for folder in &self.folders {
                fs::create_dir_all(within(new.path(), folder)).map_err(told)?;
            }
            for (at, file) in self.files.iter().enumerate() {
                let to = within(new.path(), &file.name);
                if let Some(folder) = to.parent() {
                    fs::create_dir_all(folder).map_err(told)?;
                }
                if self.hidden.contains(&at) {
                    let photo = hidden_photo(&file.from)?;
                    let mut marks = to.clone().into_os_string();
                    marks.push(MARKS_SUFFIX);
                    for (to, bytes) in [
                        (to, Some(&photo.photo)),
                        (PathBuf::from(marks), photo.marks.as_ref()),
                    ] {
                        let Some(bytes) = bytes else { continue };
                        fs::write(to, bytes).map_err(told)?;
                        all += bytes.len() as u64;
                        anew += 1;
                    }
                    (all, anew) = (all - file.bytes, anew - 1);
                    on_bytes(file.bytes)?;
                    continue;
                }
                self.refuse_new_blur(at)?;
                copy(&file.from, &to, file.bytes, &mut on_bytes)
                    .map_err(|error| named(error, &file.from))?;
            }
            for (inside, text) in &made {
                fs::write(new.path().join(inside), text).map_err(told)?;
            }
            let project = self.project_in(new.path())?.text(new.path())?;
            fs::write(new.path().join(&project_name), project).map_err(told)?;
            new.finish()?;
        }
        Ok(Packed {
            project: project_name,
            files: self.files.len() + anew + made.len() + 1,
            report: reported.is_some().then_some(report_names.clone()),
            is_zip,
            bytes: all,
        })
    }
}

impl Packing {
    /// A large pack takes minutes before it comes to the photos, and something may be hidden on one meanwhile: it must not
    /// leave as it was.
    fn refuse_new_blur(&self, at: usize) -> Result<()> {
        if !self.plain.contains(&at) {
            return Ok(());
        }
        let photo = &self.files[at].from;
        let marks = photo_marks(photo).map_err(|error| named(error, photo))?;
        match marks.iter().any(|mark| mark.kind == MarkKind::Blur) {
            true => Err(Error::new(format!(
                "the marks of {} changed while it was packed: pack again",
                photo.display()
            ))),
            false => Ok(()),
        }
    }
}

/// A photo with something hidden as it goes into a pack.
fn hidden_photo(photo: &Path) -> Result<Hidden> {
    let written = hidden(photo, LONGEST_PHOTO_PICTURE).map_err(|error| named(error, photo))?;
    written.ok_or_else(|| {
        Error::new(format!(
            "the marks of {} changed while it was packed: pack again",
            photo.display()
        ))
    })
}

fn told(error: std::io::Error) -> Error {
    Error::new(error.to_string())
}

fn cannot_read(file: &Path) -> impl Fn(std::io::Error) -> Error + '_ {
    move |error| Error::new(format!("cannot read {}: {error}", file.display()))
}

/// Says which file a failure is about, unless the user stopped the work.
fn named(error: Error, file: &Path) -> Error {
    match error.is_cancelled() {
        true => error,
        false => error.context(format_args!("{}", file.display())),
    }
}

/// Where a name of the pack, with forward slashes, lies in a folder.
fn within(folder: &Path, name: &str) -> PathBuf {
    name.split('/')
        .fold(folder.to_owned(), |path, part| path.join(part))
}

/// Copies a file of `size` bytes, with the time it was changed. One that gives another number of bytes changed meanwhile.
fn copy(
    from: &Path,
    to: &Path,
    size: u64,
    on_bytes: &mut dyn FnMut(u64) -> Result<()>,
) -> Result<()> {
    let mut source = File::open(from).map_err(cannot_read(from))?;
    let mut result = File::create_new(to).map_err(told)?;
    let mut piece = vec![0_u8; CHUNK.min(size.max(1) as usize)];
    let mut copied = 0_u64;
    loop {
        let count = source.read(&mut piece).map_err(cannot_read(from))?;
        if count == 0 {
            break;
        }
        copied += count as u64;
        if copied > size {
            break;
        }
        result.write_all(&piece[..count]).map_err(told)?;
        on_bytes(count as u64)?;
    }
    if copied != size {
        return Err(Error::new("it changed while it was packed"));
    }
    if let Ok(changed) = source.metadata().and_then(|about| about.modified()) {
        // A file without its time is still the file.
        let _ = result.set_modified(changed);
    }
    Ok(())
}

/// A number of bytes for people: `3.4 GB`.
fn bytes_text(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} bytes");
    }
    let mut size = bytes as f64 / 1000.0;
    let mut unit = 0;
    while size >= 999.95 && unit + 1 < UNITS.len() {
        size /= 1000.0;
        unit += 1;
    }
    format!("{size:.1} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_of_the_same_name_go_to_folders_of_their_own() {
        let mut taken = Taken::default();
        let names = |all: &[&str]| all.iter().map(|it| it.to_string()).collect::<Vec<_>>();
        let first = taken.folder_for("files", &names(&["a.tif", "a.tif.ovr"]));
        assert_eq!(first.unwrap(), "files");
        assert_eq!(
            taken.folder_for("files", &names(&["b.tif"])).unwrap(),
            "files"
        );
        // One of its names is taken, in other letters.
        let second = taken.folder_for("files", &names(&["c.tif", "A.TIF.OVR"]));
        assert_eq!(second.unwrap(), "files/2");
        assert_eq!(
            taken.folder_for("files", &names(&["c.tif"])).unwrap(),
            "files"
        );
        assert_eq!(
            taken.folder_for("files", &names(&["c.tif"])).unwrap(),
            "files/3"
        );
        assert!(!taken.take("files", "B.tif"));
        assert!(taken.take("files", "d.tif"));
    }

    #[test]
    fn sizes_are_said_as_people_say_them() {
        let said: Vec<String> = [0, 999, 1000, 1_234_567, 999_960_000, 5_400_000_000_000_000]
            .map(bytes_text)
            .into();
        assert_eq!(
            said,
            [
                "0 bytes",
                "999 bytes",
                "1.0 KB",
                "1.2 MB",
                "1.0 GB",
                "5400.0 TB"
            ]
        );
    }
}
