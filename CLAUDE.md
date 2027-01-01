# CLAUDE.md

Geotiffy: one cross-platform program to view, edit and analyse GeoTIFF files, as a native desktop app, a CLI
and an SDK (Rust and Python). Windows and Linux come first, then macOS.

Stack: Rust, with GDAL and PROJ linked statically, and egui for the app.

## State

The stack is proven. [upcoming-changes.md](upcoming-changes.md) holds the phases, the stack research, the
decisions and the results so far.

## Working here

- Claude may push `main` and branches of this repository without asking (the user, 2026-12-12), once they are tested and checked for personal data. Tags, releases and
  force-pushes still need a yes each time.

## Environment

Building GDAL and PROJ from source needs more than Rust: a C++ compiler, CMake 3.22.1 or later, and the `sqlite3`
command on `PATH`. On Windows, use the MSVC Rust toolchain with the Visual Studio Build Tools (C++ workload).

```
cargo xtask fetch                            # once, and when downloads.rs changes: GDAL, PROJ, the datum grids and the geoid models
cargo build --release
cargo nextest run
cargo clippy --all-targets -- -D warnings
cargo fmt --all --check
cargo deny check
cargo xtask package --trial                  # the files of a release in dist, from the built program: zip and MSI, or tarball
cargo xtask notices                          # after a change of a library: writes THIRD-PARTY.txt (needs cargo-about, and says how to get it)
uv run --no-editable --project crates/python pytest crates/python    # builds the Python package, and tests it
uv run --no-editable --project crates/python ruff check crates/python    # and: ruff format crates/python
uv run --no-editable --project crates/python mypy --config-file crates/python/pyproject.toml crates/python/geotiffy
```

For quick loops, compile only our own crates without optimising, which takes seconds. One test times out that way, so finish with the plain command above:

```
cargo nextest run --release --locked --config profile.release.package.geotiffy.opt-level=0 --config profile.release.package.geotiffy-core.opt-level=0 -p geotiffy-core -E 'test(features)'
```

The first build of each profile compiles GDAL and PROJ and takes minutes; later ones take seconds. Run it in the background or
without a time limit, so that it is not cut off.

Linux builds and tests run in a container of the oldest supported system, from PowerShell or bash at the repo root:

```
docker build -t geotiffy-build:el9 docker/build-el9
docker run --rm -v "${PWD}:/src:ro" -v geotiffy-cargo-el9:/cache geotiffy-build:el9 cargo nextest run --release --locked
docker run --rm -v "${PWD}:/src:ro" -v geotiffy-cargo-el9:/cache geotiffy-build:el9 uv run --locked --no-editable --project crates/python pytest crates/python
```

The container is for amd64 and runs poorly on a Mac with Apple silicon: do the Linux runs on the Windows machine (the user, 2026-12-19).
The tarball for Linux is made there too: make `dist`, and add `-v "${PWD}/dist:/src/dist"` to `docker run` for `cargo xtask package`.
Another checkout mounted at `/src` (a worktree of `main`, say) builds into the same cache volume, and cargo goes by file times: afterwards, run
`git diff --name-only <its branch> | xargs touch` in this checkout, or its next run links the other checkout's crates. A worktree has no
`third_party/`: make the empty folder in it, and mount this checkout's over it (`-v <this checkout>/third_party:/src/third_party:ro`).
To build a worktree on Windows itself, make `third_party` a junction to this checkout's (`New-Item -ItemType Junction`), which saves fetching it again. Before
`git worktree remove`, take away the junction alone with cmd's `rmdir` (without `/s`), so that the removal cannot reach the shared sources.

After a change to the app, use the `check-window` skill: the tests draw without a real window and miss driver crashes.

## Structure

- `crates/core`: the engine. No GDAL types in its public API. Long work reports through `job.rs`, every file is
  written through `new_file.rs`, `web.rs` is the only place that uses the network, and `database.rs` the only one that calls SQLite.
  `heights/` reads geoid models itself, since PROJ is built to open no grid on disk; its list `models.txt` is written by `list_models.py`.
- `crates/dji-mission`: reads the missions of DJI's drones. A Rust package of its own for anyone to use (the user, 2026-12-27), so it knows nothing of Geotiffy, and
  brings in as little as possible. The engine makes layers of what it reads in `features/mission.rs`. Not on crates.io yet: publishing needs the user's yes.
- `crates/geotiffy/src/app/standing.rs`: the ponds of the job "Find standing water", and `guide/water.rs` and `guide/pond_tools.rs` what the user sets for them. The engine gives a
  picture of cells once (`pond_picture.rs`), so that another amount of rain needs no reading of the survey. What one question keeps for the next is behind one lock.
- `crates/geotiffy/src/app/findings.rs`: the panel "Findings". The engine's `findings.rs` holds the file of findings and refuses what it cannot hold, so the
  panel keeps what is typed in a copy and gives each change to the engine, which writes the whole file anew. Photos are in `findings/photos.rs`, read and copied in
  threads of their own. The engine's `photos.rs` reads what a photo says about itself from GDAL's EXIF, and keeps copies in the folder beside the file.
  What is drawn on a photo is the engine's `photo_marks.rs`: kept in a file beside the photo, and put onto pixels there and nowhere else, so that the window
  (`findings/marking.rs`), the report and a saved copy show the same. Whatever sends a photo out of the computer draws its blurs first, as the pack does.
  The report and the CSV are the engine's `findings_report.rs`. What a printed page holds is CSS in `report.rs`, which no test prints: after a change to it, print
  a report with a browser (headless Edge or Chrome, `--print-to-pdf`) and look at the pages.
- `crates/core/src/pack.rs`: "Pack to share", a map with all its files in a folder or a zip. Which files belong to a layer is said there, by GDAL's list and by name,
  so that nothing else of a folder leaves the computer. `zip_out.rs` writes the zip, stored and of any size: Python's `zipfile` reads it in a test of the Python package.
- `crates/core/src/over_surface.rs`: brings the heights of features to what those of a surface count from. Whatever compares the two uses it, as `clearance.rs` does.
- `crates/core/src/tiled.rs`: a folder of tiles as one raster, as a virtual raster of our own in a temporary folder. `Raster::open` takes a folder, and
  the commands open rasters through `sources.rs` in `crates/geotiffy`, which says what was left out.
- `crates/geotiffy`: the program: command line (`main.rs` and a file for each command) and window (`app/`). Its window tests (`app/tests/`) click
  with kittest, which presses where a widget was when it was found: after opening a panel that fills in (the panel "Style" measures its raster),
  wait for `is_quiet` before clicking in it, or the click misses, mostly on Linux.
  A panic "No glyph for" U+1F525 in one is egui's warning that two widgets share an ID, and so their state: give one of them a scope with `ui.push_id`.
- `crates/scene`: draws the 3D view with wgpu: on the window's device, or on one it asks for when the command line or Python wants a picture.
- `crates/geotiffy/src/app/sizes.rs`: what the window shows and takes sizes in, metric or US. Every size worked out by a tool goes through it, and a
  field for a size is a `Typed`. The engine's `measures.rs` has the units, and reports take one of its `Measures`.
- `crates/geotiffy/src/app/heights.rs`: what heights count from, in the window. In its tests no model is ever downloaded or found on the computer:
  use those inside the program, EGM2008 and EGM96.
- `crates/geotiffy/src/app/waiting.rs`: the ring at the pointer while a tool works something out. A tool that follows the pointer gives it a `Waiting`.
- `crates/geotiffy/src/file_types.rs`: a test only. A new kind of file that the engine opens goes into the three lists in `installer` too, or it fails.
- `crates/geotiffy/src/app/ground.rs`: the ground of the map, one raster whose heights the 3D view and the tools use. A tool for heights chooses with
  `choose_heights` of `Pick`, which starts with it, and a tool for values with `choose`.
- `crates/geotiffy/src/app/look.rs` has the colours, and `keyboard.rs` what the keys go to. A list that scrolls uses `show_following`, and its rows `in_row`.
  Every widget needs a name: `app/tests/every_stop.rs` goes around with Tab, so give a new panel or job a place in it.
- `crates/geotiffy/src/region.rs`: the country of the system, for the usual paper and units. Its part for macOS is only tried on a Mac.
- `crates/core/tests`: one program for all files (`main.rs` names them), since each program has GDAL in it and takes seconds to link and start.
  Its name is `engine`: run it alone with `--test engine`.
- `docs/command-line.md`: the commands. Scripts depend on its JSON names and exit codes, so change them with care.
- `docs/python.md`: the guide to the Python package. A test runs its examples, and those of the README and of `crates/python/README.md`
  (only those whose fence starts at the first column, and it counts them: an example inside a list is not run),
  which is the page of the package on PyPI.
- `CHANGELOG.md`: what changed for users. The section of a version is also the text of its release, and the tag needs one.
- `crates/gdal-src`: builds the official releases of GDAL and PROJ, with datum grids and a newer libpng inside, and replaces the
  crates.io package of that name. To update one, change its version and checksum in `downloads.rs`. `border.rs` changes two grids and
  PROJ's database: after an update of PROJ the build stops once and prints a new checksum for it, and check whether it still needs `reopen_after_fork` and `keep_ensembles_apart`. After an update of GDAL, check whether it still needs
  `renew_png`, `repair_readers`, `refuse_named_files`, `repair_threads` and `repair_lerc` in `build.rs`. GDAL is built without GEOS, so
  its operations that need GEOS fail or quietly drop shapes (GeoJSON's cutting at the date line did): do them in the engine, with `geo`.
- `crates/python`: the Python package, with PyO3 and maturin. It only translates between Python and the engine.
- `THIRD-PARTY.txt`: the notices of everything built in, which every copy of the program carries (`licences.rs` in the core). The lists in
  `crates/xtask/src/notices.rs` name what is not written in Rust.
- `assets`: the icon, and the pictures of the installer. After a change to `icon.svg`, run `make_icons.py`.
- `installer`: what the packages hold besides the program: the Windows installer (`geotiffy.wxs`, whose upgrade code must never change),
  the files for Linux desktops, and `Geotiffy.app`'s `Info.plist` for macOS (whose identifier must never change either). `crates/xtask/src/package.rs` makes the packages. Never install a trial on the user's machine without asking.
- `crates/test-files`: writes the synthetic GeoTIFFs the tests use.
- `crates/xtask`: development commands.
- `cmake/toolchain.cmake`: settings for every C and C++ library, read through `.cargo/config.toml`.

## Rules for this repo

- **The name is Geotiffy, with a capital G,** wherever people read it as a name: window, menus, messages, installer, shortcuts, documents.
  Code keeps its own conventions, which is `geotiffy`: the command and its `--version`, packages, files, folders, identifiers, project files.
- **One engine.** Raster logic lives in the core library. The app, CLI and SDK call it and hold no raster logic of
  their own, so a feature in one is reachable from the others.
- **One file to run.** A dependency that makes the user install something, or ship a file beside the program, needs
  the user's agreement first.
- **Never load a whole raster by default.** Files can be larger than memory: read by window or tile, and use
  overviews for display.
- **Never damage the source file.** Edits are written to a new file, checked, then swapped in. An interrupted or
  failed write leaves the original as it was.
- **Wait for threads in a way a forked process can use.** Join them (`join_all` in `compute.rs`), or wait on a `Condvar` made for the
  wait. Never let the end of `thread::scope` or a channel wait: on macOS they park on a semaphore that each thread makes once, and a process
  forked by Python is stopped by the system when it waits on its copy.
- **Rasters are untrusted input.** Bound sizes and allocations taken from headers; a malformed file is an error
  message, never a crash.
- **Test data is synthetic and generated by the tests.** This repo is public: never commit a real raster, since its
  georeferencing and metadata identify real places. Local samples go in `data/` (ignored). One exception, allowed by
  the user: files from the Aukerman drone dataset, which is already public under CC0
  (`crates/core/tests/data/README.md`). Commit small pieces, not the full files.
- **Check results against a reference:** compare raster and CRS output with GDAL and PROJ, with the tolerance
  written in the test.

## What a push publishes

The repo is public, so a push publishes the code and its whole history. An ordinary push starts no workflow.

- A tag `v*` starts `.github/workflows/release.yml`: it builds, tests and packages, installs the Windows installer on a throwaway machine
  (`installer/test-installer.ps1`), and makes a draft release. The tag has to be that of the version in `Cargo.toml`.
- Started by hand (`gh workflow run release.yml --ref <branch>`), it does the same without the draft: do so after a change to what it runs.
  `gh workflow run pypi.yml --ref <branch> -f run=<number>` then uploads the packages of that run to TestPyPI, which needs the user's yes.
- The macOS job signs and notarizes with the secrets `MACOS_CERTIFICATE` (the Developer ID as a .p12, in base64), `MACOS_CERTIFICATE_PASSWORD`,
  `MACOS_NOTARY_KEY` (a key of App Store Connect), `MACOS_NOTARY_KEY_ID` and `MACOS_NOTARY_ISSUER`, which the user keeps. Without GitHub's Macs,
  the skill `macos-release-by-hand` makes those files on a Mac.
- Publishing the draft, which only the user does, starts `pypi.yml`: it uploads the Python packages to PyPI, where a version can never be replaced.
