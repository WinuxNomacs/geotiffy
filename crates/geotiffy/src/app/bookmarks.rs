//! The panel "Bookmarks": places that a view showed, kept under names in the project, to go back to.

use eframe::egui::{self, Id, RichText, Ui};
use geotiffy_core::Bookmark;

use super::App;
use super::panels::{name, name_field};
use super::view::View;

/// As many as a project keeps.
const MOST: usize = 1000;

/// The bookmark being renamed, and its new name as typed.
pub type BookmarkRenaming = Option<(String, String)>;

impl App {
    /// What the view in use shows now, under a name.
    fn bookmark_here(&self, name: String) -> Option<Bookmark> {
        let (area, camera) = match &self.here.scene {
            Some(scene) => (scene.seen_area(), Some(scene.camera)),
            None => (self.here.view?.area(self.here.canvas), None),
        };
        Some(Bookmark {
            name,
            area,
            crs: self.map.crs().cloned(),
            camera,
        })
    }

    fn new_bookmark_name(&self) -> String {
        let is_taken = |name: &str| self.bookmarks.iter().any(|it| it.name == name);
        (1..)
            .map(|number| format!("Bookmark {number}"))
            .find(|name| !is_taken(name))
            .unwrap_or_default()
    }

    /// Shows the place of a bookmark in the view in use: in 2D its rectangle, in 3D its camera, or else its rectangle from
    /// the same direction.
    pub(super) fn go_to_bookmark(&mut self, bookmark: &str) {
        let Some(bookmark) = self.bookmarks.iter().find(|it| it.name == bookmark) else {
            return;
        };
        let crs = self.map.crs();
        let placed = match &self.here.scene {
            Some(_) => {
                (bookmark.camera_in(crs)).and_then(|camera| Ok((bookmark.area_in(crs)?, camera)))
            }
            None => bookmark.area_in(crs).map(|area| (area, None)),
        };
        let (area, camera) = match placed {
            Ok(placed) => placed,
            Err(error) => return self.messages.push(format!("Cannot go there: {error}.")),
        };
        match &mut self.here.scene {
            Some(scene) => match camera {
                Some(camera) => scene.place_camera(camera),
                None => scene.look_at(&area),
            },
            None => {
                let size = self.here.canvas.size();
                let across = area.width() / f64::from(size.x.max(1.0));
                let down = area.height() / f64::from(size.y.max(1.0));
                self.here.view = Some(View {
                    centre: area.centre(),
                    scale: across.max(down),
                });
            }
        }
    }

    /// The places kept, each with a menu to update, rename or delete it, and a button to keep another.
    pub(super) fn show_bookmarks(&mut self, ui: &mut Ui) {
        if self.bookmarks.is_empty() {
            let text =
                "None yet. A bookmark keeps the place that the view in use shows, to go back to.";
            ui.add(egui::Label::new(RichText::new(text).weak().small()).wrap());
        }
        let names: Vec<String> = self.bookmarks.iter().map(|it| it.name.clone()).collect();
        let mut chosen = None;
        for bookmark in names {
            ui.horizontal(|ui| {
                if let Some((_, text)) =
                    (self.bookmark_renaming.as_mut()).filter(|(old, _)| *old == bookmark)
                {
                    let edit =
                        egui::TextEdit::singleline(text).id(Id::unique(("bookmark", &bookmark)));
                    let edit = ui.add(edit);
                    name_field(&edit, &format!("New name of {bookmark}"), text);
                    if edit.lost_focus() {
                        let is_given_up = ui.input(|input| input.key_pressed(egui::Key::Escape));
                        let new = text.trim().to_owned();
                        let is_taken = (self.bookmarks.iter())
                            .any(|other| other.name == new && other.name != bookmark);
                        if !is_given_up
                            && !new.is_empty()
                            && !is_taken
                            && let Some(kept) =
                                self.bookmarks.iter_mut().find(|it| it.name == bookmark)
                        {
                            // The map items of the layouts that show it follow it.
                            for layout in &mut self.layouts {
                                layout.rename_bookmark(&bookmark, &new);
                            }
                            kept.name = new;
                        }
                        self.bookmark_renaming = None;
                    } else if !edit.has_focus() {
                        edit.request_focus();
                    }
                    return;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let menu = ui.menu_button("...", |ui| {
                        let update = ui
                            .button("Update")
                            .on_hover_text("Keeps in it the place that the view in use shows now");
                        if update.clicked() {
                            if let Some(now) = self.bookmark_here(bookmark.clone())
                                && let Some(kept) =
                                    self.bookmarks.iter_mut().find(|it| it.name == bookmark)
                            {
                                *kept = now;
                            }
                            ui.close();
                        }
                        if ui.button("Rename").clicked() {
                            self.bookmark_renaming = Some((bookmark.clone(), bookmark.clone()));
                            ui.close();
                        }
                        if ui.button("Delete").clicked() {
                            self.bookmarks.retain(|it| it.name != bookmark);
                            ui.close();
                        }
                    });
                    name(&menu.response, &format!("More for the bookmark {bookmark}"));
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let go = ui.selectable_label(false, &bookmark);
                        name(&go, &format!("Bookmark {bookmark}"));
                        if go
                            .on_hover_text("Shows this place in the view in use")
                            .clicked()
                        {
                            chosen = Some(bookmark.clone());
                        }
                    });
                });
            });
        }
        if let Some(chosen) = chosen {
            self.go_to_bookmark(&chosen);
        }
        let can_add =
            self.bookmarks.len() < MOST && (self.here.view.is_some() || self.here.scene.is_some());
        let add = ui
            .add_enabled(can_add, egui::Button::new("Add"))
            .on_hover_text("Keeps the place that the view in use shows, under a name");
        name(&add, "Add a bookmark");
        if add.clicked()
            && let Some(bookmark) = self.bookmark_here(self.new_bookmark_name())
        {
            self.bookmark_renaming = Some((bookmark.name.clone(), bookmark.name.clone()));
            self.bookmarks.push(bookmark);
        }
    }
}
