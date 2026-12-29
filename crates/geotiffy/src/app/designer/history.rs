//! Undo and redo on the page "Layouts": the layout as it was before each change. A change that goes on over several frames,
//! a drag or typing in a field, is one step, kept once it ends.

use geotiffy_core::{LayerId, PrintLayout};

/// The most steps kept each way.
pub const MOST_STEPS: usize = 100;

#[derive(Default)]
pub struct History {
    undone: Vec<PrintLayout>,
    redone: Vec<PrintLayout>,
    /// The layout as it was when a change that is still going on began.
    pending: Option<PrintLayout>,
}

impl History {
    pub fn can_undo(&self) -> bool {
        !self.undone.is_empty() || self.pending.is_some()
    }

    pub fn can_redo(&self) -> bool {
        !self.redone.is_empty() && self.pending.is_none()
    }

    /// Follows a frame: `before` is the layout as the frame began, `now` as it ends, and `is_going_on` whether a drag or a
    /// field may change it further.
    pub fn follow(&mut self, before: &PrintLayout, now: &PrintLayout, is_going_on: bool) {
        if before != now && self.pending.is_none() {
            self.pending = Some(before.clone());
        }
        if !is_going_on {
            self.settle(now);
        }
    }

    /// Keeps the change that was going on as a step, unless it came back to where it began.
    fn settle(&mut self, now: &PrintLayout) {
        if let Some(before) = self.pending.take()
            && before != *now
        {
            self.undone.push(before);
            if self.undone.len() > MOST_STEPS {
                self.undone.remove(0);
            }
            self.redone.clear();
        }
    }

    /// Names the layers of every step another way.
    pub fn replace_layer(&mut self, replace: impl Fn(LayerId) -> Option<LayerId> + Copy) {
        let steps = self.undone.iter_mut().chain(&mut self.redone);
        for step in steps.chain(&mut self.pending) {
            *step = step.clone().with_layers(replace);
        }
    }

    /// The layout before the last step, if there is one.
    pub fn undo(&mut self, now: &mut PrintLayout) {
        self.settle(now);
        if let Some(before) = self.undone.pop() {
            self.redone.push(std::mem::replace(now, before));
        }
    }

    pub fn redo(&mut self, now: &mut PrintLayout) {
        self.settle(now);
        if let Some(after) = self.redone.pop() {
            self.undone.push(std::mem::replace(now, after));
        }
    }
}

#[cfg(test)]
mod tests {
    use geotiffy_core::Page;

    use super::*;

    fn layout(margin: f64) -> PrintLayout {
        PrintLayout {
            name: "Page".into(),
            page: Page {
                margin,
                ..Page::default()
            },
            atlas: None,
            items: Vec::new(),
        }
    }

    #[test]
    fn a_change_over_several_frames_is_one_step_and_a_new_change_forgets_what_was_undone() {
        let mut history = History::default();
        let mut now = layout(10.0);
        // A drag over three frames.
        for margin in [11.0, 12.0, 13.0] {
            let before = now.clone();
            now.page.margin = margin;
            history.follow(&before, &now, true);
        }
        history.follow(&now.clone(), &now, false);
        assert!(history.can_undo() && !history.can_redo());
        history.undo(&mut now);
        assert_eq!(now.page.margin, 10.0);
        assert!(!history.can_undo() && history.can_redo());
        history.redo(&mut now);
        assert_eq!(now.page.margin, 13.0);
        history.undo(&mut now);
        // Another change: what was undone is gone.
        let before = now.clone();
        now.page.margin = 5.0;
        history.follow(&before, &now, false);
        assert!(!history.can_redo());
        history.undo(&mut now);
        assert_eq!(now.page.margin, 10.0);
        // Undone while a change goes on, the change is kept first.
        let before = now.clone();
        now.page.margin = 7.0;
        history.follow(&before, &now, true);
        history.undo(&mut now);
        assert_eq!(now.page.margin, 10.0);
        // A change that comes back to where it began is no step.
        let mut history = History::default();
        let before = now.clone();
        now.page.margin = 20.0;
        history.follow(&before, &now, true);
        let before = now.clone();
        now.page.margin = 10.0;
        history.follow(&before, &now, false);
        assert!(!history.can_undo());
    }

    #[test]
    fn at_most_a_hundred_steps_are_kept() {
        let mut history = History::default();
        let mut now = layout(0.0);
        for step in 1..=150 {
            let before = now.clone();
            now.page.margin = f64::from(step);
            history.follow(&before, &now, false);
        }
        let mut undone = 0;
        while history.can_undo() {
            history.undo(&mut now);
            undone += 1;
        }
        assert_eq!(undone, MOST_STEPS);
        assert_eq!(now.page.margin, 50.0);
    }
}
