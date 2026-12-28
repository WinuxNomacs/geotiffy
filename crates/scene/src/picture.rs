//! Pictures of the 3D view of a project, without a window: every tile in sight is read before one frame is drawn.

use std::collections::HashMap;

use geotiffy_core::{
    Area, CELLS, Drawing, FIELD_OF_VIEW, In3d, LayerId, MOST_IN_3D, MapPicture, ModelFolder,
    OnProgress, Picture, PlacedRaster, Project, ProjectScene, Ruler, Service, Shown, ShownLayer,
    Style, Web,
};

use crate::Card;
use crate::gpu::{Backdrop, Part, Renderer};
use crate::scene::{Draped, Key, Lifting, MadeOf, NotMade, Scene, grid, shapes_with};
use crate::seen::place_labels;
use crate::tiles::{Drawn, TILE, Version, Wanted, draw_raster_tiles};

/// What every tile is drawn in: nothing changes while a picture is made.
const VERSION: Version = Version { file: 1, style: 1 };

/// Rounds of reading at most: each reads what the heights read before show to be in sight.
const MOST_ROUNDS: usize = 32;

/// The longest side of a picture in 3D, in pixels.
pub const MOST_SIDE: usize = 10_000;

/// Draws the 3D view of a project as `scene` says, `size` pixels wide and high, on `card`. Basemaps are downloaded through
/// `web`, as [`Project::draw`] does, and a service that a user added is drawn only when it is among `own`. Around the ground
/// the picture is see-through.
pub fn picture_on(
    card: &Card,
    project: &Project,
    scene: &ProjectScene,
    size: (usize, usize),
    web: &Web,
    own: &[Service],
    on_progress: OnProgress,
) -> Result<MapPicture, String> {
    let side = largest_part(&card.device.limits());
    picture_in_parts(card, project, scene, size, web, own, on_progress, side)
}

/// The side of the largest square that the card draws in and reads back at once, in pixels: a whole number of the rows that a
/// copy takes.
fn largest_part(limits: &wgpu::Limits) -> usize {
    let row = (wgpu::COPY_BYTES_PER_ROW_ALIGNMENT / 4) as usize;
    let read = ((limits.max_buffer_size / 4) as f64).sqrt() as usize;
    let side = (limits.max_texture_dimension_2d as usize).min(read);
    (side / row * row).max(row)
}

/// As [`picture_on`], in squares of `side` pixels at most.
#[allow(clippy::too_many_arguments)]
fn picture_in_parts(
    card: &Card,
    project: &Project,
    scene: &ProjectScene,
    (width, height): (usize, usize),
    web: &Web,
    own: &[Service],
    on_progress: OnProgress,
    side: usize,
) -> Result<MapPicture, String> {
    if width == 0 || height == 0 || width > MOST_SIDE || height > MOST_SIDE {
        return Err(format!(
            "cannot draw {width} x {height} pixels in 3D: each side has from 1 to {MOST_SIDE}"
        ));
    }
    let place = scene.heights;
    let Some(layer) = project.layers.get(place) else {
        return Err(format!(
            "the 3D view takes its heights from layer {}, which the project does not have",
            place + 1
        ));
    };
    let Some(style) = layer.style() else {
        return Err(format!(
            "the 3D view takes its heights from {}, which is not a raster",
            layer.name
        ));
    };
    let band = style.bands().first().copied().unwrap_or(1);
    let opened = (project.open_shown(&[place], own, &mut *on_progress))
        .map_err(|error| error.to_string())?;
    let mut notes = opened.notes.clone();
    if !project.arranged.decorations.is_empty() {
        notes.push("decorations are drawn on maps seen from above, and not in 3D".to_owned());
    }
    let mut credits = Vec::new();
    let heights = &opened.also[&place];
    let ruler = Ruler::new(opened.crs.as_ref()).ok();
    // The tiles begin where the lowest raster does, as on the 2D map.
    let lowest = (opened.layers.iter())
        .find_map(|layer| match &layer.content {
            Shown::Raster(_, raster, _) => Some(&**raster),
            _ => None,
        })
        .unwrap_or(heights);
    let extent = lowest.extent();
    let tiles = grid((extent.west, extent.north), lowest.pixel_size());
    let heights_id = LayerId::of_place(place);
    let mut renderer: Renderer<Key> = Renderer::new(&card.device);
    let mut view = Scene::new(
        heights_id,
        band,
        VERSION,
        heights.extent(),
        tiles,
        ruler.as_ref(),
        renderer.on_card(),
    );
    view.place_camera(scene.camera);
    view.ground.exaggeration = scene.exaggeration;
    view.is_lit = scene.is_lit;
    // The layers seen at the scale of the place the camera looks at, a pixel counting as a point.
    let eye = view.camera.sight(width as f64 / height as f64).eye;
    let local = view
        .camera
        .local(&view.ground, view.camera.target, view.camera.height);
    let distance = (0..3)
        .map(|axis| (local[axis] - eye[axis]).powi(2))
        .sum::<f64>()
        .sqrt();
    let metres = distance * 2.0 * (FIELD_OF_VIEW / 2.0).tan() / height as f64;
    let (across, down) = view.ground.metres_per_unit;
    let scale = ruler
        .as_ref()
        .and_then(|ruler| ruler.scale(view.camera.target, metres / ((across + down) / 2.0)));
    let seen: Vec<&ShownLayer> = (opened.layers.iter())
        .filter(|layer| layer.scales.contains(scale))
        .collect();
    // The ranges of rasters over what the camera sees, as a 2D picture finds them over its view.
    let seen_area = view.seen_area();
    let mut styles: HashMap<usize, Style> = HashMap::new();
    for layer in &seen {
        if let Shown::Raster(style, raster, _) = &layer.content {
            let ranged =
                (raster.find_ranges(style, seen_area)).map_err(|error| error.to_string())?;
            styles.insert(layer.place, ranged);
        }
    }
    // Vector layers above the ground first, so that the pictures over the ground leave them out.
    let liftings = (seen.iter())
        .filter_map(|layer| {
            let Shown::Vector(style, features) = &layer.content else {
                return None;
            };
            if style.in_3d == In3d::OnGround {
                return None;
            }
            Some(Lifting {
                layer: LayerId::of_place(layer.place),
                name: project.layers[layer.place].name.clone(),
                made_of: MadeOf {
                    file: VERSION.file,
                    style: style.clone(),
                    ground: Some(VERSION.file),
                    said: project.layers[place].heights_from,
                    models: 0,
                    metres_per_unit: view.ground.metres_per_unit,
                },
                features: features.clone(),
                opacity: layer.opacity,
                ground: None,
                label: style.label.clone(),
                point_size: style.size,
                most: MOST_IN_3D,
                models: ModelFolder::usual(),
            })
        })
        .collect();
    for lifting in view.lift(liftings) {
        let mut ground_at =
            |places: &[(f64, f64)]| Ok(heights.values_at_places(places, band)?.values);
        let made = (heights.surface_heights(band, lifting.made_of.said))
            .over(lifting.features.features(), &lifting.models)
            .map_err(NotMade::Heights)
            .and_then(|over| {
                shapes_with(
                    &lifting.features,
                    &lifting.made_of,
                    lifting.label.as_ref(),
                    lifting.most,
                    &over,
                    &mut ground_at,
                )
            });
        view.made(lifting.layer, Some(made));
    }
    let draped = (seen.iter())
        .filter_map(|layer| {
            let (extent, beyond) = match &layer.content {
                Shown::Raster(_, raster, _) => (raster.extent(), 0.0),
                Shown::Vector(style, features) => {
                    // Half a line, or half a point, lies beyond the extent.
                    (
                        features.extent()?,
                        f64::from(style.width.max(style.size)) + 4.0,
                    )
                }
                // A basemap reaches everywhere.
                Shown::Basemap(_) => (
                    Area {
                        west: f64::NEG_INFINITY,
                        south: f64::NEG_INFINITY,
                        east: f64::INFINITY,
                        north: f64::INFINITY,
                    },
                    0.0,
                ),
            };
            Some(Draped {
                layer: LayerId::of_place(layer.place),
                version: VERSION,
                opacity: layer.opacity,
                extent,
                beyond,
                redraws_itself: false,
            })
        })
        .collect();
    view.follow(VERSION, draped);
    let size = (width as f64, height as f64);
    for _ in 0..MOST_ROUNDS {
        let frame = view.frame(size);
        if frame.wanted.is_empty() {
            break;
        }
        for wanted in frame.wanted {
            let layer = seen
                .iter()
                .find(|layer| LayerId::of_place(layer.place) == wanted.key.layer);
            let tile = Tile {
                layer: layer.copied(),
                styles: &styles,
                heights: (wanted.key.layer == heights_id).then_some((heights, band)),
                left_out: view.left_out(wanted.key.layer),
            };
            let (result, heights) =
                tile.draw(&wanted, web, &mut *on_progress, &mut credits, &mut notes);
            view.take(Drawn {
                key: wanted.key,
                version: VERSION,
                result,
                heights,
                is_smooth: false,
            });
        }
    }
    notes.extend(view.lifting_problem().cloned());
    notes.extend(view.about_heights());
    notes.extend(view.problem.clone());
    let frame = view.frame(size);
    let (device, queue) = (&card.device, &card.queue);
    frame.upload(&mut renderer, device, queue);
    let mut picture = Picture {
        width,
        height,
        rgba: vec![0; width * height * 4],
    };
    for top in (0..height).step_by(side) {
        for left in (0..width).step_by(side) {
            let (across, down) = (side.min(width - left), side.min(height - top));
            let mut part = frame.view(Backdrop::Clear);
            part.size = (across as u32, down as u32);
            part.part = Part {
                corner: (left as f64 / width as f64, top as f64 / height as f64),
                size: (across as f64 / width as f64, down as f64 / height as f64),
            };
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            renderer.draw_in(0, device, queue, &mut encoder, &part);
            let drawn = renderer.read_in(0, device, queue, encoder)?;
            for (row, line) in drawn.rgba.chunks_exact(across * 4).enumerate() {
                let start = ((top + row) * width + left) * 4;
                picture.rgba[start..start + across * 4].copy_from_slice(line);
            }
        }
    }
    unpremultiply(&mut picture);
    place_labels(view.labels(), &view.seen(&frame), (width, height), 1.0).print(&mut picture.rgba);
    Ok(MapPicture {
        drawing: Drawing {
            picture,
            is_rough: false,
        },
        credits,
        notes,
    })
}

/// What a tile of a layer is drawn from.
struct Tile<'a> {
    /// The layer, when it lies over the ground.
    layer: Option<&'a ShownLayer>,
    /// Those of the rasters, with their ranges.
    styles: &'a HashMap<usize, Style>,
    /// The raster of the heights and its band, when the tile is of that layer.
    heights: Option<(&'a PlacedRaster, usize)>,
    /// The features of a vector layer drawn above the ground, which are left out of its pictures.
    left_out: Option<std::sync::Arc<Vec<bool>>>,
}

impl Tile<'_> {
    /// Its picture, and its heights when they are wanted.
    fn draw(
        &self,
        wanted: &Wanted,
        web: &Web,
        on_progress: OnProgress,
        credits: &mut Vec<String>,
        notes: &mut Vec<String>,
    ) -> (Result<Picture, String>, Option<geotiffy_core::HeightGrid>) {
        let area = wanted.area;
        let heights = match (wanted.heights, self.heights) {
            (Some(_), Some((raster, band))) => match raster.heights(band, area, CELLS) {
                Ok(heights) => Some(heights),
                Err(error) => return (Err(format!("its heights cannot be read: {error}")), None),
            },
            _ => None,
        };
        let Some(layer) = self.layer else {
            // The layer of the heights when it is hidden: only its heights are kept.
            let nothing = Picture {
                width: 1,
                height: 1,
                rgba: vec![0; 4],
            };
            return (Ok(nothing), heights);
        };
        let picture = match &layer.content {
            Shown::Raster(style, raster, shading) => {
                let style = self.styles.get(&layer.place).unwrap_or(style);
                let shading = shading.as_ref().map(|(heights, shade)| (&**heights, shade));
                draw_raster_tiles(raster, style, shading, &[area])
                    .map(|mut pictures| pictures.remove(0))
            }
            Shown::Vector(style, features) => {
                let left_out = self.left_out.as_deref().map_or(&[][..], Vec::as_slice);
                (features.draw_leaving_out(style, area, TILE, TILE, left_out))
                    .map_err(|error| error.to_string())
            }
            Shown::Basemap(basemap) => {
                let service = basemap.service();
                match basemap.level(area, TILE, TILE) {
                    None => Ok(Picture {
                        width: TILE,
                        height: TILE,
                        rgba: vec![0; TILE * TILE * 4],
                    }),
                    Some(level) => {
                        let needed = basemap.needed(area, TILE, TILE, level);
                        match web.tiles(service, &needed, on_progress) {
                            Ok((tiles, errors)) => {
                                let is_new = !service.credit.is_empty()
                                    && !credits.contains(&service.credit);
                                if is_new && !tiles.is_empty() {
                                    credits.push(service.credit.clone());
                                }
                                if let Some(first) = errors.first() {
                                    let note =
                                        format!("tiles of {} are missing: {first}", service.name);
                                    if !notes.contains(&note) {
                                        notes.push(note);
                                    }
                                }
                                (basemap.draw(area, TILE, TILE, level, &tiles))
                                    .map_err(|error| error.to_string())
                            }
                            Err(error) => Err(error.to_string()),
                        }
                    }
                }
            }
        };
        (picture, heights)
    }
}

/// What lies over nothing comes from the card with its colours already weighed by how opaque it is.
fn unpremultiply(picture: &mut Picture) {
    for pixel in picture.rgba.as_chunks_mut::<4>().0 {
        let alpha = pixel[3];
        if alpha > 0 && alpha < 255 {
            for part in &mut pixel[..3] {
                *part = ((u32::from(*part) * 255 + u32::from(alpha) / 2) / u32::from(alpha))
                    .min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ops::ControlFlow;
    use std::path::Path;

    use geotiffy_core::{
        Camera, Crs, Ground, In3d, Label, LayerContent, ProjectLayer, Quantity, Raise, Raster,
        VectorStyle,
    };

    use super::*;
    use crate::card;

    const UTM: u32 = 32631;

    /// A project of the hills of the test files, 3 km wide and 2 km high, seen in 3D from the south.
    fn hills(folder: &Path) -> Project {
        let file = folder.join("hills.tif");
        test_files::write_hills(&file, UTM, (500_000.0, 4_983_000.0), (10.0, -10.0));
        let raster = Raster::open(&file).unwrap();
        let style = raster.first_style().unwrap();
        let ground = Ground {
            metres_per_unit: (1.0, 1.0),
            exaggeration: 1.0,
        };
        let extent = Area {
            west: 500_000.0,
            south: 4_981_000.0,
            east: 503_000.0,
            north: 4_983_000.0,
        };
        let camera = Camera::of(&extent, 0.0, &ground);
        Project {
            arranged: Default::default(),
            views: Default::default(),
            scene: Some(ProjectScene {
                heights: 0,
                camera,
                exaggeration: 1.0,
                is_lit: true,
            }),
            crs: Some(Crs::from_epsg(UTM).unwrap()),
            view: None,
            layers: vec![ProjectLayer {
                heights_from: None,
                scales: Default::default(),
                shade: None,
                content: LayerContent::File {
                    tiles: None,
                    file,
                    style,
                    layer: None,
                },
                name: "Hills".into(),
                is_visible: true,
                opacity: 1.0,
            }],
        }
    }

    fn picture(
        project: &Project,
        scene: &ProjectScene,
        size: (usize, usize),
    ) -> Result<MapPicture, String> {
        let card = card(true).unwrap();
        picture_on(
            &card,
            project,
            scene,
            size,
            &Web::new(None),
            &[],
            &mut |_| ControlFlow::Continue(()),
        )
    }

    fn pixel(picture: &Picture, (x, y): (usize, usize)) -> [u8; 4] {
        let start = (y * picture.width + x) * 4;
        picture.rgba[start..start + 4].try_into().unwrap()
    }

    #[test]
    fn a_project_is_drawn_in_3d_with_the_ground_opaque_and_see_through_around_it() {
        let folder = tempfile::tempdir().unwrap();
        let project = hills(folder.path());
        let scene = project.scene.unwrap();
        let made = picture(&project, &scene, (400, 300)).unwrap();
        let drawn = &made.drawing.picture;
        assert_eq!((drawn.width, drawn.height), (400, 300));
        assert!(
            made.notes.is_empty() && made.credits.is_empty(),
            "{:?}",
            made.notes
        );
        // The hills fill the middle, and the sky above them is clear.
        let middle = pixel(drawn, (200, 150));
        assert_eq!(middle[3], 255, "{middle:?}");
        assert_ne!(middle[..3], [0, 0, 0], "{middle:?}");
        assert_eq!(pixel(drawn, (5, 5)), [0, 0, 0, 0]);
    }

    /// The hills with a point above them, labelled with its name, and the hills its layer of heights.
    fn hills_with_a_point(
        folder: &Path,
        name: &str,
        (x, y, z): (f64, f64, f64),
        label: bool,
    ) -> Project {
        let mut project = hills(folder);
        let file = folder.join(format!("{name}.geojson"));
        let crs =
            r#""crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32631"}}"#;
        let text = format!(
            r#"{{"type": "FeatureCollection", {crs}, "features": [{{"type": "Feature", "properties": {{"name": "{name}"}},
            "geometry": {{"type": "Point", "coordinates": [{x}, {y}, {z}]}}}}]}}"#
        );
        std::fs::write(&file, text).unwrap();
        let mut style = VectorStyle::of_layer(&file, None, None).unwrap();
        style.in_3d = In3d::Raised(Raise::By(50.0));
        style.label = label.then(|| Label::new(Quantity::Column("name".into())));
        project.layers.insert(
            0,
            ProjectLayer {
                content: LayerContent::Vector {
                    file,
                    style,
                    assumed: None,
                    table: None,
                    layer: None,
                },
                name: name.into(),
                ..project.layers[0].clone()
            },
        );
        project.scene.as_mut().unwrap().heights = 1;
        project
    }

    #[test]
    fn a_mission_over_hills_of_unknown_heights_is_noted_until_the_project_says_them() {
        let folder = tempfile::tempdir().unwrap();
        let mut project = hills(folder.path());
        let file = folder.path().join("flight.kmz");
        // Around the middle of the hills, 700 m above a takeoff point at 100 m.
        let places = [(3.017, 44.991), (3.021, 44.991)].map(|(x, y)| {
            format!(
                "<Placemark><Point><coordinates>{x},{y}</coordinates></Point>\
                 <wpml:executeHeight>700</wpml:executeHeight></Placemark>"
            )
        });
        let whole = format!(
            "<kml xmlns:wpml=\"http://www.dji.com/wpmz/1.0.6\"><Document><wpml:missionConfig>\
             <wpml:takeOffRefPoint>44.991,3.017,100</wpml:takeOffRefPoint>\
             <wpml:takeOffRefPointAGLHeight>0</wpml:takeOffRefPointAGLHeight></wpml:missionConfig><Folder>\
             <wpml:executeHeightMode>relativeToStartPoint</wpml:executeHeightMode>{}</Folder></Document></kml>",
            places.concat()
        );
        let parts = [("wpmz/waylines.wpml", whole.as_bytes())];
        test_files::write_zip(&file, &parts);
        project.layers.insert(
            0,
            ProjectLayer {
                content: LayerContent::Vector {
                    style: VectorStyle::nth(0),
                    file,
                    assumed: None,
                    table: None,
                    layer: Some("Routes".into()),
                },
                name: "Flight".into(),
                ..project.layers[0].clone()
            },
        );
        project.scene.as_mut().unwrap().heights = 1;
        let notes = |project: &Project| {
            let made = picture(project, &project.scene.unwrap(), (300, 200)).unwrap();
            made.notes
        };
        let not_said = "Flight lies on the ground, since nothing says what the heights of the ground count from";
        assert_eq!(notes(&project), [not_said]);
        project.layers[1].heights_from = Some(geotiffy_core::HeightsFrom::Ellipsoid);
        assert_eq!(
            notes(&project),
            ["Assumes takeoff at the planned point: Flight"]
        );
    }

    #[test]
    fn a_picture_has_the_label_of_a_point_above_the_ground_and_none_of_one_the_hills_hide() {
        let folder = tempfile::tempdir().unwrap();
        let labelled = |name: &str, place| {
            let drawn = |label| {
                let project = hills_with_a_point(folder.path(), name, place, label);
                let made = picture(&project, &project.scene.unwrap(), (600, 400)).unwrap();
                assert!(made.notes.is_empty(), "{:?}", made.notes);
                made.drawing.picture
            };
            let (with, without) = (drawn(true), drawn(false));
            if let Some(folder) = std::env::var_os("GEOTIFFY_TEST_PICTURES") {
                with.save_png(&Path::new(&folder).join(format!("{name}.png")), &[], true)
                    .unwrap();
            }
            let pairs = with
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .zip(without.rgba.as_chunks::<4>().0);
            let differ: Vec<(&[u8; 4], &[u8; 4])> =
                pairs.filter(|(one, other)| one != other).collect();
            let black = differ
                .iter()
                .filter(|(pixel, _)| pixel[..3].iter().all(|&part| part < 40))
                .count();
            (differ.len(), black)
        };
        // High above the hills, and deep under them, in front of the camera.
        let (differ, black) = labelled("high", (502_400.0, 4_981_400.0, 400.0));
        assert!(differ > 100 && black > 20, "{differ} {black}");
        assert_eq!(labelled("deep", (501_500.0, 4_982_000.0, -300.0)), (0, 0));
    }

    #[test]
    fn heights_from_a_layer_that_is_missing_or_not_a_raster_are_an_error_that_names_it() {
        let folder = tempfile::tempdir().unwrap();
        let mut project = hills(folder.path());
        let scene = ProjectScene {
            heights: 1,
            ..project.scene.unwrap()
        };
        let error = picture(&project, &scene, (40, 30)).unwrap_err();
        assert_eq!(
            error,
            "the 3D view takes its heights from layer 2, which the project does not have"
        );
        project.layers.push(ProjectLayer {
            name: "Wells".into(),
            content: LayerContent::Basemap(geotiffy_core::Service::listed().remove(0)),
            ..project.layers[0].clone()
        });
        let error = picture(&project, &scene, (40, 30)).unwrap_err();
        assert_eq!(
            error,
            "the 3D view takes its heights from Wells, which is not a raster"
        );
    }

    #[test]
    fn a_side_beyond_the_most_is_an_error_that_says_how_long_one_can_be() {
        let folder = tempfile::tempdir().unwrap();
        let project = hills(folder.path());
        let error = picture(&project, &project.scene.unwrap(), (MOST_SIDE + 1, 10)).unwrap_err();
        assert_eq!(
            error,
            "cannot draw 10001 x 10 pixels in 3D: each side has from 1 to 10000"
        );
    }

    #[test]
    fn a_picture_drawn_in_parts_is_the_one_drawn_whole() {
        let folder = tempfile::tempdir().unwrap();
        let project = hills(folder.path());
        let scene = project.scene.unwrap();
        let card = card(true).unwrap();
        let web = Web::new(None);
        let drawn = |side| {
            let go_on = &mut |_| ControlFlow::Continue(());
            picture_in_parts(&card, &project, &scene, (400, 300), &web, &[], go_on, side)
                .unwrap()
                .drawing
                .picture
        };
        let whole = drawn(1024);
        // Parts of 128 pixels: 4 across, the last of 16, and 3 down, the last of 44.
        let parts = drawn(128);
        let far = (whole.rgba.as_chunks::<4>().0.iter())
            .zip(parts.rgba.as_chunks::<4>().0)
            .filter(|(one, other)| (0..4).any(|channel| one[channel].abs_diff(other[channel]) > 1))
            .count();
        assert_eq!(far, 0);
        assert!(
            whole
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] == 255)
        );
    }

    #[test]
    fn the_largest_part_is_a_square_the_card_holds_and_reads_back_in_whole_rows() {
        let limits = |texture, buffer| wgpu::Limits {
            max_texture_dimension_2d: texture,
            max_buffer_size: buffer,
            ..wgpu::Limits::default()
        };
        assert_eq!(largest_part(&limits(8192, 1 << 40)), 8192);
        // 256 MiB holds 8192 x 8192 pixels of 4 bytes.
        assert_eq!(largest_part(&limits(16384, 1 << 28)), 8192);
        assert_eq!(largest_part(&limits(16384, (1 << 28) - 1)), 8128);
        assert_eq!(largest_part(&limits(100, 1 << 28)), 64);
    }
}
