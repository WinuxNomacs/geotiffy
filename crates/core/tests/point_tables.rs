//! Points from tables of text: CSV and TXT files.

use std::fs;
use std::ops::ControlFlow;

use geotiffy_core::{
    DecimalMark, Entry, Error, Features, Holds, PointTable, Separator, ShapeKind, TableColumn,
    TableGuess, TableLayout,
};

fn table(name: &str, bytes: &[u8]) -> (tempfile::TempDir, PointTable) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(name);
    fs::write(&path, bytes).unwrap();
    let table = PointTable::read(&path).unwrap();
    (folder, table)
}

fn guess(text: &str) -> TableGuess {
    table("points.csv", text.as_bytes()).1.guess(None, None)
}

/// As the table is guessed to be.
fn read(name: &str, bytes: &[u8]) -> Result<Features, Error> {
    let (_folder, table) = table(name, bytes);
    let layout = table.guess(None, None).layout().expect("the header says");
    table.features(&layout, &mut |_| ControlFlow::Continue(()))
}

fn places(features: &Features) -> Vec<(f64, f64)> {
    let shapes = (0..features.len()).flat_map(|feature| features.shapes(feature));
    shapes
        .flat_map(|shape| {
            assert_eq!(shape.kind, ShapeKind::Points);
            shape.rings().flat_map(|(corners, _)| corners.to_vec())
        })
        .collect()
}

fn texts(features: &Features, column: usize) -> Vec<Option<String>> {
    (0..features.len())
        .map(|feature| match features.entry(feature, column) {
            Some(Entry::Text(text)) => Some(text.to_owned()),
            None => None,
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn a_table_with_a_header_becomes_points_with_heights_and_columns() {
    let text = "name,Easting,Northing,Elevation,trees,share,note\n\
                P1,500010.5,4980020.25,120.5,3,0.5,old oak\n\
                007,500020,4980030,,4,1,\n\
                P3,500030,4980040,121,,,\"by the road, north\"\n";
    let features = read("points.csv", text.as_bytes()).unwrap();
    let info = features.info();
    assert_eq!((info.format, info.features, info.points), ("CSV", 3, 3));
    assert_eq!((info.lines, info.polygons, info.corners), (0, 0, 3));
    assert_eq!((info.left_out, info.first_left_out), (0, None));
    assert_eq!(info.crs, None);
    assert_eq!(info.heights, Some((120.5, 121.0)));
    let extent = info.extent.unwrap();
    assert_eq!((extent.west, extent.north), (500010.5, 4980040.0));
    assert_eq!(
        places(&features),
        [
            (500010.5, 4980020.25),
            (500020.0, 4980030.0),
            (500030.0, 4980040.0)
        ]
    );
    // The columns of the place are no columns of the points. A name with a zero in front stays a text.
    let columns: Vec<_> = (info.columns.iter())
        .map(|it| (it.name.as_str(), it.holds))
        .collect();
    assert_eq!(
        columns,
        [
            ("name", Holds::Text),
            ("trees", Holds::Whole),
            ("share", Holds::Number),
            ("note", Holds::Text)
        ]
    );
    assert_eq!(
        texts(&features, 0),
        ["P1", "007", "P3"].map(|it| Some(it.to_owned()))
    );
    assert_eq!(features.entry(0, 1), Some(Entry::Whole(3)));
    assert_eq!(features.entry(2, 1), None);
    assert_eq!(features.entry(1, 2), Some(Entry::Number(1.0)));
    assert_eq!(
        texts(&features, 3),
        [
            Some("old oak".to_owned()),
            None,
            Some("by the road, north".to_owned())
        ]
    );
    // A point without a height has none, beside those that have one.
    assert_eq!(features.heights(0), Some((120.5, 120.5)));
    assert_eq!(features.heights(1), None);
}

#[test]
fn the_separator_and_the_decimal_mark_are_guessed_from_the_rows() {
    let semicolons = guess("nr;x;y;z\n1;500010,5;4980020,25;120,5\n2;500020;4980030;121\n");
    assert_eq!(
        (
            semicolons.separator,
            semicolons.decimal,
            semicolons.has_header
        ),
        (Separator::Semicolon, DecimalMark::Comma, true)
    );
    assert_eq!(
        (semicolons.east, semicolons.north, semicolons.height),
        (Some(1), Some(2), Some(3))
    );
    assert_eq!(semicolons.numbers, [0, 1, 2, 3]);

    let commas = guess("lat,lon,what\n44.5,3.25,\"a, b\"\n44.6,3.35,c\n");
    assert_eq!(
        (commas.separator, commas.decimal),
        (Separator::Comma, DecimalMark::Point)
    );
    assert_eq!(
        (commas.east, commas.north, commas.height),
        (Some(1), Some(0), None)
    );

    let tabs = guess("X\tY\tname\n1.5\t2.5\told oak\n3.5\t4.5\tyoung oak\n");
    assert_eq!(
        (tabs.separator, tabs.decimal),
        (Separator::Tab, DecimalMark::Point)
    );
    assert_eq!(tabs.names, ["X", "Y", "name"]);

    let spaces = guess("1  500010,5  4980020,25\n2  500020,5  4980030,25\n");
    assert_eq!(
        (spaces.separator, spaces.decimal),
        (Separator::Spaces, DecimalMark::Comma)
    );
    // Semicolons with points for the decimals.
    let mixed = guess("x;y\n1.5;2.5\n");
    assert_eq!(
        (mixed.separator, mixed.decimal),
        (Separator::Semicolon, DecimalMark::Point)
    );
    // What somebody knows is not guessed.
    let (_folder, table) = table("points.txt", b"1,5;2,5\n3,5;4,5\n");
    let given = table.guess(Some(Separator::Comma), None);
    assert_eq!((given.separator, given.names.len()), (Separator::Comma, 3));
}

#[test]
fn a_table_without_a_header_does_not_say_where_its_places_are() {
    let found = guess("1,4980020.25,500010.5,120.5,oak\n2,4980030,500020,121,ash\n");
    assert!(!found.has_header);
    assert_eq!((found.east, found.north, found.height), (None, None, None));
    assert_eq!(found.layout(), None);
    assert_eq!(found.names[..2], ["column 1", "column 2"]);
    assert_eq!(found.numbers, [0, 1, 2, 3]);
    // Nor does a header that names two columns alike, or none.
    let twice = guess("x,y,X\n1,2,3\n");
    assert_eq!((twice.east, twice.north), (None, Some(1)));
    assert_eq!(guess("a,b\n1,2\n").layout(), None);

    // Columns are named by the header, or counted from 1.
    let named = guess("Nr,East,North\n1,2,3\n");
    assert_eq!(named.column("north"), Some(2));
    assert_eq!(named.column(" 1 "), Some(0));
    assert_eq!(named.column("4"), None);
    assert_eq!(named.column("0"), None);
    assert_eq!(found.column("3"), Some(2));
    assert_eq!(found.column("column 3"), None);

    // Given by somebody, it is read.
    let (_folder, table) = table("points.csv", b"1,4980020.25,500010.5,120.5,oak\n");
    let layout = TableLayout {
        separator: Separator::Comma,
        decimal: DecimalMark::Point,
        has_header: false,
        east: 2,
        north: 1,
        height: Some(3),
    };
    let features = table
        .features(&layout, &mut |_| ControlFlow::Continue(()))
        .unwrap();
    assert_eq!(places(&features), [(500010.5, 4980020.25)]);
    let names: Vec<_> = features
        .info()
        .columns
        .iter()
        .map(|it| it.name.as_str())
        .collect();
    assert_eq!(names, ["column 1", "column 5"]);
}

#[test]
fn rows_that_are_no_points_are_left_out_and_counted() {
    let text = "x,y,name\n\
                1,2,a\n\
                east,north,b\n\
                \n\
                3\n\
                5,,c\n\
                7,8,d\n\
                1e300,1,far\n";
    let features = read("points.csv", text.as_bytes()).unwrap();
    assert_eq!(places(&features), [(1.0, 2.0), (7.0, 8.0)]);
    assert_eq!(
        texts(&features, 0),
        ["a", "d"].map(|it| Some(it.to_owned()))
    );
    // The first is in the third line of the file.
    let info = features.info();
    assert_eq!((info.left_out, info.first_left_out), (4, Some(3)));
    assert_eq!(info.features, 2);
}

#[test]
fn a_table_that_holds_no_points_is_an_error_that_says_so() {
    let message = |name: &str, bytes: &[u8]| read(name, bytes).unwrap_err().to_string();
    let none = message("points.csv", b"x,y\na,b\nc,d\n");
    assert!(
        none.contains("points.csv") && none.contains("none of its 2 rows"),
        "{none}"
    );
    assert!(none.contains("row 2"), "{none}");
    let header = message("points.csv", b"x,y\n");
    assert!(header.contains("a header and no rows"), "{header}");

    let (_folder, empty) = table("points.csv", b"");
    let layout = TableLayout {
        separator: Separator::Comma,
        decimal: DecimalMark::Point,
        has_header: false,
        east: 0,
        north: 1,
        height: None,
    };
    let nothing = |_: f64| ControlFlow::Continue(());
    let error = empty
        .features(&layout, &mut { nothing })
        .unwrap_err()
        .to_string();
    assert!(error.contains("it holds nothing"), "{error}");
    assert_eq!(empty.guess(None, None).layout(), None);

    // A column cannot be two things.
    let (_folder, table) = table("points.csv", b"1,2\n");
    let twice = TableLayout {
        north: 0,
        ..layout.clone()
    };
    let error = table
        .features(&twice, &mut { nothing })
        .unwrap_err()
        .to_string();
    assert!(error.contains("only one of"), "{error}");
    // A column that no row has leaves every row out.
    let beyond = TableLayout { north: 7, ..layout };
    let error = table
        .features(&beyond, &mut { nothing })
        .unwrap_err()
        .to_string();
    assert!(error.contains("none of its 1 rows"), "{error}");

    let folder = tempfile::tempdir().unwrap();
    let error = PointTable::read(folder.path()).unwrap_err().to_string();
    assert!(error.contains("not a file"), "{error}");
    fs::write(folder.path().join("picture.csv"), b"x,y\n1,\x002\n").unwrap();
    let error = PointTable::read(folder.path().join("picture.csv"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("not a table of text"), "{error}");
}

#[test]
fn text_from_a_spreadsheet_is_read_whatever_its_letters_are_written_in() {
    let expected = [Some("ch\u{ea}ne \u{20ac}".to_owned())];
    // UTF-8 with the mark that Excel puts in front, and Windows line ends.
    let marked = "\u{feff}x;y;name\r\n1,5;2,5;ch\u{ea}ne \u{20ac}\r\n";
    let features = read("points.csv", marked.as_bytes()).unwrap();
    assert_eq!(places(&features), [(1.5, 2.5)]);
    assert_eq!(texts(&features, 0), expected);
    assert_eq!(features.info().columns[0].name, "name");
    // Windows-1252.
    let old = b"x;y;name\r\n1,5;2,5;ch\xeane \x80\r\n";
    assert_eq!(texts(&read("points.csv", old).unwrap(), 0), expected);
    // UTF-16, as "Unicode text".
    let mut wide = vec![0xFF, 0xFE];
    wide.extend(
        "x\ty\tname\r\n1,5\t2,5\tch\u{ea}ne \u{20ac}\r\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes),
    );
    let features = read("points.txt", &wide).unwrap();
    assert_eq!(places(&features), [(1.5, 2.5)]);
    assert_eq!(texts(&features, 0), expected);
}

#[test]
fn reading_a_table_can_be_stopped_and_files_are_known_by_their_names() {
    let mut text = String::from("x,y\n");
    for row in 0..20_000 {
        text.push_str(&format!("{row},{row}\n"));
    }
    let (_folder, table) = table("points.csv", text.as_bytes());
    let layout = table.guess(None, None).layout().unwrap();
    let mut calls = 0;
    let stopped = table.features(&layout, &mut |_| {
        calls += 1;
        match calls > 3 {
            true => ControlFlow::Break(()),
            false => ControlFlow::Continue(()),
        }
    });
    assert!(stopped.unwrap_err().is_cancelled());
    let all = table
        .features(&layout, &mut |_| ControlFlow::Continue(()))
        .unwrap();
    assert_eq!(all.len(), 20_000);

    for (name, is_one) in [
        ("a.csv", true),
        ("a.TXT", true),
        ("a.geojson", false),
        ("csv", false),
    ] {
        assert_eq!(PointTable::is_named_so(name.as_ref()), is_one, "{name}");
    }
    // The first rows, for somebody to look at.
    assert_eq!(table.rows(Separator::Comma, 2), [["x", "y"], ["0", "0"]]);
}

#[test]
fn a_reading_is_kept_by_the_names_of_the_header_and_found_again() {
    let (_folder, first) = table("points.csv", b"nr,East,North,z,note\n1,10,20,5,a\n");
    let named = |name: &str| TableColumn::Named(name.to_owned());
    let how = "columns";
    // Somebody names the columns: by the header, whatever the case of its letters, or counted from 1.
    let columns = [named("east"), TableColumn::Numbered(3), named("Z")];
    let layout = first.layout_with(None, None, None, &columns, how).unwrap();
    assert_eq!((layout.east, layout.north, layout.height), (1, 2, Some(3)));
    assert!(layout.has_header && layout.separator == Separator::Comma);
    let error = |columns: &[TableColumn]| {
        let error = first
            .layout_with(None, None, None, columns, how)
            .unwrap_err();
        error.to_string()
    };
    let no_such = error(&[named("east"), named("up")]);
    assert!(
        no_such.ends_with("it has no column up. It has: nr, East, North, z, note"),
        "{no_such}"
    );
    assert!(no_such.contains("points.csv"), "{no_such}");
    assert!(error(&[named("east"), TableColumn::Numbered(6)]).contains("it has no column 6"));
    assert!(error(&[TableColumn::Numbered(0), named("north")]).contains("it has no column 0"));
    assert!(error(&[named("east")]).contains("two or three columns hold a place"));
    assert!(
        error(&[columns.as_slice(), &columns[..1]].concat())
            .contains("two or three columns hold a place")
    );
    // Without them the header has to say, and the message tells how to name them.
    let (_folder, bare) = table("bare.csv", b"1,10,20\n2,30,40\n");
    let unsaid = bare
        .layout_with(None, None, None, &[], "--columns EAST,NORTH")
        .unwrap_err()
        .to_string();
    assert!(
        unsaid.contains("it has no header to say which columns"),
        "{unsaid}"
    );
    assert!(
        unsaid.contains("Name them with --columns EAST,NORTH"),
        "{unsaid}"
    );
    assert!(
        unsaid.ends_with("It has: column 1, column 2, column 3"),
        "{unsaid}"
    );
    let (_folder, unnamed) = table("unnamed.csv", b"a,b\n1,2\n");
    let unsaid = unnamed
        .layout_with(None, None, None, &[], how)
        .unwrap_err()
        .to_string();
    assert!(
        unsaid.contains("its header does not say which columns"),
        "{unsaid}"
    );
    // Somebody who knows that the first row is no header is believed: it is a row then, and here no point.
    let numbered = [TableColumn::Numbered(1), TableColumn::Numbered(2)];
    let layout = unnamed
        .layout_with(None, None, Some(false), &numbered, how)
        .unwrap();
    assert!(!layout.has_header);
    let features = unnamed
        .features(&layout, &mut |_| ControlFlow::Continue(()))
        .unwrap();
    assert_eq!(
        (features.len(), features.info().first_left_out),
        (1, Some(1))
    );
    assert!(
        bare.layout_with(None, None, Some(true), &numbered, how)
            .unwrap()
            .has_header
    );

    // Kept by name where the header has one that no other column has, and by number otherwise.
    let kept = first.reading(&layout_of(&first));
    assert_eq!(
        (&kept.east, &kept.north, &kept.height),
        (&named("East"), &named("North"), &Some(named("z")))
    );
    assert_eq!(
        bare.reading(&bare.layout_with(None, None, None, &numbered, how).unwrap())
            .east,
        TableColumn::Numbered(1)
    );
    let (_folder, twice) = table("twice.csv", b"x,X,y\n1,2,3\n");
    let columns = [TableColumn::Numbered(2), named("y")];
    let reading = twice.reading(&twice.layout_with(None, None, None, &columns, how).unwrap());
    assert_eq!(
        (&reading.east, &reading.north),
        (&TableColumn::Numbered(2), &named("y"))
    );

    // The table gets a column in front and another order: the names still find the places, and the numbers do not move.
    let (_folder, later) = table("points.csv", b"id,nr,z,North,East\n7,1,5,20,10\n");
    let layout = later.layout(&kept).unwrap();
    assert_eq!((layout.east, layout.north, layout.height), (4, 3, Some(2)));
    let (folder, gone) = table("points.csv", b"nr,East,z\n1,10,5\n");
    let missing = gone.layout(&kept).unwrap_err().to_string();
    assert!(
        missing.ends_with("it has no column North. It has: nr, East, z"),
        "{missing}"
    );
    let go_on = &mut |_| ControlFlow::Continue(());
    let missing = PointTable::open(folder.path().join("points.csv"), Some(&kept), go_on)
        .unwrap_err()
        .to_string();
    assert!(missing.contains("it has no column North"), "{missing}");

    // A file is opened as it was read before, or as it seems to be; only a table is read as one.
    let path = later.path().to_owned();
    assert_eq!(
        places(&Features::open_as(&path, None, Some(&kept), go_on).unwrap()),
        [(10.0, 20.0)]
    );
    assert_eq!(
        places(&Features::open_as(&path, None, None, go_on).unwrap()),
        [(10.0, 20.0)]
    );
    let unsaid = Features::open_as(bare.path(), None, None, go_on)
        .unwrap_err()
        .to_string();
    assert!(
        unsaid.contains("nothing in it says which columns"),
        "{unsaid}"
    );
    let other = folder.path().join("points.geojson");
    fs::write(&other, r#"{"type": "FeatureCollection", "features": []}"#).unwrap();
    assert_eq!(
        Features::open_as(&other, None, None, go_on).unwrap().len(),
        0
    );
    let refused = Features::open_as(&other, None, Some(&kept), go_on)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("only a table of text"), "{refused}");
    assert!(Features::is_vector_file(&path) && Features::is_vector_file(&other));
    assert!(!Features::is_vector_file("a.tif".as_ref()) && !Features::is_named_so(&path));
    for separator in Separator::ALL {
        assert_eq!(Separator::of_word(separator.word()), Some(separator));
    }
    for decimal in DecimalMark::ALL {
        assert_eq!(DecimalMark::of_word(decimal.word()), Some(decimal));
    }
    assert_eq!(
        (Separator::of_word("dots"), DecimalMark::of_word("")),
        (None, None)
    );
}

#[test]
fn the_first_rows_show_where_the_points_fall_before_all_are_read() {
    let mut text = String::from("x,y\n1,2\nno,3\n4,5\n");
    let (_folder, small) = table("small.csv", text.as_bytes());
    let sample = small.sample(&layout_of(&small));
    assert_eq!((sample.rows, sample.is_whole), (3, true));
    assert_eq!(sample.places, [(1.0, 2.0), (4.0, 5.0)]);
    // The other way round they fall elsewhere, and a header that is taken for a row is no point.
    let turned = TableLayout {
        east: 1,
        north: 0,
        has_header: false,
        ..layout_of(&small)
    };
    let sample = small.sample(&turned);
    assert_eq!(
        (sample.rows, sample.places.as_slice()),
        (4, [(2.0, 1.0), (5.0, 4.0)].as_slice())
    );
    // A number too large to be drawn is no place, as when all rows are read.
    let (_folder, far) = table("far.csv", b"x,y\n1e300,2\n3,4\n");
    let sample = far.sample(&layout_of(&far));
    assert_eq!(
        (sample.rows, sample.places.as_slice()),
        (2, [(3.0, 4.0)].as_slice())
    );
    for row in 0..500 {
        text.push_str(&format!("{row},{row}\n"));
    }
    let (_folder, large) = table("large.csv", text.as_bytes());
    let sample = large.sample(&layout_of(&large));
    assert_eq!(
        (sample.rows, sample.places.len(), sample.is_whole),
        (200, 199, false)
    );
}

fn layout_of(table: &PointTable) -> TableLayout {
    table.guess(None, None).layout().unwrap()
}
