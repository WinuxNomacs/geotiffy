//! The files of layers, as the map and every tool open them: with overviews that could not be kept beside them, with
//! edits that are not saved yet, and those of live layers, which are worked out from others.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use geotiffy_core::{
    EditedView, Live, Raster, Style, TemporaryOverviews, TiledRaster, VectorStyle,
};

/// How to open the file of a layer. It opens the same when the layer has been edited further since.
#[derive(Clone)]
pub struct LayerFile {
    path: PathBuf,
    /// The name of the raster, in a file that holds several as a GeoPackage does.
    layer: Option<String>,
    /// Tells whether two names are of the same file.
    real: PathBuf,
    /// Of a folder of tiles, those that were found when it was opened.
    tiled: Option<TiledRaster>,
    overviews: Option<Arc<TemporaryOverviews>>,
    edits: Option<EditedView>,
    live: Option<Arc<LiveFile>>,
    gate: Arc<Gate>,
}

/// What works out a live layer, with the files that it reads, as they were when it was made.
struct LiveFile {
    live: Live,
    sources: Vec<LayerFile>,
    /// That of its layer, for the names of files made from it.
    name: String,
}

impl LayerFile {
    /// Asks the disk, so it is not for the thread of the window.
    #[cfg(test)]
    pub fn new(path: PathBuf) -> Self {
        LayerFile::of(path, None)
    }

    /// The raster of this name in a file that holds several, or the only one of a file. Asks the disk, so it is not for the
    /// thread of the window.
    pub fn of(path: PathBuf, layer: Option<String>) -> Self {
        LayerFile {
            real: path.canonicalize().unwrap_or_else(|_| path.clone()),
            path,
            layer,
            tiled: None,
            overviews: None,
            edits: None,
            live: None,
            gate: Arc::default(),
        }
    }

    /// These files as one raster. Those that are gone or do not fit are left out. Reads what each says about itself.
    pub fn of_tiles(files: &[PathBuf]) -> Result<Self, String> {
        let tiled = TiledRaster::of_files(files).map_err(|error| error.to_string())?;
        Ok(LayerFile::of(tiled.folder().to_owned(), None).with_tiles(Some(tiled)))
    }

    /// With the tiles that were found in its folder. They stay those until the layer is reloaded.
    pub fn with_tiles(self, tiled: Option<TiledRaster>) -> Self {
        let Some(tiled) = tiled else {
            return self;
        };
        let folder = tiled.folder();
        let folder = folder.canonicalize().unwrap_or_else(|_| folder.to_owned());
        LayerFile {
            // Two layers can show different tiles of one folder.
            real: folder.join(tiled.mark()),
            tiled: Some(tiled),
            ..self
        }
    }

    pub fn tiled(&self) -> Option<&TiledRaster> {
        self.tiled.as_ref()
    }

    /// The files that it is made of, for a project. Those of a project that are gone now stay in it.
    pub fn tiles(&self) -> Option<Vec<PathBuf>> {
        let tiled = self.tiled()?;
        let mut tiles = tiled.tiles().to_vec();
        if !tiled.is_whole_folder() {
            tiles.extend(tiled.left_out().iter().map(|file| file.path.clone()));
            tiles.sort();
        }
        Some(tiles)
    }

    /// The same, to be looked at again: tiles may have come or gone. Not for the thread of the window.
    pub fn looked_at_again(&self) -> Result<Self, String> {
        let overviews = self.overviews.clone();
        match (&self.tiled, self.tiles()) {
            (Some(tiled), _) if tiled.is_whole_folder() => {
                let again = TiledRaster::of_folder(tiled.folder());
                let again = again.map_err(|error| error.to_string())?;
                // Those that could not be kept in the folder are of the tiles that were there.
                let overviews = overviews.filter(|_| again.mark() == tiled.mark());
                Ok(self
                    .clone()
                    .with_tiles(Some(again))
                    .with_overviews(overviews))
            }
            (Some(tiled), Some(tiles)) => {
                let again = TiledRaster::of_files(&tiles).map_err(|error| error.to_string())?;
                let overviews = overviews.filter(|_| again.mark() == tiled.mark());
                Ok(self
                    .clone()
                    .with_tiles(Some(again))
                    .with_overviews(overviews))
            }
            _ => Ok(self.clone()),
        }
    }

    /// A live layer of this name, which reads these files. Its own file lies in a temporary folder.
    pub fn live(live: Live, sources: Vec<LayerFile>, name: &str) -> Self {
        let path = live.path().to_owned();
        LayerFile {
            real: path.clone(),
            path,
            layer: None,
            tiled: None,
            overviews: None,
            edits: None,
            live: Some(Arc::new(LiveFile {
                live,
                sources,
                name: name.to_owned(),
            })),
            gate: Arc::default(),
        }
    }

    pub fn is_live(&self) -> bool {
        self.live.is_some()
    }

    /// Whether it shows edits that its file does not hold yet.
    pub fn has_edits(&self) -> bool {
        self.edits.is_some()
    }

    /// The name of the file as the user knows it. That of a live layer, which has no file of its own.
    pub fn file_name(&self) -> String {
        match &self.live {
            Some(live) => live.name.clone(),
            None => self
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        }
    }

    /// The name without its ending, to name files made from it after. That of a live layer has only letters, digits and
    /// hyphens.
    pub fn stem(&self) -> String {
        match &self.live {
            // The name of a folder has no ending.
            None if self.tiled.is_some() => self.file_name(),
            Some(live) => {
                let letters = live
                    .name
                    .chars()
                    .map(|it| if it.is_alphanumeric() { it } else { '-' });
                let stem: String = letters.collect();
                let parts: Vec<&str> = stem.split('-').filter(|part| !part.is_empty()).collect();
                parts.join("-")
            }
            None => self
                .path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn layer(&self) -> Option<&str> {
        self.layer.as_deref()
    }

    /// The same file, as the raster that it turned out to be when it was opened: the only one of a file needs no name.
    pub fn named(&self, layer: Option<String>) -> Self {
        LayerFile {
            layer,
            ..self.clone()
        }
    }

    /// Where its style is kept, so that it opens with it: beside the file, and under the name of the raster too.
    pub fn style_file(&self) -> geotiffy_core::Result<PathBuf> {
        match &self.layer {
            Some(layer) => VectorStyle::beside_layer(&self.path, Some(layer)),
            None => match &self.tiled {
                Some(tiled) => tiled.style_file(),
                None => Ok(Style::beside(&self.path)),
            },
        }
    }

    pub fn overviews(&self) -> Option<&TemporaryOverviews> {
        self.overviews.as_deref()
    }

    pub fn with_overviews(&self, overviews: Option<Arc<TemporaryOverviews>>) -> Self {
        LayerFile {
            overviews,
            ..self.clone()
        }
    }

    /// `None` for the file as it is on the disk.
    pub fn with_edits(&self, edits: Option<EditedView>) -> Self {
        LayerFile {
            edits,
            ..self.clone()
        }
    }

    /// Tells it from every other file.
    pub fn real(&self) -> &Path {
        &self.real
    }

    pub fn is_same_file(&self, other: &LayerFile) -> bool {
        self.real == other.real
    }

    /// Has two layers with the same file wait for each other when it is replaced.
    pub fn share_gate(&mut self, other: &LayerFile) {
        self.gate = other.gate.clone();
    }

    pub fn gate(&self) -> &Arc<Gate> {
        &self.gate
    }

    /// Opens it for a while. What says that it is in use comes first, so that it is dropped after the raster.
    pub fn open(&self) -> Result<(InUse, Raster), String> {
        let in_use = self.in_use();
        Ok((in_use, self.open_to_draw()?))
    }

    /// Says that the file is being read, for as long as it is kept. Waits while the file is being replaced. A live layer
    /// reads the files of its sources too.
    pub fn in_use(&self) -> InUse {
        let sources = self.live.iter().flat_map(|live| &live.sources);
        let sources = sources.map(LayerFile::in_use).collect();
        let mut state = self.gate.lock();
        while state.is_shut {
            state = (self.gate.changed.wait(state)).unwrap_or_else(PoisonError::into_inner);
        }
        state.readers += 1;
        InUse {
            file: self.clone(),
            _sources: sources,
        }
    }

    /// Only for the threads that draw tiles: they let go of the file when they are told to. This has to be kept until the raster
    /// is closed.
    pub fn open_to_draw(&self) -> Result<Raster, String> {
        if let Some(live) = &self.live {
            return live.live.open().map_err(|error| error.to_string());
        }
        match (&self.edits, &self.overviews, &self.tiled) {
            (Some(edits), ..) => Raster::open_edited(edits),
            (None, Some(overviews), Some(tiled)) => tiled.open_with(overviews),
            (None, Some(overviews), None) => Raster::open_with(&self.path, overviews),
            (None, None, _) => self.open_as_kept(),
        }
        .map_err(|error| error.to_string())
    }

    /// As it lies on the disk: without edits, and without overviews that lie elsewhere.
    pub fn open_as_kept(&self) -> geotiffy_core::Result<Raster> {
        match &self.tiled {
            Some(tiled) => tiled.open(),
            None => Raster::open_layer(&self.path, self.layer.as_deref()),
        }
    }
}

/// Keeps a file from being replaced, and the temporary files that belong to it from being deleted.
pub struct InUse {
    file: LayerFile,
    /// Those of the sources of a live layer, let go after its own.
    _sources: Vec<InUse>,
}

impl Drop for InUse {
    fn drop(&mut self) {
        self.file.gate.lock().readers -= 1;
        self.file.gate.changed.notify_all();
    }
}

/// Counts who reads a file, and keeps it closed while it is replaced.
#[derive(Default)]
pub struct Gate {
    state: Mutex<GateState>,
    changed: Condvar,
}

#[derive(Default)]
struct GateState {
    readers: usize,
    is_shut: bool,
}

impl Gate {
    fn lock(&self) -> MutexGuard<'_, GateState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until nobody reads the file, and lets nobody open it until the answer is dropped. `None` when `gives_up` says so first.
    pub fn shut(&self, mut gives_up: impl FnMut() -> bool) -> Option<Shut<'_>> {
        let mut state = self.lock();
        while state.readers > 0 || state.is_shut {
            if gives_up() {
                return None;
            }
            let wait = Duration::from_millis(50);
            (state, _) =
                (self.changed.wait_timeout(state, wait)).unwrap_or_else(PoisonError::into_inner);
        }
        state.is_shut = true;
        Some(Shut(self))
    }

    /// Does something that must not happen while the file is being replaced, or leaves it.
    pub fn unless_shut(&self, act: impl FnOnce()) {
        let state = self.lock();
        if !state.is_shut {
            act();
        }
    }
}

/// Nobody opens the file as long as this is there.
pub struct Shut<'a>(&'a Gate);

impl Drop for Shut<'_> {
    fn drop(&mut self) {
        self.0.lock().is_shut = false;
        self.0.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::thread;

    use super::*;

    #[test]
    fn a_file_is_replaced_only_when_nobody_reads_it_and_nobody_opens_it_meanwhile() {
        let file = LayerFile::new("map.tif".into());
        let mut other = LayerFile::new("map.tif".into());
        assert!(file.is_same_file(&other));
        other.share_gate(&file);

        let reading = other.in_use();
        let mut asked = 0;
        let shut = file.gate().shut(|| {
            asked += 1;
            asked > 2
        });
        assert!(shut.is_none());
        drop(reading);

        let shut = file.gate().shut(|| panic!("nobody reads it"));
        let mut is_done = false;
        file.gate().unless_shut(|| is_done = true);
        assert!(!is_done);
        let (sender, opened) = channel();
        let reader = thread::spawn(move || {
            let _in_use = other.in_use();
            sender.send(()).unwrap();
        });
        assert!(opened.recv_timeout(Duration::from_millis(200)).is_err());
        drop(shut);
        opened.recv_timeout(Duration::from_secs(20)).unwrap();
        reader.join().unwrap();
        file.gate().unless_shut(|| is_done = true);
        assert!(is_done && file.gate().shut(|| true).is_some());
    }

    #[test]
    fn two_names_of_one_file_are_the_same_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("map.tif");
        std::fs::write(&path, "").unwrap();
        std::fs::create_dir(folder.path().join("below")).unwrap();
        let other = folder.path().join("below").join("..").join("map.tif");
        let file = LayerFile::new(path);
        assert!(file.is_same_file(&LayerFile::new(other)));
        let third = LayerFile::new(folder.path().join("other.tif"));
        assert!(!file.is_same_file(&third));
    }
}
