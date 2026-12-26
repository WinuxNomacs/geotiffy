//! The pages of an atlas: the features of its layer that it shows, in their order, where each lies on the map, and what
//! each holds in its columns.

use std::sync::Arc;

use crate::crs::{Conversion, Crs};
use crate::error::{Error, Result, printable};
use crate::expression::Expression;
use crate::features::{Entry, Features};
use crate::identify::number_text;
use crate::job::OnProgress;
use crate::layout::{MOST_PAGES, Others, ProjectLayout};
use crate::placed::Area;
use crate::project::{Focus, LayerContent, Project};

/// The pages of the atlas of a layout.
#[derive(Debug, Clone)]
pub struct AtlasPages {
    features: Arc<Features>,
    /// What their numbers are in: their file's system, or the one assumed for it. `None`: that of the map.
    crs: Option<Crs>,
    /// The feature of each page, counted from 0 as in the file.
    order: Vec<usize>,
    /// The layer, by its place in the list counted from 0.
    layer: usize,
    others: Others,
    /// How many features the expression chose that have no page, since they have no place.
    pub without_place: usize,
}

/// One page of an atlas.
#[derive(Debug, Clone, Copy)]
pub struct AtlasPage<'a> {
    pub pages: &'a AtlasPages,
    /// Counted from 0.
    pub page: usize,
}

impl AtlasPages {
    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// The feature of each page, counted from 0 as in the layer's file.
    pub fn features(&self) -> &[usize] {
        &self.order
    }

    /// The names of the layer's columns, as `{feature.NAME}` names them.
    pub fn columns(&self) -> Vec<String> {
        let columns = self.features.info().columns.iter();
        columns.map(|column| column.name.clone()).collect()
    }

    /// What the feature of a page holds in a column, as a text shows it: nothing when it has no entry there. `None` when
    /// the layer has no such column, or there is no such page.
    pub fn value(&self, page: usize, column: &str) -> Option<String> {
        let feature = *self.order.get(page)?;
        let columns = &self.features.info().columns;
        let column = columns.iter().position(|it| it.name == column)?;
        Some(match self.features.entry(feature, column) {
            None => String::new(),
            Some(Entry::Text(text)) => printable(text),
            Some(Entry::Whole(number)) => number.to_string(),
            Some(Entry::Number(number)) if number.is_finite() => number_text(number),
            Some(Entry::Number(_)) => String::new(),
        })
    }

    /// Where the feature of a page lies in the system of the map, `None` when nowhere it can show.
    pub(crate) fn extent_on(&self, page: usize, map: Option<&Crs>) -> Result<Option<Area>> {
        let Some(&feature) = self.order.get(page) else {
            return Ok(None);
        };
        let shapes = self.features.shapes(feature);
        let rings = shapes.flat_map(|shape| shape.rings().map(|(ring, _)| ring));
        let mut corners: Vec<(f64, f64)> = rings.flatten().copied().collect();
        if let (Some(own), Some(map)) = (&self.crs, map)
            && let Some(conversion) = Conversion::between(own, map)?
        {
            conversion.convert(&mut corners);
        }
        Ok(Area::around(corners.into_iter()))
    }

    /// The feature of a page, and how the others are drawn.
    pub(crate) fn focus(&self, page: usize) -> Option<Focus> {
        Some(Focus {
            layer: self.layer,
            feature: *self.order.get(page)?,
            others: self.others,
        })
    }
}

/// Whether any corner of a feature lies somewhere.
fn has_place(features: &Features, feature: usize) -> bool {
    let mut rings =
        (features.shapes(feature)).flat_map(|shape| shape.rings().map(|(ring, _)| ring));
    rings.any(|ring| (ring.iter()).any(|(x, y)| x.is_finite() && y.is_finite()))
}

impl Project {
    /// The pages of the atlas of a layout of its layers, `None` for a layout without one: the features of its layer for
    /// which its expression is true, in the order of its column, but those without a place. More than [`MOST_PAGES`] is
    /// an error.
    pub fn atlas_pages(
        &self,
        layout: &ProjectLayout,
        on_progress: OnProgress,
    ) -> Result<Option<AtlasPages>> {
        let Some(atlas) = &layout.atlas else {
            return Ok(None);
        };
        let mut make = || -> Result<AtlasPages> {
            let Some(layer) = self.layers.get(atlas.layer) else {
                return Err(Error::new(format!(
                    "the project has no layer {}",
                    atlas.layer + 1
                )));
            };
            let LayerContent::Vector {
                file,
                assumed,
                table,
                layer: named,
                ..
            } = &layer.content
            else {
                return Err(Error::new(format!(
                    "its layer {} holds no points, lines or polygons",
                    layer.name
                )));
            };
            let features = Features::open_as(file, named.as_deref(), table.as_ref(), on_progress)
                .map_err(|error| {
                error.context(format_args!("cannot read {}", file.display()))
            })?;
            let mut order: Vec<usize> = match &atlas.only {
                None => (0..features.len()).collect(),
                Some(text) => {
                    let expression = Expression::parse(text).map_err(|mistake| {
                        Error::new(format!("its expression is wrong {mistake}"))
                    })?;
                    features.select(&expression, None, on_progress)?
                }
            };
            if let Some(column) = &atlas.order {
                let columns = &features.info().columns;
                let Some(column) = columns.iter().position(|it| &it.name == column) else {
                    return Err(Error::new(format!(
                        "its pages are in the order of the column {column}, which {} does not have",
                        layer.name
                    )));
                };
                order = features.sorted(column, Some(&order), atlas.descending);
            }
            let chosen = order.len();
            order.retain(|&feature| has_place(&features, feature));
            if order.len() > MOST_PAGES {
                return Err(Error::new(format!(
                    "it would have {} pages, more than {MOST_PAGES}: an expression can choose fewer features",
                    order.len()
                )));
            }
            let crs = (features.info().crs.clone()).or_else(|| assumed.clone());
            Ok(AtlasPages {
                features: Arc::new(features),
                crs,
                without_place: chosen - order.len(),
                order,
                layer: atlas.layer,
                others: atlas.others,
            })
        };
        make().map(Some).map_err(|error| {
            error.context(format_args!(
                "cannot make the pages of the atlas of {}",
                layout.name
            ))
        })
    }
}
