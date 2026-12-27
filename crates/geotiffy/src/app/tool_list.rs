//! A list of tools to choose from, under headings, with a field that finds them by their names and by the words people use for them.

use crate::app::keyboard::Following;
use eframe::egui::{
    self, Align, ComboBox, Key, Layout, Modifiers, PopupCloseBehavior, RichText, ScrollArea, Ui,
};

use super::panels::name_field;
use super::styling::labelled;

/// A tool as the list shows it.
pub struct Entry<T> {
    pub tool: T,
    pub name: &'static str,
    pub heading: &'static str,
    /// What else people call it, or look for when it is what they need.
    pub words: &'static str,
    /// The list that has it, when that is another one. It is then only found by a search.
    pub inside: Option<&'static str>,
    /// What it needs that is not there. It is then only found by a search, and cannot be chosen.
    pub needs: Option<&'static str>,
}

#[derive(Default)]
pub struct ToolList {
    text: String,
    /// Which of the tools shown Enter chooses.
    marked: usize,
    was_open: bool,
}

impl ToolList {
    /// The list behind a label. Returns the tool that is chosen from it.
    pub fn show<T: Copy + PartialEq>(
        &mut self,
        ui: &mut Ui,
        label: &str,
        chosen: T,
        entries: &[Entry<T>],
    ) -> Option<T> {
        let is_chosen = |entry: &&Entry<T>| entry.tool == chosen;
        let name = entries.iter().find(is_chosen).map_or("", |it| it.name);
        // It opens below its label, down to the bottom of the window.
        let below = ui.ctx().content_rect().bottom() - ui.cursor().top() - 90.0;
        let height = below.clamp(160.0, 760.0);
        let mut picked = None;
        let mut is_open = false;
        labelled(ui, label, |ui, label| {
            let list = ComboBox::from_id_salt(label)
                .selected_text(name)
                .width(ui.available_width())
                .truncate()
                // The tools scroll inside it, below the field.
                .height(height + 60.0)
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .show_ui(ui, |ui| {
                    is_open = true;
                    picked = self.show_inside(ui, chosen, entries, height);
                });
            list.response.labelled_by(label);
        });
        self.was_open = is_open;
        picked
    }

    fn show_inside<T: Copy + PartialEq>(
        &mut self,
        ui: &mut Ui,
        chosen: T,
        entries: &[Entry<T>],
        height: f32,
    ) -> Option<T> {
        let opens = !self.was_open;
        let mut has_moved = opens;
        if opens {
            self.text.clear();
        }
        // The key that opened the list is still pressed in its first frame.
        let pressed =
            |key: Key| !opens && ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let (up, down) = (pressed(Key::ArrowUp), pressed(Key::ArrowDown));
        let is_entered = pressed(Key::Enter);
        let field = egui::TextEdit::singleline(&mut self.text)
            .hint_text("Search, as volume or slope")
            .desired_width(f32::INFINITY);
        let field = ui.add(field);
        name_field(&field, "Search the tools", &self.text);
        if opens {
            field.request_focus();
        }

        let found = find(entries, &self.text);
        let usable = found.iter().filter(|entry| entry.needs.is_none()).count();
        if opens {
            let place = found.iter().position(|entry| entry.tool == chosen);
            self.marked = place.unwrap_or(0);
        } else if field.changed() {
            self.marked = 0;
            has_moved = true;
        }
        if up || down {
            self.marked = match up {
                true => self.marked.saturating_sub(1),
                false => self.marked + 1,
            };
            has_moved = true;
        }
        self.marked = self.marked.min(usable.saturating_sub(1));
        let mut picked = None;
        if is_entered && usable > 0 {
            picked = Some(found[self.marked].tool);
        }

        let is_searching = !self.text.trim().is_empty();
        ScrollArea::vertical()
            .max_height(height)
            .show_following(ui, |ui| {
                ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                    if found.is_empty() {
                        ui.weak(
                            "No tool is found by that. Try another word, such as height or area.",
                        );
                    }
                    let mut heading = "";
                    for (place, entry) in found.iter().enumerate() {
                        if !is_searching && entry.heading != heading {
                            heading = entry.heading;
                            ui.add_space(if place > 0 { 6.0 } else { 0.0 });
                            ui.label(RichText::new(heading).weak().small());
                        }
                        // Said once, above those that need it.
                        if let Some(needs) = entry.needs
                            && (place == 0 || found[place - 1].needs != entry.needs)
                        {
                            ui.add_space(if place > 0 { 6.0 } else { 0.0 });
                            ui.label(RichText::new(needs).weak().small());
                        }
                        let is_marked = place == self.marked && entry.needs.is_none();
                        let mut button = egui::Button::selectable(is_marked, entry.name);
                        if let Some(list) = entry.inside {
                            button = button.right_text(RichText::new(list).weak().small());
                        }
                        let button = ui.add_enabled(entry.needs.is_none(), button);
                        button.widget_info(|| {
                            let is_enabled = entry.needs.is_none();
                            let role = egui::Role::Button;
                            egui::WidgetInfo::selected(role, is_enabled, is_marked, entry.name)
                        });
                        if is_marked && has_moved {
                            button.scroll_to_me(None);
                        }
                        if button.clicked() {
                            picked = Some(entry.tool);
                        }
                    }
                });
            });
        if picked.is_some() {
            ui.close();
        }
        picked
    }
}

/// The tools that a text finds, the best first: all that can be used now without a text.
pub fn find<'a, T>(entries: &'a [Entry<T>], text: &str) -> Vec<&'a Entry<T>> {
    let text = text.trim().to_lowercase();
    if text.is_empty() {
        let is_here = |entry: &&Entry<T>| entry.inside.is_none() && entry.needs.is_none();
        return entries.iter().filter(is_here).collect();
    }
    let rank = |entry: &Entry<T>| {
        let name = entry.name.to_lowercase();
        let begins = |words: &str, part: &str| {
            let mut words = words.split_whitespace();
            words.any(|word| word.starts_with(part))
        };
        let mut parts = text.split_whitespace();
        let rank = if name.starts_with(&text) {
            0
        } else if parts.clone().all(|part| begins(&name, part)) {
            1
        } else if parts.all(|part| name.contains(part) || begins(entry.words, part)) {
            2
        } else {
            return None;
        };
        // What cannot be used comes last.
        Some((entry.needs.is_some(), rank))
    };
    let mut found: Vec<_> = (entries.iter())
        .filter_map(|entry| Some((rank(entry)?, entry)))
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, entry)| entry).collect()
}
