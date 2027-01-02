//! The report of findings and their table of text: what they say, what goes on each printed page, and that photos leave
//! their hidden place behind.

use std::fs;
use std::path::PathBuf;

use geotiffy_core::{
    Block, Crs, Finding, FindingState, Findings, FindingsReport, LimitIs, MeasuredBy, PerPage,
    Raster, SurveyFacts, photo_facts,
};
use tempfile::TempDir;

fn folder() -> (TempDir, impl Fn(&str) -> PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_owned();
    (folder, move |name: &str| path.join(name))
}

/// Three findings on the hills of the test files, which begin at 500 000 m east and 4 983 000 m north in UTM zone 31.
fn three() -> Findings {
    let mut findings = Findings::new(Some(Crs::from_epsg(32631).unwrap()));
    let at = |title: &str, east: f64, north: f64| Finding {
        place: (500_000.0 + east, 4_983_000.0 - north),
        title: title.to_owned(),
        found: "2026-08-26".into(),
        ..Finding::default()
    };
    findings
        .add(Finding {
            level: Some("Safety hazard".into()),
            to_do: "Grind the joint".into(),
            who: "The owner".into(),
            measured: Some(3.5),
            unit: "in".into(),
            measured_by: MeasuredBy::Site,
            limit: Some(2.0),
            limit_is: LimitIs::AtMost,
            limit_from: "The client's own rule".into(),
            note: "Seen after rain.\nSecond line.".into(),
            ..at("Step at the <gate>", 100.0, 100.0)
        })
        .unwrap();
    findings
        .add(Finding {
            level: Some("Watch".into()),
            state: FindingState::Fixed,
            ..at("Crack", 400.0, 300.0)
        })
        .unwrap();
    findings
        .add(at("=SUM(A1), a \"pond\"", 250.0, 200.0))
        .unwrap();
    findings
}

fn tables(blocks: &[Block]) -> Vec<&geotiffy_core::ReportTable> {
    let tables = blocks.iter().filter_map(|block| match block {
        Block::Table(table) => Some(table),
        _ => None,
    });
    tables.collect()
}

/// How many findings each printed page holds, in their order. The pages of the summary are not among them.
fn pages(blocks: &[Block]) -> Vec<usize> {
    let mut pages = Vec::new();
    for block in blocks {
        match block {
            Block::NewPage => pages.push(0),
            Block::Together(_) => *pages.last_mut().expect("a finding before any new page") += 1,
            _ => {}
        }
    }
    pages
}

#[test]
fn the_report_counts_the_findings_by_level_and_lists_each_with_what_is_known() {
    let mut findings = three();
    findings
        .set_survey(SurveyFacts {
            surveyed: "2026-08-25".into(),
            equipment: "A drone".into(),
            conditions: String::new(),
        })
        .unwrap();
    let report = findings
        .report(&FindingsReport {
            title: " The site ",
            ..FindingsReport::default()
        })
        .unwrap();
    assert_eq!(report.title, "The site");
    let Block::Text(first) = &report.blocks[0] else {
        panic!("{:?}", report.blocks[0]);
    };
    assert!(
        first.starts_with("3 findings: 2 open, 1 fixed, 0 checked again. Made with Geotiffy "),
        "{first}"
    );
    let tables = tables(&report.blocks);
    // What is known of the survey, without what is not.
    assert_eq!(
        tables[0].rows,
        [["Surveyed on", "2026-08-25"], ["Equipment", "A drone"]]
    );
    // The most serious level first, every level of the file, and those without one only when there are any.
    assert_eq!(
        tables[1].titles,
        ["How serious", "Open", "Fixed", "Checked again", "All"]
    );
    assert_eq!(
        tables[1].rows,
        [
            ["Safety hazard", "1", "0", "0", "1"],
            ["Urgent", "0", "0", "0", "0"],
            ["Repair", "0", "0", "0", "0"],
            ["Watch", "0", "1", "0", "1"],
            ["Not said", "1", "0", "0", "1"],
            ["All", "2", "1", "0", "3"],
        ]
    );
    assert_eq!(
        tables[2].rows[0],
        [
            "1",
            "Step at the <gate>",
            "Safety hazard",
            "Open",
            "Grind the joint",
            "The owner",
            "3.5 in, on site; at most 2 in: fails"
        ]
    );
    assert_eq!(tables[2].rows.len(), 3);

    // Each finding by itself, with only what it says.
    let together: Vec<&Vec<Block>> = (report.blocks.iter())
        .filter_map(|block| match block {
            Block::Together(blocks) => Some(blocks),
            _ => None,
        })
        .collect();
    assert_eq!(together.len(), 3);
    assert_eq!(
        together[0][0],
        Block::Subheading("1. Step at the <gate>".into())
    );
    let Block::Table(facts) = &together[0][1] else {
        panic!("{:?}", together[0][1]);
    };
    let names: Vec<&str> = facts.rows.iter().map(|row| row[0].as_str()).collect();
    assert_eq!(
        names,
        [
            "How serious",
            "State",
            "What to do",
            "Who does it",
            "Measured",
            "Limit from",
            "Found on"
        ]
    );
    assert_eq!(
        together[0][2],
        Block::Text("Seen after rain.\nSecond line.".into())
    );
    let Block::Table(facts) = &together[1][1] else {
        panic!("{:?}", together[1][1]);
    };
    assert_eq!(
        facts.rows,
        [
            ["How serious", "Watch"],
            ["State", "Fixed"],
            ["Found on", "2026-08-26"]
        ]
    );

    // What was typed is text in the file, never markup.
    let html = report.html().unwrap();
    assert!(
        html.contains("<h3>1. Step at the &lt;gate&gt;</h3>"),
        "{html}"
    );
    assert!(!html.contains("<gate>"));

    // Without findings it says so, and has no map and no pages.
    let none = Findings::new(None)
        .report(&FindingsReport::default())
        .unwrap();
    assert_eq!(none.title, "Findings");
    let [Block::Text(only)] = &none.blocks[..] else {
        panic!("{:?}", none.blocks);
    };
    assert!(
        only.starts_with("There are no findings. Made with"),
        "{only}"
    );
}

#[test]
fn what_is_on_each_printed_page_is_as_asked_and_a_finding_can_begin_one() {
    let mut findings = three();
    for number in 4..=5 {
        let mut more = findings.all()[1].clone();
        more.title = format!("Finding {number}");
        findings.add(more).unwrap();
    }
    let pages_with = |findings: &Findings, per_page: PerPage| {
        let asked = FindingsReport {
            per_page,
            ..FindingsReport::default()
        };
        pages(&findings.report(&asked).unwrap().blocks)
    };
    // The findings begin after the pages of the summary, whatever is asked.
    assert_eq!(pages_with(&findings, PerPage::AsFit), [5]);
    assert_eq!(pages_with(&findings, PerPage::One), [1, 1, 1, 1, 1]);
    assert_eq!(pages_with(&findings, PerPage::Two), [2, 2, 1]);

    // The fourth begins a page: those before it end theirs early.
    let mut fourth = findings.all()[3].clone();
    fourth.new_page = true;
    findings.change(3, fourth).unwrap();
    assert_eq!(pages_with(&findings, PerPage::AsFit), [3, 2]);
    assert_eq!(pages_with(&findings, PerPage::Two), [2, 1, 2]);
    assert_eq!(pages_with(&findings, PerPage::One), [1, 1, 1, 1, 1]);

    let html = (findings.report(&FindingsReport::default()).unwrap())
        .html()
        .unwrap();
    // The finding begins the page itself, so that one longer than a page leaves none empty before it.
    assert_eq!(
        html.matches("<section class=\"together new-page\">")
            .count(),
        2
    );
    assert_eq!(html.matches("<section class=\"together\">").count(), 3);
    assert!(!html.contains("<div class=\"new-page\">"));
    assert!(html.contains(".new-page { break-before: page;"));
    assert!(html.contains("section.together { break-inside: avoid; }"));

    for (name, per_page) in [
        ("fit", PerPage::AsFit),
        ("1", PerPage::One),
        ("2", PerPage::Two),
    ] {
        assert_eq!(PerPage::named(name), Some(per_page));
        assert_eq!(per_page.name(), name);
    }
    assert_eq!(PerPage::named("3"), None);
}

#[test]
fn the_map_has_each_finding_at_its_place_over_what_lies_under_them() {
    let (_folder, at) = folder();
    let findings = three();
    let map = |under: Option<&Raster>| {
        let asked = FindingsReport {
            under,
            ..FindingsReport::default()
        };
        let report = findings.report(&asked).unwrap();
        let figure = report.blocks.into_iter().find_map(|block| match block {
            Block::Figure(figure) => Some(figure),
            _ => None,
        });
        figure.expect("a map")
    };
    // By themselves they span 300 m by 200 m, with a margin of 8 % of that around them.
    let alone = map(None);
    assert_eq!((alone.picture.width, alone.picture.height), (1000, 667));
    for (dot, expected) in alone
        .dots
        .iter()
        .zip([(69.0, 46.0), (931.0, 621.0), (500.0, 333.5)])
    {
        let away = (dot.place.0 - expected.0).hypot(dot.place.1 - expected.1);
        assert!(away < 0.6, "{:?} {expected:?}", dot.place);
    }
    let labels: Vec<&str> = alone.labels.iter().map(|it| it.0.as_str()).collect();
    assert_eq!(labels, ["1", "2", "3"]);
    assert_eq!(alone.labels[1].1, alone.dots[1].place);
    // The most serious is red, what is fixed grey, and one without a level blue.
    assert_eq!(alone.dots[0].colour, [190, 30, 40]);
    assert_eq!(alone.dots[1].colour, [110, 110, 110]);
    assert_eq!(alone.dots[2].colour, [70, 100, 150]);
    assert!(alone.picture.rgba.iter().all(|it| *it == 255));

    // Over the hills, all of which the map shows: the first finding is 100 m from their corner.
    test_files::write_hills(
        &at("hills.tif"),
        32631,
        (500_000.0, 4_983_000.0),
        (10.0, -10.0),
    );
    let hills = Raster::open(at("hills.tif")).unwrap();
    let (wide, high) = (
        hills.info().width as f64 * 10.0,
        hills.info().height as f64 * 10.0,
    );
    let over = map(Some(&hills));
    let scale = over.picture.width as f64 / (wide * 1.16);
    let expected = ((wide * 0.08 + 100.0) * scale, (high * 0.08 + 100.0) * scale);
    let first = over.dots[0].place;
    assert!(
        (first.0 - expected.0).abs() < 1.0 && (first.1 - expected.1).abs() < 1.0,
        "{first:?} {expected:?}"
    );
    // Hills in the middle, and white in the margin.
    let pixel = |x: usize, y: usize| {
        let index = (y * over.picture.width + x) * 4;
        over.picture.rgba[index..index + 4].to_vec()
    };
    assert_eq!(pixel(2, 2), [255, 255, 255, 255]);
    let middle = pixel(over.picture.width / 2, over.picture.height / 2);
    assert!(
        middle[..3] != [255, 255, 255] && middle[3] == 255,
        "{middle:?}"
    );
}

#[test]
fn a_photo_in_the_report_is_only_its_pixels_and_one_that_is_gone_is_said() {
    let (_folder, at) = folder();
    let exif = [
        ("EXIF_GPSLatitude", "(10) (30) (0)"),
        ("EXIF_GPSLatitudeRef", "N"),
        ("EXIF_GPSLongitude", "(20) (15) (0)"),
        ("EXIF_GPSLongitudeRef", "E"),
        ("EXIF_DateTimeOriginal", "2026:08:26 10:11:12"),
        ("EXIF_Make", "Maker"),
        ("EXIF_Orientation", "6"),
    ];
    test_files::write_photo(&at("crack.jpg"), (64, 48), &exif, None);
    assert!(photo_facts(&at("crack.jpg")).unwrap().place.is_some());
    let mut findings = three();
    findings
        .add_photo(1, &at("site.gpkg"), &at("crack.jpg"))
        .unwrap();
    findings
        .add_photo(1, &at("site.gpkg"), &at("crack.jpg"))
        .unwrap();
    let mut second = findings.all()[1].clone();
    second.photos.push("gone.jpg".into());
    findings.change(1, second).unwrap();

    let file = at("site.gpkg");
    let report = findings
        .report(&FindingsReport {
            file: Some(&file),
            ..FindingsReport::default()
        })
        .unwrap();
    let mut together = report.blocks.iter().filter_map(|block| match block {
        Block::Together(blocks) => Some(blocks),
        _ => None,
    });
    let of_second = together.nth(1).unwrap();
    let [.., Block::Photo(photo), Block::Text(gone)] = &of_second[..] else {
        panic!("{of_second:?}");
    };
    assert_eq!(
        gone,
        "The photo gone.jpg is not shown: it is not in the folder of photos any more."
    );
    // Upright, as its orientation says, with the day it was taken, and not a word of where.
    assert_eq!((photo.width, photo.height), (48, 64));
    assert_eq!(photo.caption, "crack.jpg, taken 2026-08-26 10:11:12");
    assert_eq!(photo.tallest, 70);
    fs::write(at("from-report.jpg"), &photo.jpeg).unwrap();
    let facts = photo_facts(&at("from-report.jpg")).unwrap();
    assert_eq!(
        (facts.place, facts.camera.as_str(), facts.taken.as_str()),
        (None, "", "")
    );
    assert!(!photo.jpeg.windows(4).any(|it| it == b"Exif"));
    // The copy beside the findings still says all of it.
    let copy = geotiffy_core::photo_folder(&file).join("crack.jpg");
    assert!(photo_facts(&copy).unwrap().place.is_some());

    let html = report.html().unwrap();
    assert!(
        html.contains("<figure class=\"photo tall-70\">"),
        "no photo"
    );
    assert!(html.contains("src=\"data:image/jpeg;base64,/9j/"));
    // Two findings on a page leave less room for each photo, and a page for each finding more for a single one.
    let two = findings
        .report(&FindingsReport {
            file: Some(&file),
            per_page: PerPage::Two,
            ..FindingsReport::default()
        })
        .unwrap();
    assert!(
        two.html()
            .unwrap()
            .contains("<figure class=\"photo tall-45\">")
    );
    // And have them beside what is known of the finding, so that each takes half a page and no more.
    let beside = two.blocks.iter().find_map(|block| match block {
        Block::Together(blocks) => match &blocks[..] {
            [Block::Subheading(_), Block::Beside(known, photos)] => {
                Some((known.len(), photos.len()))
            }
            _ => None,
        },
        _ => None,
    });
    assert_eq!(beside, Some((1, 2)));
    assert!(two.html().unwrap().contains("<div class=\"beside\">"));
    let mut single = findings.all()[1].clone();
    single.photos.pop();
    findings.change(1, single).unwrap();
    let larger = findings
        .report(&FindingsReport {
            file: Some(&file),
            per_page: PerPage::One,
            ..FindingsReport::default()
        })
        .unwrap();
    assert!(
        larger
            .html()
            .unwrap()
            .contains("<figure class=\"photo tall-110\">")
    );
    // Without the file the photos are only named.
    let named = findings.report(&FindingsReport::default()).unwrap();
    assert!(named.blocks.iter().any(|block| matches!(block,
        Block::Together(blocks) if blocks.contains(&Block::Text("Photo: crack.jpg".into())))));

    // The report is one file, which never replaces the findings.
    report.save(&at("report.html"), &[&file], false).unwrap();
    assert!(
        fs::read_to_string(at("report.html"))
            .unwrap()
            .starts_with("<!DOCTYPE html>")
    );
}

#[test]
fn the_table_of_text_has_a_row_for_each_finding_that_no_spreadsheet_runs() {
    let (_folder, at) = folder();
    let findings = three();
    let csv = findings.csv();
    let rows: Vec<&str> = csv.trim_start_matches('\u{feff}').split("\r\n").collect();
    assert!(csv.starts_with('\u{feff}'));
    assert_eq!(rows.len(), 5, "{csv}");
    assert_eq!(
        rows[0],
        "number,title,kind,level,state,to_do,who,measured,unit,measured_by,limit,limit_is,limit_from,passes,found,note,x,y,longitude,latitude,photos"
    );
    assert!(
        rows[1].starts_with(
            "1,Step at the <gate>,,Safety hazard,open,Grind the joint,The owner,3.5,in,site,2,at most,The client's own rule,no,2026-08-26,\"Seen after rain.\nSecond line.\",500100,4982900,3.00"
        ),
        "{}",
        rows[1]
    );
    // Nothing about a measurement where there is none.
    assert!(
        rows[2].starts_with("2,Crack,,Watch,fixed,,,,,,,,,,2026-08-26,,500400,4982700,"),
        "{}",
        rows[2]
    );
    // What looks like a formula is text.
    assert!(
        rows[3].starts_with("3,\"'=SUM(A1), a \"\"pond\"\"\","),
        "{}",
        rows[3]
    );
    // Degrees of WGS 84 beside the coordinates of the file: zone 31 has 3 degrees east in its middle.
    let cells: Vec<&str> = rows[2].split(',').collect();
    let (longitude, latitude): (f64, f64) =
        (cells[18].parse().unwrap(), cells[19].parse().unwrap());
    assert!(
        (longitude - 3.005).abs() < 0.001 && (latitude - 44.99).abs() < 0.02,
        "{longitude} {latitude}"
    );
    // To about a millimetre, and not with every decimal that the conversion gives.
    let decimals = |cell: &str| cell.split_once('.').map_or(0, |(_, after)| after.len());
    assert!(
        decimals(cells[18]) <= 8 && decimals(cells[19]) <= 8,
        "{}",
        rows[2]
    );
    // And none where the file does not say what its coordinates are.
    let mut plain = Findings::new(None);
    plain.add(findings.all()[1].clone()).unwrap();
    assert!(
        plain.csv().contains(",500400,4982700,,,\r\n"),
        "{}",
        plain.csv()
    );

    findings.save_csv(&at("findings.csv"), &[], false).unwrap();
    assert_eq!(fs::read_to_string(at("findings.csv")).unwrap(), csv);
    let error = findings
        .save_csv(&at("findings.txt"), &[], false)
        .unwrap_err();
    assert!(
        error.to_string().ends_with("its name must end in .csv"),
        "{error}"
    );
    let error = findings
        .save_csv(&at("findings.csv"), &[], false)
        .unwrap_err();
    assert!(error.to_string().contains("exists"), "{error}");
}

#[test]
fn a_report_of_thousands_of_findings_is_made_in_a_moment() {
    let mut findings = Findings::new(Some(Crs::from_epsg(32631).unwrap()));
    for number in 0..3000 {
        findings
            .add(Finding {
                place: (
                    500_000.0 + f64::from(number % 60),
                    4_983_000.0 - f64::from(number / 60),
                ),
                title: format!("Finding {number}"),
                ..Finding::default()
            })
            .unwrap();
    }
    let started = std::time::Instant::now();
    let report = findings.report(&FindingsReport::default()).unwrap();
    let html = report.html().unwrap();
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    assert_eq!(html.matches("<section class=\"together").count(), 3000);
    assert_eq!(findings.csv().matches("\r\n").count(), 3001);
}
