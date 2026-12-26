//! The layouts of projects, which the window keeps until its designer makes them.

use super::bookmarks::{toggle_panel, type_name};
use super::groups::open_three;
use super::themes::{new_theme, open_themes};
use super::*;
use geotiffy_core::{
    ItemContent, LegendItem, MapItem, MapPlace, Page, PageItem, PrintLayout, ProjectLayout,
};

/// A page with a map of the bookmark Hills in the theme All, and its legend, which leaves out the layers at these places.
fn site(left_out: Vec<usize>) -> ProjectLayout {
    let item = |content| PageItem {
        x: 10.0,
        y: 10.0,
        width: 100.0,
        height: 100.0,
        frame: None,
        background: None,
        content,
    };
    PrintLayout {
        name: "Site".into(),
        page: Page::default(),
        atlas: None,
        items: vec![
            item(ItemContent::Map(MapItem {
                name: "Main".into(),
                place: MapPlace::Bookmark("Hills".into()),
                theme: Some("All".into()),
                scale: None,
                follows: None,
                marks: None,
                grid: None,
            })),
            item(ItemContent::Legend(LegendItem {
                map: "Main".into(),
                title: "Legend".into(),
                columns: 1,
                left_out,
            })),
        ],
    }
}

fn left_out<L: Clone>(layout: &PrintLayout<L>) -> Vec<L> {
    let legend = layout.items.iter().find_map(|item| match &item.content {
        ItemContent::Legend(legend) => Some(legend.left_out.clone()),
        _ => None,
    });
    legend.unwrap()
}

fn layer_id(window: &mut Window, name: &str) -> LayerId {
    let mut layers = app(window).map.layers().iter();
    layers.find(|layer| layer.name == name).unwrap().id()
}

#[test]
fn the_window_keeps_the_layouts_of_a_project_and_follows_removed_layers_and_renamed_bookmarks_and_themes()
 {
    let (folder, mut window) = open_three();
    toggle_panel(&mut window);
    click(&mut window, "Add a bookmark");
    type_name(&mut window, "Hills");
    toggle_panel(&mut window);
    open_themes(&mut window);
    new_theme(&mut window, "All");
    let context = window.ctx.clone();
    let file = folder.path().join("site.geotiffy");
    let chosen = file.clone();
    app(&mut window).save_project_with(None, &context, move || Ok(Some((chosen, false))));
    wait(&mut window, "the project", is_quiet);
    // The layers from the top are high, middle and low: the legend leaves out middle and low.
    let mut project = Project::load(&file).unwrap();
    project.arranged.layouts = vec![site(vec![1, 2])];
    project.save(&file, true).unwrap();

    app(&mut window).leave(Leaving::New, &context);
    window.run_steps(2);
    app(&mut window).waiting.push_back(file.clone());
    wait(&mut window, "the project", is_quiet);
    let (middle, low) = (
        layer_id(&mut window, "middle"),
        layer_id(&mut window, "low"),
    );
    let layouts = &app(&mut window).layouts;
    assert_eq!(layouts.len(), 1);
    assert_eq!(left_out(&layouts[0]), [middle, low]);
    assert!(!app(&mut window).project_has_changes());

    // Renamed, the bookmark and the theme are still those of the map item.
    toggle_panel(&mut window);
    click(&mut window, "More for the bookmark Hills");
    click(&mut window, "Rename");
    type_name(&mut window, "Valley");
    toggle_panel(&mut window);
    click(&mut window, "More for the theme All");
    click(&mut window, "Rename");
    type_name(&mut window, "Lines");
    // Removed, middle leaves the legend, and low is the second layer from the top.
    app(&mut window).remove(middle);
    window.run_steps(2);
    let chosen = file.clone();
    app(&mut window).save_project_with(None, &context, move || Ok(Some((chosen, true))));
    wait(&mut window, "the project", is_quiet);
    let saved = Project::load(&file).unwrap().arranged.layouts;
    assert_eq!(saved.len(), 1);
    assert_eq!(left_out(&saved[0]), [1]);
    let map = saved[0].map_item("Main").unwrap();
    assert_eq!(map.place, MapPlace::Bookmark("Valley".into()));
    assert_eq!(map.theme.as_deref(), Some("Lines"));
    // A new map has none.
    app(&mut window).leave(Leaving::New, &context);
    window.run_steps(2);
    assert!(app(&mut window).layouts.is_empty());
}
