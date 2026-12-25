use std::error::Error;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use clap::Args;
use geotiffy_core::{
    Caption, Contents, Crs, DEGREES, Decorations, Features, Grid, LayerContent, MapPicture, North,
    NorthArrow, Place, PlacedRaster, PointTable, Project, ProjectLayer, Raster, ScaleBar, Service,
    Units, VectorStyle, Web,
};

use crate::output;
use crate::table::HowToRead;

#[derive(Args)]
pub struct Arguments {
    /// The file or the project to draw. It is only read
    file: PathBuf,
    /// The PNG file to write
    result: PathBuf,
    /// A style saved by the window. Without it, the one kept beside the file is used, or else the first look
    #[arg(long)]
    style: Option<PathBuf>,
    /// The longer side of the picture in pixels. It is never finer than the file itself
    #[arg(long, default_value_t = 2000, value_parser = clap::value_parser!(u32).range(1..=10_000))]
    size: u32,
    /// A basemap under everything, whose tiles are downloaded: openstreetmap, sentinel-2-cloudless, or the address
    /// of another service with {z}, {x} and {y} where the level, column and row of a tile go
    #[arg(long, value_name = "SERVICE")]
    basemap: Option<String>,
    /// Open the files of a project that lie on other computers, which Windows offers your login. Only for a project
    /// you trust
    #[arg(long)]
    other_computers: bool,
    /// Replace the result if it exists
    #[arg(long)]
    overwrite: bool,
    /// The coordinate system of a table, or of a file of points, lines and polygons that names none, as an EPSG code. A
    /// basemap needs it
    #[arg(long, value_name = "EPSG")]
    crs: Option<u32>,
    #[command(flatten)]
    table: HowToRead,
    /// The layer or the raster to draw of a GeoPackage, KML, KMZ or GPX file that holds several, by its name
    #[arg(long, value_name = "NAME")]
    layer: Option<String>,
    /// The map theme of a project to draw, by its name: which layers and groups it shows, with their opacities and styles
    #[arg(long, value_name = "NAME")]
    theme: Option<String>,
    /// A bookmark of a project, by its name: the place to draw, seen from above, or with its camera when it was kept in 3D
    #[arg(long, value_name = "NAME")]
    bookmark: Option<String>,
    /// A view of a project, 1 or 2, drawn as it was kept: from above, or in 3D
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u8).range(1..=2))]
    view: Option<u8>,
    /// A scale bar at the bottom left, in metric units, or as given after an equals sign: --scale-bar=imperial or nautical
    #[arg(long, value_name = "UNITS", num_args = 0..=1, require_equals = true, default_missing_value = "metric")]
    scale_bar: Option<String>,
    /// A north arrow at the top right, to true north, or with --north-arrow=grid to the north of the map's grid
    #[arg(long, value_name = "NORTH", num_args = 0..=1, require_equals = true, default_missing_value = "true")]
    north_arrow: Option<String>,
    /// A grid with its coordinates, in the map's coordinate system, or as given after an equals sign: --grid=degrees, or
    /// another system by its EPSG code, such as --grid=32631
    #[arg(long, value_name = "SYSTEM", num_args = 0..=1, require_equals = true, default_missing_value = "map")]
    grid: Option<String>,
    /// How far apart the lines of the grid are, in the units of its system. Without it, as suits the picture
    #[arg(long, value_name = "NUMBER", requires = "grid")]
    grid_spacing: Option<f64>,
    /// A title at the top
    #[arg(long, value_name = "TEXT")]
    title: Option<String>,
    /// A line of small text at the bottom left, such as who made the map and when
    #[arg(long, value_name = "TEXT")]
    note: Option<String>,
}

impl Arguments {
    /// Those kept, with those asked for here in their place.
    fn decorations(&self, kept: &Decorations) -> Result<Decorations, String> {
        let mut decorations = kept.clone();
        if let Some(units) = &self.scale_bar {
            let units = Units::of_name(units).ok_or_else(|| {
                format!("--scale-bar takes metric, imperial or nautical, and not {units}")
            })?;
            decorations.scale_bar = Some(ScaleBar {
                units,
                ..ScaleBar::default()
            });
        }
        if let Some(north) = &self.north_arrow {
            let north = North::of_name(north)
                .ok_or_else(|| format!("--north-arrow takes true or grid, and not {north}"))?;
            decorations.north_arrow = Some(NorthArrow {
                north,
                ..NorthArrow::default()
            });
        }
        if let Some(system) = &self.grid {
            let epsg = match system.as_str() {
                "map" => None,
                "degrees" => Some(DEGREES),
                code => Some(code.parse().map_err(|_| {
                    format!("--grid takes map, degrees or an EPSG code, and not {code}")
                })?),
            };
            if let Some(spacing) = self.grid_spacing
                && !(spacing.is_finite() && spacing > 0.0)
            {
                return Err("--grid-spacing must be a number above 0".into());
            }
            decorations.grid = Some(Grid {
                epsg,
                spacing: self.grid_spacing,
                ..Grid::default()
            });
        }
        let caption = |text: &str, place| Caption {
            text: text.to_owned(),
            place,
        };
        if let Some(title) = &self.title {
            decorations.title = Some(caption(title, Place::Top));
        }
        if let Some(note) = &self.note {
            decorations.note = Some(caption(note, Place::BottomLeft));
        }
        match decorations.mistake() {
            Some(mistake) => Err(mistake),
            None => Ok(decorations),
        }
    }
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let basemap = arguments.basemap.as_deref().map(service).transpose()?;
    let own: Vec<Service> = basemap
        .iter()
        .filter(|service| service.key.is_none())
        .cloned()
        .collect();
    let size = arguments.size as usize;
    let below = |service: Service| ProjectLayer {
        scales: Default::default(),
        shade: None,
        name: service.name.clone(),
        is_visible: true,
        opacity: 1.0,
        content: LayerContent::Basemap(service),
    };
    let is_table = PointTable::is_named_so(&arguments.file);
    if !is_table {
        arguments.table.refuse_for(&arguments.file)?;
    }
    if arguments.crs.is_some() && !Features::is_vector_file(&arguments.file) {
        return Err(
            "--crs is for a table, or a file of points, lines and polygons that names no coordinate system".into(),
        );
    }
    if arguments.layer.is_some() && !Features::is_named_so(&arguments.file) {
        return Err(format!(
            "--layer is for files that hold layers, as a GeoPackage, KML or GPX file does, and {} is none",
            arguments.file.display()
        )
        .into());
    }
    let named = arguments.layer.as_deref();
    let is_project = Project::is_project(&arguments.file);
    if arguments.theme.is_some() && !is_project {
        return Err("--theme is for a project only".into());
    }
    if arguments.bookmark.is_some() && !is_project {
        return Err("--bookmark is for a project only".into());
    }
    if arguments.view.is_some() && !is_project {
        return Err("--view is for a project only".into());
    }
    let is_raster = !is_project && Contents::names_raster(&arguments.file, named)?;
    let (picture, layers) = if Project::is_project(&arguments.file) {
        if arguments.style.is_some() {
            return Err(
                "a project has the styles of its layers, so --style is for a file only".into(),
            );
        }
        let project = Project::load(&arguments.file)?;
        let computers = project.other_computers(&std::path::absolute(&arguments.file)?);
        if !computers.is_empty() && !arguments.other_computers {
            return Err(format!(
                "the project {} names files on other computers: {}. If you trust it, give --other-computers",
                arguments.file.display(),
                computers.join(", ")
            )
            .into());
        }
        let view = arguments.view.map(usize::from);
        let (theme, bookmark) = (arguments.theme.as_deref(), arguments.bookmark.as_deref());
        let (mut project, scene) = project.as_drawn(view, theme, bookmark)?;
        project.arranged.decorations = arguments.decorations(&project.arranged.decorations)?;
        if let Some(basemap) = basemap {
            project.add_below(below(basemap));
        }
        let go_on = &mut |_| ControlFlow::Continue(());
        let picture = match scene {
            None => project.draw(size, &web(), &own, go_on)?,
            Some(scene) => {
                if !project.arranged.decorations.is_empty() {
                    output::note("decorations are drawn on maps seen from above, and not in 3D");
                }
                // Three wide for two high.
                let size = (size, (size * 2 / 3).max(1));
                let card = geotiffy_scene::card(false)?;
                geotiffy_scene::picture_on(&card, &project, &scene, size, &web(), &own, go_on)?
            }
        };
        let files = project.layers.iter().filter_map(ProjectLayer::file);
        (picture, files.map(Path::to_path_buf).collect())
    } else if Features::is_vector_file(&arguments.file) && !is_raster {
        // A map of this one layer, which sets its coordinate system. The engine reads the file whole, within its limits.
        // The style of a layer is kept under its name, also when the file has only that one.
        let layer = match &arguments.layer {
            Some(layer) => Some(layer.clone()),
            None => Features::only_layer(&arguments.file)?,
        };
        let style = arguments.style.as_deref();
        let file = ProjectLayer {
            scales: Default::default(),
            shade: None,
            name: String::new(),
            is_visible: true,
            opacity: 1.0,
            content: LayerContent::Vector {
                file: std::path::absolute(&arguments.file)?,
                style: VectorStyle::of_layer(&arguments.file, layer.as_deref(), style)?,
                assumed: arguments.crs.map(Crs::from_epsg).transpose()?,
                table: match is_table {
                    true => Some(arguments.table.reading(&arguments.file)?),
                    false => None,
                },
                layer,
            },
        };
        let mut project = Project {
            arranged: Default::default(),
            views: Default::default(),
            scene: None,
            crs: None,
            view: None,
            layers: [file].into_iter().chain(basemap.map(below)).collect(),
        };
        project.arranged.decorations = arguments.decorations(&Decorations::default())?;
        let go_on = &mut |_| ControlFlow::Continue(());
        (project.draw(size, &web(), &own, go_on)?, Vec::new())
    } else {
        let raster = Raster::open_layer(&arguments.file, named)?;
        let layer = raster.info().layer.clone();
        let style = raster.style(arguments.style.as_deref())?;
        let decorations = arguments.decorations(&Decorations::default())?;
        match basemap {
            None if decorations.is_empty() => {
                let raster = PlacedRaster::new(raster, None)?;
                let picture = MapPicture {
                    drawing: raster.draw_whole(&style, size)?,
                    credits: Vec::new(),
                    notes: Vec::new(),
                };
                (picture, Vec::new())
            }
            basemap => {
                let crs = raster.info().crs.clone();
                if crs.is_none() && basemap.is_some() {
                    return Err(format!(
                        "cannot draw a basemap under {}: it has no coordinate system",
                        arguments.file.display()
                    )
                    .into());
                }
                let file = ProjectLayer {
                    scales: Default::default(),
                    shade: None,
                    name: String::new(),
                    is_visible: true,
                    opacity: 1.0,
                    content: LayerContent::File {
                        file: std::path::absolute(&arguments.file)?,
                        style,
                        layer,
                    },
                };
                drop(raster);
                let mut project = Project {
                    arranged: Default::default(),
                    views: Default::default(),
                    scene: None,
                    crs,
                    view: None,
                    layers: [file].into_iter().chain(basemap.map(below)).collect(),
                };
                project.arranged.decorations = decorations;
                let go_on = &mut |_| ControlFlow::Continue(());
                (project.draw(size, &web(), &own, go_on)?, Vec::new())
            }
        }
    };
    let sources: Vec<_> = [Some(&arguments.file), arguments.style.as_ref()]
        .into_iter()
        .flatten()
        .chain(&layers)
        .map(PathBuf::as_path)
        .collect();
    let drawing = &picture.drawing;
    (drawing.picture).save_png_credited(
        &arguments.result,
        &sources,
        arguments.overwrite,
        &picture.credits,
    )?;
    for note in &picture.notes {
        output::note(note);
    }
    if !picture.credits.is_empty() {
        output::note(format_args!(
            "the picture shows map tiles: credit \"{}\" wherever it is shown",
            picture.credits.join("; ")
        ));
    }
    if drawing.is_rough {
        output::note(
            "drawn roughly, from samples, since a file is large and has no overviews. `geotiffy overviews` builds them",
        );
    }
    Ok(())
}

/// A listed service by its word, or another by its address.
fn service(text: &str) -> Result<Service, Box<dyn Error>> {
    if let Some(service) = Service::find(text) {
        return Ok(service);
    }
    if !text.contains("://") {
        let listed: Vec<String> = (Service::listed().into_iter())
            .filter_map(|service| service.key)
            .collect();
        return Err(format!(
            "there is no basemap {text}: choose {}, or give the address of a service",
            listed.join(" or ")
        )
        .into());
    }
    Ok(Service::own("the service given", text, 19, "")?)
}

/// Tiles are kept where the window keeps them, so that each is downloaded once.
fn web() -> Web {
    Web::new(Web::usual_cache())
}
