//! Drawing on the large photo of a finding: arrows, circles, text, and boxes that hide what nobody else is to see. The
//! engine keeps the marks beside the photo and puts them onto its pixels, so what is seen here is what a report shows.

use std::path::Path;

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, vec2};
use geotiffy_core::{
    MOST_MARK_TEXT, MOST_MARKS, MarkColour, MarkKind, PhotoMark, Picture, Which, draw_marks,
    keep_marks, photo_marks,
};

use super::super::decorating::name_list;
use super::super::jobs::Job;
use super::super::layers::{Action, note, warning};
use super::super::panels::{name, name_field};
use super::photos::texture;

/// A drag shorter than this, in points, draws nothing: it was a click.
const SHORTEST: f32 = 4.0;

/// So many changes to the marks of a photo can be taken back.
const MOST_UNDONE: usize = 50;

/// The photo as it was read, and its marks, or why they cannot be read.
pub(super) type Read = (Picture, Result<Vec<PhotoMark>, String>);

pub(super) struct Marking {
    /// The photo without any mark, onto which they are drawn anew after each change.
    plain: Picture,
    texture: TextureHandle,
    marks: Vec<PhotoMark>,
    /// Why the file of marks cannot be read, until marks are kept anew.
    unread: Option<String>,
    tool: Option<MarkKind>,
    colour: MarkColour,
    words: String,
    /// From where to where the pointer has been dragged, as fractions of the picture.
    dragged: Option<((f64, f64), (f64, f64))>,
    chosen: Option<usize>,
    /// The marks before each change, the last change last.
    earlier: Vec<Vec<PhotoMark>>,
    problem: Option<String>,
    pub(super) saving: Option<Job<Result<Option<String>, String>>>,
    said: Option<String>,
}

fn title(kind: MarkKind) -> &'static str {
    match kind {
        MarkKind::Arrow => "Arrow",
        MarkKind::Circle => "Circle",
        MarkKind::Text => "Text",
        MarkKind::Blur => "Blur",
    }
}

fn colour_name(colour: MarkColour) -> &'static str {
    match colour {
        MarkColour::Red => "Red",
        MarkColour::Yellow => "Yellow",
        MarkColour::White => "White",
        MarkColour::Black => "Black",
    }
}

fn drawn(context: &egui::Context, plain: &Picture, marks: &[PhotoMark]) -> TextureHandle {
    let mut picture = plain.clone();
    draw_marks(&mut picture, marks, Which::All);
    texture(context, &picture)
}

impl Marking {
    pub(super) fn new(context: &egui::Context, (plain, marks): Read) -> Self {
        let (marks, unread) = match marks {
            Ok(marks) => (marks, None),
            Err(problem) => (Vec::new(), Some(problem)),
        };
        Marking {
            texture: drawn(context, &plain, &marks),
            plain,
            marks,
            unread,
            tool: None,
            colour: MarkColour::default(),
            words: String::new(),
            dragged: None,
            chosen: None,
            earlier: Vec::new(),
            problem: None,
            saving: None,
            said: None,
        }
    }

    /// Keeps other marks for the photo, and shows it with them. What the engine refuses is said, and nothing changes.
    fn keep(&mut self, context: &egui::Context, photo: &Path, marks: &[PhotoMark]) -> bool {
        match keep_marks(photo, marks).and_then(|()| photo_marks(photo)) {
            Ok(kept) => {
                self.marks = kept;
                self.texture = drawn(context, &self.plain, &self.marks);
                (self.chosen, self.problem, self.unread, self.said) = (None, None, None, None);
                true
            }
            Err(error) => {
                self.problem = Some(format!("{error}."));
                false
            }
        }
    }

    fn change(&mut self, context: &egui::Context, photo: &Path, marks: Vec<PhotoMark>) -> bool {
        let before = self.marks.clone();
        let is_kept = self.keep(context, photo, &marks);
        if is_kept {
            self.earlier.push(before);
            if self.earlier.len() > MOST_UNDONE {
                self.earlier.remove(0);
            }
        }
        is_kept
    }

    fn add(&mut self, context: &egui::Context, photo: &Path, mark: PhotoMark) -> bool {
        if self.marks.len() >= MOST_MARKS {
            self.problem = Some(format!("A photo has at most {MOST_MARKS} marks."));
            return false;
        }
        let mut marks = self.marks.clone();
        marks.push(mark);
        self.change(context, photo, marks)
    }

    /// The tools above the photo, and the photo to draw on. Says whether its marks changed.
    pub(super) fn show(&mut self, ui: &mut Ui, photo: &Path, actions: &mut Vec<Action>) -> bool {
        let context = ui.ctx().clone();
        if let Some(result) = self.saving.as_ref().and_then(Job::result) {
            self.saving = None;
            match result {
                Some(Ok(said)) => self.said = said,
                Some(Err(problem)) => self.problem = Some(problem),
                None => self.problem = Some("The copy could not be saved.".to_owned()),
            }
        }
        let mut changed = false;
        if let Some(unread) = &self.unread {
            warning(
                ui,
                &format!(
                    "{unread}. The photo is shown without them, and a new mark takes their place."
                ),
            );
        }
        ui.horizontal_wrapped(|ui| {
            for kind in MarkKind::ALL {
                let about = match kind {
                    MarkKind::Arrow => "Drag on the photo from the tail of the arrow to its tip",
                    MarkKind::Circle => "Drag on the photo from one corner of the circle or oval to the other",
                    MarkKind::Text => "Type the words, then click on the photo where they begin",
                    MarkKind::Blur => {
                        "Drag on the photo over what nobody else is to see, such as a face, a number plate or a sign. It is hidden for good in the report, in a saved copy and in a pack to share; the photo itself is not changed"
                    }
                };
                let is_on = self.tool == Some(kind);
                let button = ui.selectable_label(is_on, title(kind)).on_hover_text(about);
                if button.clicked() {
                    self.tool = (!is_on).then_some(kind);
                    (self.dragged, self.problem) = (None, None);
                }
            }
            ui.label("Colour:");
            let list = egui::ComboBox::from_id_salt("colour of the marks")
                .selected_text(colour_name(self.colour))
                .show_ui(ui, |ui| {
                    for each in MarkColour::ALL {
                        ui.selectable_value(&mut self.colour, each, colour_name(each));
                    }
                });
            name_list(&list.response, "Colour of the marks");
            let undo = ui
                .add_enabled(!self.earlier.is_empty(), egui::Button::new("Undo"))
                .on_hover_text("Takes back the last change to the marks of this photo");
            name(&undo, "Undo on the photo");
            if undo.clicked()
                && let Some(before) = self.earlier.pop()
            {
                match self.keep(&context, photo, &before) {
                    true => changed = true,
                    false => self.earlier.push(before),
                }
            }
            let save = ui
                .add_enabled(self.saving.is_none(), egui::Button::new("Save a copy"))
                .on_hover_text(
                    "Saves the photo with its marks as a picture of its own, to send to somebody. It holds pixels and nothing else: not where the photo was taken, nor when or with what",
                );
            name(&save, "Save a copy with the marks");
            if save.clicked() {
                self.said = None;
                actions.push(Action::SaveMarkedPhoto(photo.to_owned()));
            }
        });
        if self.tool == Some(MarkKind::Text) {
            ui.horizontal(|ui| {
                ui.label("Words:");
                let edit = egui::TextEdit::singleline(&mut self.words)
                    .char_limit(MOST_MARK_TEXT)
                    .hint_text("What it says");
                let edit = ui.add(edit);
                name_field(&edit, "Words on the photo", &self.words);
            });
        }
        match self.tool {
            Some(MarkKind::Text) => note(ui, "Click on the photo where the words begin."),
            Some(MarkKind::Blur) => note(ui, "Drag over what is to be hidden."),
            Some(_) => note(ui, "Drag on the photo."),
            None => {}
        }
        if !self.marks.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label("Marks:");
                for (at, mark) in self.marks.iter().enumerate() {
                    let text = format!("{} {}", at + 1, mark.kind.name());
                    let is_chosen = self.chosen == Some(at);
                    let about = match mark.kind {
                        MarkKind::Text => mark.words.as_str(),
                        _ => "Click to choose it, and then take it away",
                    };
                    let button = ui.selectable_label(is_chosen, text).on_hover_text(about);
                    name(&button, &format!("Mark {}: {}", at + 1, mark.kind.name()));
                    if button.clicked() {
                        self.chosen = (!is_chosen).then_some(at);
                    }
                }
                let away = ui
                    .add_enabled(self.chosen.is_some(), egui::Button::new("Take away"))
                    .on_hover_text("Takes the chosen mark from the photo");
                name(&away, "Take the mark away");
                if away.clicked()
                    && let Some(chosen) = self.chosen
                {
                    let mut marks = self.marks.clone();
                    marks.remove(chosen);
                    changed |= self.change(&context, photo, marks);
                }
            });
        }
        if let Some(problem) = &self.problem {
            warning(ui, problem);
        }
        if let Some(said) = &self.said {
            note(ui, said);
        }
        changed | self.show_photo(ui, photo)
    }

    /// The photo with its marks, which the pointer draws on with a tool.
    fn show_photo(&mut self, ui: &mut Ui, photo: &Path) -> bool {
        let context = ui.ctx().clone();
        let room = ui.available_size().max(vec2(160.0, 120.0));
        let size = self.texture.resolution_vec2();
        let fits = (room.x / size.x).min(room.y / size.y).min(1.0);
        let image = egui::Image::new((self.texture.id(), size * fits));
        // A tool that is dragged takes no clicks: the drag then begins with the press, and goes on when the pointer leaves the window.
        let sense = match self.tool {
            Some(MarkKind::Text) => Sense::click(),
            Some(_) => Sense::drag(),
            None => Sense::hover(),
        };
        let response = ui.add(image.sense(sense));
        if self.tool.is_some() {
            name(&response, "Photo to draw on");
        }
        let shown = response.rect;
        let place = |at: Pos2| {
            let across = (at.x - shown.left()) / shown.width().max(1.0);
            let down = (at.y - shown.top()) / shown.height().max(1.0);
            (
                f64::from(across.clamp(0.0, 1.0)),
                f64::from(down.clamp(0.0, 1.0)),
            )
        };
        let on_screen = |(across, down): (f64, f64)| {
            shown.min + vec2(across as f32 * shown.width(), down as f32 * shown.height())
        };
        let mut new = None;
        match self.tool {
            Some(MarkKind::Text) => {
                if response.clicked()
                    && let Some(at) = response.interact_pointer_pos()
                {
                    match self.words.trim().is_empty() {
                        true => self.problem = Some("Type the words first.".to_owned()),
                        false => {
                            new = Some(PhotoMark {
                                kind: MarkKind::Text,
                                from: place(at),
                                to: None,
                                words: self.words.clone(),
                                colour: self.colour,
                            })
                        }
                    }
                }
            }
            // A press that hardly moves draws nothing.
            Some(kind) => {
                if response.drag_started()
                    && let Some(from) = ui.input(|input| input.pointer.press_origin())
                {
                    self.dragged = Some((place(from), place(from)));
                }
                // Not the response's own place of the pointer, which it loses while the pointer is outside the window.
                let pointer = ui.input(|input| input.pointer.interact_pos());
                if let (Some(dragged), Some(at)) = (&mut self.dragged, pointer)
                    && (response.dragged() || response.drag_stopped())
                {
                    dragged.1 = place(at);
                }
                if response.drag_stopped()
                    && let Some((from, to)) = self.dragged.take()
                    && on_screen(from).distance(on_screen(to)) >= SHORTEST
                {
                    new = Some(PhotoMark {
                        kind,
                        from,
                        to: Some(to),
                        words: String::new(),
                        colour: self.colour,
                    });
                }
            }
            None => {}
        }
        let painter = ui.painter_at(shown);
        let [red, green, blue] = self.colour.rgb();
        let stroke = Stroke::new(2.0, Color32::from_rgb(red, green, blue));
        if let (Some(kind), Some((from, to))) = (self.tool, self.dragged) {
            let (from, to) = (on_screen(from), on_screen(to));
            match kind {
                MarkKind::Arrow => painter.arrow(from, to - from, stroke),
                MarkKind::Circle => {
                    let around = Rect::from_two_pos(from, to);
                    let oval =
                        egui::Shape::ellipse_stroke(around.center(), around.size() / 2.0, stroke);
                    painter.add(oval);
                }
                _ => {
                    let over = Rect::from_two_pos(from, to);
                    let edge = Stroke::new(1.0, Color32::WHITE);
                    painter.rect(
                        over,
                        0.0,
                        Color32::from_black_alpha(110),
                        edge,
                        StrokeKind::Inside,
                    );
                }
            }
        }
        if let Some(mark) = self.chosen.and_then(|chosen| self.marks.get(chosen)) {
            let around = match mark.to {
                Some(to) => Rect::from_two_pos(on_screen(mark.from), on_screen(to)).expand(4.0),
                None => Rect::from_center_size(on_screen(mark.from), vec2(12.0, 12.0)),
            };
            painter.rect_stroke(
                around,
                2.0,
                Stroke::new(3.0, Color32::BLACK),
                StrokeKind::Outside,
            );
            painter.rect_stroke(
                around,
                2.0,
                Stroke::new(1.5, Color32::WHITE),
                StrokeKind::Outside,
            );
        }
        match new {
            Some(mark) => self.add(&context, photo, mark),
            None => false,
        }
    }
}

/// The name that a copy of a photo with its marks is offered under: `crack-marked.jpg` for `crack.jpg`.
pub fn marked_name(photo: &Path) -> String {
    let stem = photo.file_stem().unwrap_or_default().to_string_lossy();
    format!("{stem}-marked.jpg")
}
