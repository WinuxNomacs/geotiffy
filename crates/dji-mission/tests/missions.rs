//! Missions of made-up places, written by the tests.

use std::io::{Cursor, Write};

use dji_mission::{Error, HeightsFrom, Interval, Mission};
use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};

/// The bytes of a zip that holds these files, each packed with deflate or stored.
fn zip(files: &[(&str, &[u8])], packs: bool) -> Vec<u8> {
    let (mut all, mut directory) = (Vec::new(), Vec::new());
    for (name, bytes) in files {
        let packed = match packs {
            true => {
                let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
                encoder.write_all(bytes).unwrap();
                encoder.finish().unwrap()
            }
            false => bytes.to_vec(),
        };
        let mut crc = Crc::new();
        crc.update(bytes);
        let mut about = Vec::new();
        for value in [20_u16, 0, if packs { 8 } else { 0 }, 0, 0] {
            about.extend(value.to_le_bytes());
        }
        for value in [crc.sum(), packed.len() as u32, bytes.len() as u32] {
            about.extend(value.to_le_bytes());
        }
        about.extend((name.len() as u16).to_le_bytes());
        about.extend(0_u16.to_le_bytes());
        directory.extend(b"PK\x01\x02\x14\x00");
        directory.extend(&about);
        directory.extend([0; 10]);
        directory.extend((all.len() as u32).to_le_bytes());
        directory.extend(name.as_bytes());
        all.extend(b"PK\x03\x04");
        all.extend(&about);
        all.extend(name.as_bytes());
        all.extend(packed);
    }
    let at = all.len() as u32;
    all.extend(&directory);
    all.extend(b"PK\x05\x06\0\0\0\0");
    all.extend([(files.len() as u16).to_le_bytes(); 2].concat());
    all.extend((directory.len() as u32).to_le_bytes());
    all.extend(at.to_le_bytes());
    all.extend(0_u16.to_le_bytes());
    all
}

fn text(namespace: &str, inside: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<kml xmlns=\"http://www.opengis.net/kml/2.2\" \
         xmlns:wpml=\"{namespace}\"><Document>{inside}</Document></kml>"
    )
}

const PILOT: &str = "http://www.dji.com/wpmz/1.0.6";

fn waypoint(index: usize, place: &str, height: &str) -> String {
    format!(
        "<Placemark><Point><coordinates>\n {place}\n</coordinates></Point><wpml:index>{index}</wpml:index>\
         <wpml:executeHeight>{height}</wpml:executeHeight><wpml:waypointSpeed>5</wpml:waypointSpeed></Placemark>"
    )
}

fn route(number: usize, mode: &str, inside: &str) -> String {
    format!(
        "<Folder><wpml:templateId>0</wpml:templateId><wpml:executeHeightMode>{mode}</wpml:executeHeightMode>\
         <wpml:waylineId>{number}</wpml:waylineId><wpml:distance>120.5</wpml:distance>\
         <wpml:duration>0</wpml:duration><wpml:autoFlightSpeed>4.5</wpml:autoFlightSpeed>{inside}</Folder>"
    )
}

fn read(routes: &str, plan: Option<&str>) -> Result<Mission, Error> {
    let mut files = vec![("wpmz/waylines.wpml", routes.as_bytes())];
    files.extend(plan.map(|plan| ("wpmz/template.kml", plan.as_bytes())));
    Mission::read(Cursor::new(zip(&files, true)))
}

/// What is wrong with a mission of this route.
fn wrong(inside: &str) -> String {
    read(&text(PILOT, inside), None).unwrap_err().to_string()
}

#[test]
fn each_route_says_what_its_heights_count_from_and_the_plan_does_not_decide_it() {
    let point = waypoint(0, "11.5,47.25,0", "310.5");
    let routes = [
        ("WGS84", HeightsFrom::Ellipsoid),
        ("relativeToStartPoint", HeightsFrom::Takeoff),
        ("realTimeFollowSurface", HeightsFrom::Ground),
        (
            "somethingNew",
            HeightsFrom::Unknown("somethingNew".to_owned()),
        ),
    ];
    let inside: String = (routes.iter().enumerate())
        .map(|(index, (mode, _))| route(index, mode, &point))
        .collect();
    let plan = text(
        PILOT,
        "<Folder><wpml:templateType>waypoint</wpml:templateType><wpml:waylineCoordinateSysParam>\
         <wpml:heightMode>EGM96</wpml:heightMode></wpml:waylineCoordinateSysParam></Folder>",
    );
    let mission = read(&text(PILOT, &inside), Some(&plan)).unwrap();
    let found: Vec<_> = mission.routes.iter().map(|it| it.heights.clone()).collect();
    assert_eq!(found, routes.map(|it| it.1));
    let numbers: Vec<_> = mission.routes.iter().map(|it| it.number).collect();
    assert_eq!(numbers, [Some(0), Some(1), Some(2), Some(3)]);
}

#[test]
fn a_waypoint_has_its_longitude_first_and_the_takeoff_point_its_latitude() {
    let plan = text(
        PILOT,
        "<wpml:missionConfig><wpml:takeOffRefPoint>47.2, 11.4, 598.5</wpml:takeOffRefPoint>\
         <wpml:takeOffRefPointAGLHeight>0</wpml:takeOffRefPointAGLHeight></wpml:missionConfig>",
    );
    let routes = text(
        PILOT,
        &route(0, "WGS84", &waypoint(7, "11.5,47.25", "310.5")),
    );
    let mission = read(&routes, Some(&plan)).unwrap();
    let takeoff = mission.takeoff.unwrap();
    assert_eq!((takeoff.longitude, takeoff.latitude), (11.4, 47.2));
    assert_eq!(takeoff.height, Some(598.5));
    let found = mission.routes[0].waypoints[0];
    assert_eq!((found.longitude, found.latitude), (11.5, 47.25));
    assert_eq!(
        (found.number, found.height, found.speed),
        (Some(7), Some(310.5), Some(5.0))
    );
}

/// Three of the 46 real missions this was made with have 0 or a few metres there, far below the ground.
#[test]
fn a_takeoff_height_without_the_field_that_comes_with_a_real_one_is_not_given() {
    let plan = text(
        PILOT,
        "<wpml:missionConfig><wpml:takeOffRefPoint>47.2,11.4,0.000000</wpml:takeOffRefPoint></wpml:missionConfig>",
    );
    let routes = text(
        PILOT,
        &route(0, "relativeToStartPoint", &waypoint(0, "11.5,47.25", "30")),
    );
    let takeoff = read(&routes, Some(&plan)).unwrap().takeoff.unwrap();
    assert_eq!((takeoff.longitude, takeoff.height), (11.4, None));
}

#[test]
fn a_route_keeps_what_the_app_worked_out_unless_it_is_0() {
    let routes = text(
        PILOT,
        &route(0, "WGS84", &waypoint(0, "11.5,47.25", "310.5")),
    );
    let found = &read(&routes, None).unwrap().routes[0];
    assert_eq!(found.stated_length, Some(120.5));
    assert_eq!(found.stated_duration, None);
    assert_eq!(found.speed, Some(4.5));
}

#[test]
fn how_often_photos_are_taken_is_told_from_what_else_happens_on_the_way() {
    let group = |trigger: &str, every: &str, functions: &[&str], more: &str| {
        let actions: String = (functions.iter())
            .map(|it| format!("<wpml:action><wpml:actionActuatorFunc>{it}</wpml:actionActuatorFunc>{more}</wpml:action>"))
            .collect();
        format!(
            "<wpml:actionGroup><wpml:actionTrigger><wpml:actionTriggerType>{trigger}</wpml:actionTriggerType>\
             {every}</wpml:actionTrigger>{actions}</wpml:actionGroup>"
        )
    };
    let every = |value: &str| format!("<wpml:actionTriggerParam>{value}</wpml:actionTriggerParam>");
    let photos = |groups: String| {
        let point =
            waypoint(0, "11.5,47.25", "310.5").replace("</Placemark>", &(groups + "</Placemark>"));
        let routes = text(PILOT, &route(0, "WGS84", &point));
        read(&routes, None).unwrap().routes[0].photos.clone()
    };
    let distance = group(
        "multipleDistance",
        &every("6.5"),
        &["gimbalRotate", "startContinuousShooting"],
        "",
    );
    assert_eq!(
        photos(distance.clone() + &distance),
        [Interval::Metres(6.5)]
    );
    assert_eq!(
        photos(group("multipleTiming", &every("2"), &["takePhoto"], "")),
        [Interval::Seconds(2.0)]
    );
    let lapse = "<wpml:minShootInterval>1.5</wpml:minShootInterval>";
    assert_eq!(
        photos(group(
            "betweenAdjacentPoints",
            "",
            &["startTimeLapse"],
            lapse
        )),
        [Interval::Seconds(1.5)]
    );
    assert_eq!(
        photos(group("multipleTiming", &every("2"), &["gimbalRotate"], "")),
        []
    );
    assert_eq!(photos(group("reachPoint", "", &["takePhoto"], "")), []);
}

#[test]
fn the_area_the_overlaps_and_the_drone_come_from_the_plan() {
    let config = |drone, variant, camera| {
        format!(
            "<wpml:missionConfig><wpml:droneInfo><wpml:droneEnumValue>{drone}</wpml:droneEnumValue>\
             <wpml:droneSubEnumValue>{variant}</wpml:droneSubEnumValue></wpml:droneInfo><wpml:payloadInfo>\
             <wpml:payloadEnumValue>{camera}</wpml:payloadEnumValue></wpml:payloadInfo></wpml:missionConfig>"
        )
    };
    let area = "<Folder><wpml:templateType>mapping2d</wpml:templateType><Placemark><wpml:overlap>\
         <wpml:orthoCameraOverlapH>80</wpml:orthoCameraOverlapH><wpml:orthoCameraOverlapW>70</wpml:orthoCameraOverlapW>\
         </wpml:overlap><Polygon><outerBoundaryIs><LinearRing><coordinates>11.5,47.25,0\n11.6,47.25,0\n11.6,47.3,0\
         </coordinates></LinearRing></outerBoundaryIs></Polygon></Placemark></Folder>";
    let routes = text(
        PILOT,
        &route(0, "WGS84", &waypoint(0, "11.5,47.25", "310.5")),
    );
    let mission = read(&routes, Some(&text(PILOT, &(config(99, 1, 89) + area)))).unwrap();
    let plan = mission.plan.unwrap();
    assert_eq!(plan.kind, "mapping2d");
    assert_eq!(plan.area, [(11.5, 47.25), (11.6, 47.25), (11.6, 47.3)]);
    assert_eq!(
        (plan.overlap_along, plan.overlap_across),
        (Some(80.0), Some(70.0))
    );
    assert_eq!(mission.drone.unwrap().name(), Some("Matrice 4T"));
    assert_eq!(mission.camera.unwrap().name(), Some("Matrice 4T"));

    let unknown = read(&routes, Some(&text(PILOT, &config(68, 0, 65_535)))).unwrap();
    assert_eq!(unknown.drone.unwrap().name(), None);
    assert_eq!(
        (
            unknown.drone.unwrap().number,
            unknown.camera.unwrap().name()
        ),
        (68, None)
    );
}

#[test]
fn a_mission_of_dji_fly_is_read_though_it_names_its_elements_otherwise() {
    let routes = text(
        "http://www.uav.com/wpmz/1.0.2",
        &route(0, "relativeToStartPoint", &waypoint(0, "11.5,47.25", "30")),
    )
    .replace("wpml:", "wp:");
    let mission = read(&routes, None).unwrap();
    assert_eq!(mission.routes[0].heights, HeightsFrom::Takeoff);
    assert_eq!(mission.routes[0].waypoints[0].height, Some(30.0));
}

#[test]
fn a_number_written_with_references_is_read_whole() {
    let routes = text(
        PILOT,
        &route(0, "WGS84", &waypoint(0, "11.5,47.25", "310&#46;5")),
    );
    assert_eq!(
        read(&routes, None).unwrap().routes[0].waypoints[0].height,
        Some(310.5)
    );
}

#[test]
fn a_zip_without_routes_and_a_file_that_is_no_zip_are_not_missions() {
    let other = zip(&[("doc.kml", b"<kml/>")], true);
    assert_eq!(Mission::read(Cursor::new(other)), Err(Error::NotAMission));
    for bytes in [&b""[..], b"PK", &[7; 5000]] {
        assert_eq!(Mission::read(Cursor::new(bytes)), Err(Error::NotAMission));
    }
}

#[test]
fn files_in_the_zip_can_be_stored_and_have_the_slash_of_windows() {
    let routes = text(
        PILOT,
        &route(0, "WGS84", &waypoint(0, "11.5,47.25", "310.5")),
    );
    let bytes = zip(
        &[
            ("wpmz/res/a.tif", &[1; 100]),
            ("WPMZ\\Waylines.wpml", routes.as_bytes()),
        ],
        false,
    );
    assert_eq!(Mission::read(Cursor::new(bytes)).unwrap().routes.len(), 1);
}

#[test]
fn a_damaged_mission_is_an_error_that_says_what_is_wrong() {
    let good = waypoint(0, "11.5,47.25", "310.5");
    let with = |bad: &str| wrong(&route(2, "WGS84", &(good.clone() + bad)));
    let no_place = "waypoint 2 of route 3 has no place that can be read";
    assert_eq!(with(&waypoint(1, "11.5", "310.5")), no_place);
    assert_eq!(with(&waypoint(1, "11.5,97", "310.5")), no_place);
    assert_eq!(with(&waypoint(1, "NaN,47", "310.5")), no_place);
    assert_eq!(with("<Placemark/>"), no_place);
    assert_eq!(
        wrong(&route(0, "WGS84", "")),
        "the mission has no waypoints"
    );
    assert_eq!(wrong(""), "the mission has no waypoints");
    assert!(with("<a>&unknown;</a>").contains("an entity that is not known"));
    assert!(with(&"<a>".repeat(100)).contains("nested too deep"));

    let whole = text(PILOT, &route(0, "WGS84", &good));
    let cut = read(&whole[..whole.len() - 6], None)
        .unwrap_err()
        .to_string();
    assert!(
        cut.starts_with("wpmz/waylines.wpml in it is damaged"),
        "{cut}"
    );
    let declared = whole.replacen("<kml", "<!DOCTYPE kml [<!ENTITY a \"b\">]><kml", 1);
    let error = read(&declared, None).unwrap_err().to_string();
    assert!(error.contains("it has a document type"), "{error}");
}

#[test]
fn a_damaged_zip_is_an_error_wherever_it_is_cut_or_changed() {
    let routes = text(
        PILOT,
        &route(0, "WGS84", &waypoint(0, "11.5,47.25", "310.5")),
    );
    let whole = zip(&[("wpmz/waylines.wpml", routes.as_bytes())], true);
    let expected = Mission::read(Cursor::new(whole.clone())).unwrap();
    for length in 0..whole.len() {
        assert!(
            Mission::read(Cursor::new(&whole[..length])).is_err(),
            "cut to {length}"
        );
    }
    let mut refused = 0;
    for at in 0..whole.len() {
        let mut changed = whole.clone();
        changed[at] ^= 0xFF;
        // What is not looked at, such as a date, can change. Nothing else may be read than what was written.
        match Mission::read(Cursor::new(changed)) {
            Ok(mission) => assert_eq!(mission, expected, "changed at {at}"),
            Err(_) => refused += 1,
        }
    }
    assert!(refused > whole.len() / 2, "{refused} of {}", whole.len());

    let mut damaged = whole.clone();
    damaged[60] ^= 0xFF;
    let error = Mission::read(Cursor::new(damaged)).unwrap_err().to_string();
    assert_eq!(error, "wpmz/waylines.wpml in it is damaged");
}
