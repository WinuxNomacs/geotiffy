//! The installers and packages offer Geotiffy for each kind of file that it opens. These tests keep them in step with the
//! engine.

use std::collections::BTreeSet;

use geotiffy_core::{Features, PointTable, Raster};

const WINDOWS: &str = include_str!("../../../installer/geotiffy.wxs");
const MACOS: &str = include_str!("../../../installer/macos/Info.plist");
const DESKTOP: &str = include_str!("../../../installer/linux/geotiffy.desktop");
const LINUX: &str = include_str!("../../../installer/linux/geotiffy.xml");

/// They mostly belong to other programs (the user, 2026-12-31).
const LEFT_OUT: [&str; 3] = ["json", "txt", "img"];

/// What the desktops of Linux call the kinds that they know by themselves.
const KNOWN_ON_LINUX: [(&str, &str); 19] = [
    ("tif", "image/tiff"),
    ("tiff", "image/tiff"),
    ("kml", "application/vnd.google-earth.kml+xml"),
    ("kmz", "application/vnd.google-earth.kmz"),
    ("gpx", "application/gpx+xml"),
    ("dxf", "image/vnd.dxf"),
    ("jp2", "image/jp2"),
    ("jpx", "image/jpx"),
    ("j2k", "image/x-jp2-codestream"),
    ("j2c", "image/x-jp2-codestream"),
    ("jpc", "image/x-jp2-codestream"),
    ("jxl", "image/jxl"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("webp", "image/webp"),
    ("csv", "text/csv"),
    ("geojson", "application/geo+json"),
    ("geotiffy", "application/x-geotiffy"),
];

fn offered() -> BTreeSet<String> {
    let opened = Raster::endings()
        .chain(Features::endings())
        .chain(PointTable::endings());
    // Overviews are GeoTIFF files by another name.
    (opened.chain(["ovr", "geotiffy"]))
        .filter(|ending| !LEFT_OUT.contains(ending))
        .map(str::to_owned)
        .collect()
}

/// What stands between two pieces of text, each time that they come.
fn between<'a>(text: &'a str, from: &'a str, to: &'a str) -> impl Iterator<Item = &'a str> {
    (text.split(from).skip(1)).filter_map(move |rest| Some(rest.split_once(to)?.0))
}

#[test]
fn the_windows_installer_offers_geotiffy_for_every_kind_of_file_it_opens() {
    let open_with = between(WINDOWS, r"Software\Classes\.", r"\OpenWithProgids");
    assert_eq!(
        open_with.map(str::to_owned).collect::<BTreeSet<_>>(),
        offered()
    );
    let default_apps = between(WINDOWS, r#"Key="FileAssociations" Name="."#, "\"");
    assert_eq!(
        default_apps.map(str::to_owned).collect::<BTreeSet<_>>(),
        offered()
    );
    // Each kind says how it is opened.
    let named = between(WINDOWS, r#"\OpenWithProgids" Name=""#, "\"");
    for kind in named {
        let key = format!(r#"Key="Software\Classes\{kind}">"#);
        assert!(WINDOWS.contains(&key), "{kind}");
    }
}

#[test]
fn macos_is_told_of_every_kind_of_file_it_opens() {
    let mut told = BTreeSet::from(["tif", "tiff"].map(str::to_owned));
    assert!(MACOS.contains("<string>public.tiff</string>"));
    let lists = between(MACOS, "<key>CFBundleTypeExtensions</key>", "</array>").chain(between(
        MACOS,
        "<key>public.filename-extension</key>",
        "</array>",
    ));
    for list in lists {
        told.extend(between(list, "<string>", "</string>").map(str::to_owned));
    }
    assert_eq!(told, offered());
}

#[test]
fn desktops_of_linux_are_told_of_every_kind_of_file_it_opens() {
    let types = between(DESKTOP, "MimeType=", "\n").next().unwrap();
    let types: BTreeSet<&str> = types
        .trim()
        .split(';')
        .filter(|it| !it.is_empty())
        .collect();
    let mut told = BTreeSet::new();
    for kind in between(LINUX, "<mime-type ", "</mime-type>") {
        let name = between(kind, "type=\"", "\"").next().unwrap();
        assert!(types.contains(name), "{name}");
        told.extend(between(kind, "pattern=\"*.", "\"").map(str::to_owned));
    }
    for (ending, name) in KNOWN_ON_LINUX {
        assert!(types.contains(name), "{name}");
        told.insert(ending.to_owned());
    }
    assert_eq!(told, offered());
}
