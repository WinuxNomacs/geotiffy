//! Map themes: for each layer, whether it is shown, its opacity and its style, and for each group, whether it is shown, kept
//! under a name to be brought back, as QGIS does.

use crate::map::{GroupId, LayerData, LayerId, Map, MissingLook};
use crate::placed_features::VectorStyle;
use crate::style::Style;

/// The style of a layer in a theme: of a raster, a live layer too, or of points, lines and polygons.
#[derive(Debug, Clone, PartialEq)]
pub enum Styled {
    Raster(Box<Style>),
    Vector(Box<VectorStyle>),
}

/// How a theme shows a layer, which it names by `L`: its id in a map, or its place in the list of a project, counted from 0.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeLayer<L = LayerId> {
    pub layer: L,
    pub is_visible: bool,
    /// From 0, which is see-through, to 1.
    pub opacity: f32,
    /// `None` for a basemap, which has none.
    pub style: Option<Styled>,
}

/// A map theme. Its groups are named by `G`: their ids in a map, or their places among the groups of a project, from the top,
/// counted from 0, each with whether it is shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme<L = LayerId, G = GroupId> {
    pub name: String,
    pub layers: Vec<ThemeLayer<L>>,
    pub groups: Vec<(G, bool)>,
}

/// Whether each layer and group of a map is shown, with the opacity of each layer: what a view drawn with a theme takes of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Showing {
    layers: Vec<(LayerId, bool, f32)>,
    groups: Vec<(GroupId, bool)>,
}

/// The style a layer has now.
pub fn style_of(data: &LayerData) -> Option<Styled> {
    match data {
        LayerData::Raster(raster) => Some(Styled::Raster(Box::new(raster.style.clone()))),
        LayerData::Vector(vector) => Some(Styled::Vector(Box::new(vector.style.clone()))),
        LayerData::Missing(missing) => match &missing.look {
            MissingLook::Raster { style, .. } | MissingLook::Live { style, .. } => {
                Some(Styled::Raster(Box::new(style.clone())))
            }
            MissingLook::Vector { style, .. } => Some(Styled::Vector(Box::new(style.clone()))),
        },
        LayerData::Basemap(_) => None,
    }
}

impl Map {
    pub fn themes(&self) -> &[Theme] {
        &self.themes
    }

    pub fn set_themes(&mut self, themes: Vec<Theme>) {
        self.themes = themes;
    }

    /// The map as it looks now, as a theme.
    pub fn theme_now(&self, name: impl Into<String>) -> Theme {
        let layers = self.layers().iter().map(|layer| ThemeLayer {
            layer: layer.id(),
            is_visible: layer.is_visible,
            opacity: layer.opacity,
            style: style_of(&layer.data),
        });
        let groups = self.groups().map(|group| (group.id(), group.is_visible()));
        Theme {
            name: name.into(),
            layers: layers.collect(),
            groups: groups.collect(),
        }
    }

    /// Keeps the map as it looks now as a theme, in place of one of the same name.
    pub fn save_theme(&mut self, name: impl Into<String>) {
        let theme = self.theme_now(name);
        match self.themes.iter().position(|it| it.name == theme.name) {
            Some(place) => self.themes[place] = theme,
            None => self.themes.push(theme),
        }
    }

    /// Gives a theme another name. It stays as it is, and the answer is `false`, when another theme has that name.
    pub fn rename_theme(&mut self, name: &str, new: impl Into<String>) -> bool {
        let new = new.into();
        if self
            .themes
            .iter()
            .any(|it| it.name == new && it.name != name)
        {
            return false;
        }
        match self.themes.iter_mut().find(|it| it.name == name) {
            Some(theme) => {
                theme.name = new;
                true
            }
            None => false,
        }
    }

    pub fn remove_theme(&mut self, name: &str) {
        self.themes.retain(|it| it.name != name);
    }

    /// Shows and hides the layers and groups as a theme does, with its opacities. A layer that it does not know, added after
    /// it, is hidden. The styles of rasters and vector layers that differ from those of the theme are the caller's to give,
    /// since that can take work: they are the answer.
    pub fn use_theme(&mut self, name: &str) -> Vec<(LayerId, Styled)> {
        let Some(theme) = self.themes.iter().find(|it| it.name == name).cloned() else {
            return Vec::new();
        };
        let mut to_give = Vec::new();
        let ids: Vec<LayerId> = self.layers().iter().map(|layer| layer.id()).collect();
        for id in ids {
            let kept = theme.layers.iter().find(|it| it.layer == id);
            let Some(layer) = self.layer_mut(id) else {
                continue;
            };
            let Some(kept) = kept else {
                layer.is_visible = false;
                continue;
            };
            layer.is_visible = kept.is_visible;
            layer.opacity = kept.opacity;
            let Some(style) = &kept.style else {
                continue;
            };
            match (&mut layer.data, style) {
                (LayerData::Missing(missing), _) => match (&mut missing.look, style) {
                    (
                        MissingLook::Raster { style: own, .. }
                        | MissingLook::Live { style: own, .. },
                        Styled::Raster(style),
                    ) => own.clone_from(style),
                    (MissingLook::Vector { style: own, .. }, Styled::Vector(style)) => {
                        own.clone_from(style);
                    }
                    _ => {}
                },
                (LayerData::Raster(raster), Styled::Raster(kept)) if raster.style != **kept => {
                    to_give.push((id, style.clone()));
                }
                (LayerData::Vector(vector), Styled::Vector(kept)) if vector.style != **kept => {
                    to_give.push((id, style.clone()));
                }
                _ => {}
            }
        }
        for (group, is_visible) in theme.groups {
            if self.group(group).is_some() {
                self.show_group(group, is_visible);
            }
        }
        to_give
    }

    /// What the map shows now.
    pub fn showing(&self) -> Showing {
        let layers = self.layers().iter();
        Showing {
            layers: layers
                .map(|layer| (layer.id(), layer.is_visible, layer.opacity))
                .collect(),
            groups: self
                .groups()
                .map(|group| (group.id(), group.is_visible()))
                .collect(),
        }
    }

    /// What the map would show with a theme, as [`Map::use_theme`] shows it, without its styles: a layer that the theme does not
    /// know is hidden, and a group that it does not name stays as it is.
    pub fn showing_of(&self, name: &str) -> Option<Showing> {
        let theme = self.themes.iter().find(|it| it.name == name)?;
        let layers = self.layers().iter().map(|layer| {
            let kept = theme.layers.iter().find(|it| it.layer == layer.id());
            match kept {
                Some(kept) => (layer.id(), kept.is_visible, kept.opacity),
                None => (layer.id(), false, layer.opacity),
            }
        });
        let groups = self.groups().map(|group| {
            let named = theme.groups.iter().find(|(id, _)| *id == group.id());
            (
                group.id(),
                named.map_or(group.is_visible(), |(_, is_visible)| *is_visible),
            )
        });
        Some(Showing {
            layers: layers.collect(),
            groups: groups.collect(),
        })
    }

    /// Shows and hides the layers and groups as `showing` says, with its opacities, and returns what was shown before, to put
    /// back. Layers and groups that it does not know stay as they are.
    pub fn show_as(&mut self, showing: &Showing) -> Showing {
        let before = self.showing();
        for &(id, is_visible, opacity) in &showing.layers {
            if let Some(layer) = self.layer_mut(id) {
                layer.is_visible = is_visible;
                layer.opacity = opacity;
            }
        }
        for &(id, is_visible) in &showing.groups {
            if self
                .group(id)
                .is_some_and(|group| group.is_visible() != is_visible)
            {
                self.show_group(id, is_visible);
            }
        }
        before
    }

    /// The first theme that the map looks as now: choosing it would change nothing.
    pub fn theme_in_use(&self) -> Option<&str> {
        let matches = |theme: &Theme| {
            let layers_match = self.layers().iter().all(|layer| {
                match theme.layers.iter().find(|it| it.layer == layer.id()) {
                    None => !layer.is_visible,
                    Some(kept) => {
                        kept.is_visible == layer.is_visible
                            && kept.opacity == layer.opacity
                            && (kept.style.is_none() || kept.style == style_of(&layer.data))
                    }
                }
            });
            let groups_match = (theme.groups.iter()).all(|(group, is_visible)| {
                self.group(*group)
                    .is_none_or(|group| group.is_visible() == *is_visible)
            });
            layers_match && groups_match
        };
        let theme = self.themes.iter().find(|theme| matches(theme))?;
        Some(&theme.name)
    }

    /// A name for a new theme that no other theme has: "Theme 1", "Theme 2"...
    pub fn new_theme_name(&self) -> String {
        let is_taken = |name: &str| self.themes.iter().any(|theme| theme.name == name);
        (1..)
            .map(|number| format!("Theme {number}"))
            .find(|name| !is_taken(name))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{Listed, MoveTo, RasterLayer};
    use crate::raster::RasterInfo;
    use crate::style::{Channel, Rule};

    fn raster(band: usize) -> LayerData {
        let info = RasterInfo {
            path: "map.tif".into(),
            layer: None,
            format: "GeoTIFF",
            file_size: 0,
            width: 1,
            height: 1,
            bands: Vec::new(),
            opacity_band: None,
            has_mask: false,
            compression: None,
            crs: None,
            placement: None,
        };
        LayerData::Raster(Box::new(RasterLayer {
            info,
            style: Style::grey(Channel::new(band, Rule::USUAL)),
            live: None,
        }))
    }

    fn band(map: &Map, layer: LayerId) -> usize {
        match &map.layer(layer).unwrap().data {
            LayerData::Raster(raster) => raster.style.channels()[0].band,
            _ => unreachable!("made as a raster"),
        }
    }

    #[test]
    fn a_theme_brings_back_what_is_shown_with_its_opacity_and_style_and_hides_a_layer_added_after_it()
     {
        let mut map = Map::default();
        let low = map.add("low", raster(1));
        let high = map.add("high", raster(1));
        let group = map.add_group("Group");
        map.layer_mut(high).unwrap().opacity = 0.5;
        map.save_theme("Both");
        assert_eq!(map.theme_in_use(), Some("Both"));
        map.layer_mut(high).unwrap().is_visible = false;
        map.show_group(group, false);
        if let LayerData::Raster(raster) = &mut map.layer_mut(low).unwrap().data {
            raster.style = Style::grey(Channel::new(2, Rule::USUAL));
        }
        map.save_theme("Low");
        assert_eq!(map.theme_in_use(), Some("Low"));
        let added = map.add("added", raster(1));
        assert_eq!(map.theme_in_use(), None);

        let to_give = map.use_theme("Both");
        assert_eq!(map.theme_in_use(), None, "the styles are not given yet");
        assert!(map.layer(high).unwrap().is_visible);
        assert!(!map.layer(added).unwrap().is_visible);
        assert!(map.group(group).unwrap().is_visible());
        assert_eq!(map.layer(high).unwrap().opacity, 0.5);
        let [(layer, Styled::Raster(style))] = &to_give[..] else {
            panic!("{to_give:?}");
        };
        assert_eq!((*layer, style.channels()[0].band), (low, 1));
        if let LayerData::Raster(raster) = &mut map.layer_mut(low).unwrap().data {
            raster.style = (**style).clone();
        }
        assert_eq!(map.theme_in_use(), Some("Both"));

        assert!(map.use_theme("Low").len() == 1);
        assert!(!map.layer(high).unwrap().is_visible);
        assert!(!map.group(group).unwrap().is_visible());
        assert_eq!(band(&map, low), 1, "the style is the caller's to give");
    }

    #[test]
    fn a_view_shows_the_map_as_a_theme_does_for_a_while_and_then_as_it_was() {
        let mut map = Map::default();
        let low = map.add("low", raster(1));
        let high = map.add("high", raster(1));
        let group = map.add_group("Group");
        let outside = map.add_group("Outside");
        assert!(map.move_row(Listed::Layer(low), MoveTo::Into(group)));
        map.layer_mut(high).unwrap().opacity = 0.5;
        map.show_group(group, false);
        map.save_theme("Hidden low");
        map.show_group(group, true);
        map.show_group(outside, false);
        map.layer_mut(high).unwrap().opacity = 0.75;
        let added = map.add("added", raster(1));
        map.set_themes(vec![Theme {
            groups: vec![(group, false)],
            ..map.themes()[0].clone()
        }]);
        let now = map.showing();

        let themed = map.showing_of("Hidden low").unwrap();
        let before = map.show_as(&themed);
        assert_eq!(before, now);
        assert!(map.layer(low).unwrap().is_in_hidden_group());
        assert_eq!(map.layer(high).unwrap().opacity, 0.5);
        assert!(
            !map.layer(added).unwrap().is_visible,
            "the theme does not know it"
        );
        assert!(
            !map.group(outside).unwrap().is_visible(),
            "the theme does not name it"
        );

        map.show_as(&before);
        assert_eq!(map.showing(), now);
        assert!(!map.layer(low).unwrap().is_in_hidden_group());
        assert!(map.layer(added).unwrap().is_visible);
        assert_eq!(map.layer(high).unwrap().opacity, 0.75);
        assert!(map.showing_of("No such theme").is_none());
    }

    #[test]
    fn a_layer_that_takes_the_place_of_another_is_shown_by_themes_as_the_other_was() {
        let mut map = Map::default();
        let missing = map.add("missing", raster(1));
        map.layer_mut(missing).unwrap().opacity = 0.25;
        map.save_theme("Quarter");
        let found = map.add("found", raster(1));
        map.replace_source(missing, found);
        map.remove(missing);
        map.use_theme("Quarter");
        assert!(map.layer(found).unwrap().is_visible);
        assert_eq!(map.layer(found).unwrap().opacity, 0.25);
    }

    #[test]
    fn themes_are_updated_renamed_and_deleted_by_their_names() {
        let mut map = Map::default();
        let layer = map.add("layer", raster(1));
        assert_eq!(map.new_theme_name(), "Theme 1");
        map.save_theme("Theme 1");
        map.save_theme("Other");
        assert_eq!(map.new_theme_name(), "Theme 2");
        map.layer_mut(layer).unwrap().opacity = 0.25;
        map.save_theme("Other");
        assert_eq!(map.themes().len(), 2);
        assert_eq!(map.theme_in_use(), Some("Other"));
        assert!(!map.rename_theme("Other", "Theme 1"));
        assert!(map.rename_theme("Other", "Quarter"));
        assert!(map.rename_theme("Quarter", "Quarter"));
        map.remove_theme("Theme 1");
        let names: Vec<&str> = map.themes().iter().map(|it| it.name.as_str()).collect();
        assert_eq!(names, ["Quarter"]);
        // A layer that is gone is left out of what it brings back.
        map.remove(layer);
        assert!(map.use_theme("Quarter").is_empty());
    }
}
