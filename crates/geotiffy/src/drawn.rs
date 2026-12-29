//! The file or the project that a command draws as a map.

use std::error::Error;
use std::path::PathBuf;

use clap::Args;
use geotiffy_core::{
    Contents, Crs, Features, LayerContent, PointTable, Project, ProjectLayer, Raster, Style,
    VectorStyle,
};

use crate::convert::epsg;
use crate::sources;
use crate::table::HowToRead;

#[derive(Args)]
pub struct DrawnFile {
    /// The file or the project to draw. It is only read
    pub file: PathBuf,
    /// A style saved by the window. Without it, the one kept beside the file is used, or else the first look
    #[arg(long)]
    pub style: Option<PathBuf>,
    /// Open the files of a project that lie on other computers, which Windows offers your login. Only for a project
    /// you trust
    #[arg(long)]
    other_computers: bool,
    /// The coordinate system of a table, or of a file of points, lines and polygons that names none, as an EPSG code. A
    /// basemap and map tiles need it
    #[arg(long, value_name = "EPSG", value_parser = epsg)]
    crs: Option<u32>,
    #[command(flatten)]
    table: HowToRead,
    /// The layer or the raster to draw of a GeoPackage, KML, KMZ or GPX file that holds several, by its name
    #[arg(long, value_name = "NAME")]
    layer: Option<String>,
    /// The map theme of a project to draw, by its name: which layers and groups it shows, with their opacities and styles
    #[arg(long, value_name = "NAME")]
    pub theme: Option<String>,
}

/// What a command was given to draw.
pub enum Opened {
    /// As it was saved, and without its theme taken up.
    Project(Box<Project>),
    /// A map of one vector layer, which sets its coordinate system.
    Vector(Box<Project>),
    Raster(Box<Raster>, Box<Style>),
}

impl DrawnFile {
    pub fn is_project(&self) -> bool {
        Project::is_project(&self.file)
    }

    pub fn open(&self) -> Result<Opened, Box<dyn Error>> {
        let is_table = PointTable::is_named_so(&self.file);
        if !is_table {
            self.table.refuse_for(&self.file)?;
        }
        if self.crs.is_some() && !Features::is_vector_file(&self.file) {
            return Err(
                "--crs is for a table, or a file of points, lines and polygons that names no coordinate system".into(),
            );
        }
        if self.layer.is_some() && !Features::is_named_so(&self.file) {
            return Err(format!(
                "--layer is for files that hold layers, as a GeoPackage, KML or GPX file does, and {} is none",
                self.file.display()
            )
            .into());
        }
        if self.theme.is_some() && !self.is_project() {
            return Err("--theme is for a project only".into());
        }
        if self.is_project() {
            return Ok(Opened::Project(Box::new(self.project()?)));
        }
        let named = self.layer.as_deref();
        if Features::is_vector_file(&self.file) && !Contents::names_raster(&self.file, named)? {
            return Ok(Opened::Vector(Box::new(self.vector(is_table)?)));
        }
        let raster = sources::open_layer(&self.file, named)?;
        let style = raster.style(self.style.as_deref())?;
        Ok(Opened::Raster(Box::new(raster), Box::new(style)))
    }

    fn project(&self) -> Result<Project, Box<dyn Error>> {
        if self.style.is_some() {
            return Err(
                "a project has the styles of its layers, so --style is for a file only".into(),
            );
        }
        let project = Project::load(&self.file)?;
        let computers = project.other_computers(&std::path::absolute(&self.file)?);
        if !computers.is_empty() && !self.other_computers {
            return Err(format!(
                "the project {} names files on other computers: {}. If you trust it, give --other-computers",
                self.file.display(),
                computers.join(", ")
            )
            .into());
        }
        Ok(project)
    }

    /// The engine reads the file whole, within its limits.
    fn vector(&self, is_table: bool) -> Result<Project, Box<dyn Error>> {
        // The style of a layer is kept under its name, also when the file has only that one.
        let layer = match &self.layer {
            Some(layer) => Some(layer.clone()),
            None => Features::only_layer(&self.file)?,
        };
        let style = self.style.as_deref();
        let content = LayerContent::Vector {
            file: std::path::absolute(&self.file)?,
            style: VectorStyle::of_layer(&self.file, layer.as_deref(), style)?,
            assumed: self.crs.map(Crs::from_epsg).transpose()?,
            table: match is_table {
                true => Some(self.table.reading(&self.file)?),
                false => None,
            },
            layer,
        };
        Ok(map_of(content, None))
    }

    /// A map of a raster that was opened.
    pub fn map_of_raster(&self, raster: &Raster, style: Style) -> Result<Project, Box<dyn Error>> {
        let content = LayerContent::File {
            tiles: None,
            file: std::path::absolute(&self.file)?,
            style,
            layer: raster.info().layer.clone(),
        };
        Ok(map_of(content, raster.info().crs.clone()))
    }
}

/// A map of one layer.
fn map_of(content: LayerContent, crs: Option<Crs>) -> Project {
    Project {
        arranged: Default::default(),
        views: Default::default(),
        scene: None,
        crs,
        view: None,
        layers: vec![ProjectLayer {
            heights_from: None,
            scales: Default::default(),
            shade: None,
            name: String::new(),
            is_visible: true,
            opacity: 1.0,
            content,
        }],
    }
}
