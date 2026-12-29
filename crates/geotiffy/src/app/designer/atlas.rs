//! The pages of the atlas of the layout shown on the page "Layouts", made by the engine in a job whenever the atlas or the
//! map changes, and the page that the page in the middle shows.

use std::sync::Arc;

use eframe::egui;
use geotiffy_core::{AtlasPages, Project, ProjectLayout};

use super::super::jobs::Job;

type Made = Result<Arc<AtlasPages>, String>;

#[derive(Default)]
pub struct AtlasState {
    /// The layout they are of, by its place in the list.
    layout: usize,
    /// What the pages shown were made from: the map and the atlas.
    key: Option<u64>,
    /// The pages being made, with what they are made from.
    job: Option<(u64, Job<Made>)>,
    made: Option<Made>,
    /// How often pages were made: tells those shown from any made before.
    number: u64,
    /// The page shown, counted from 0.
    pub page: usize,
}

impl AtlasState {
    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.job.is_none()
    }

    /// The pages as last made, or why they could not be: `None` before the first are.
    pub fn shown(&self) -> Option<&Made> {
        self.made.as_ref()
    }

    /// The pages and the page shown, once there are pages.
    pub fn page(&self) -> Option<(Arc<AtlasPages>, usize)> {
        match &self.made {
            Some(Ok(pages)) if !pages.is_empty() => Some((pages.clone(), self.page)),
            _ => None,
        }
    }

    /// Tells the pages shown from any made before.
    pub fn number(&self) -> u64 {
        self.number
    }

    /// Whether they are being made anew.
    pub fn is_making(&self) -> bool {
        self.job.is_some()
    }

    /// Makes the pages of the atlas of `layout`, at `place` in the list, anew when `key`, what they are made from, changes.
    /// Those made before stay shown until then. A layout without an atlas has none, and another layout starts at its first.
    pub fn follow(
        &mut self,
        context: &egui::Context,
        project: &Arc<Project>,
        (place, layout): (usize, &ProjectLayout),
        key: u64,
    ) {
        if place != self.layout {
            *self = AtlasState {
                layout: place,
                number: self.number,
                ..AtlasState::default()
            };
        }
        if layout.atlas.is_none() {
            *self = AtlasState {
                layout: place,
                page: self.page,
                number: self.number,
                ..AtlasState::default()
            };
            return;
        }
        if let Some((made_from, job)) = &self.job
            && let Some(result) = job.result()
        {
            self.key = Some(*made_from);
            self.number += 1;
            self.made = Some(result.unwrap_or_else(|| Err("they could not be made".to_owned())));
            self.job = None;
            if let Some(Ok(pages)) = &self.made {
                self.page = self.page.min(pages.len().saturating_sub(1));
            }
        }
        let is_wanted = self.key != Some(key);
        let is_made = self
            .job
            .as_ref()
            .is_some_and(|(made_from, _)| *made_from == key);
        if is_wanted && !is_made && self.job.is_none() {
            let (project, layout) = (project.clone(), layout.clone());
            let job = Job::start(context, move || {
                let go_on = &mut |_| std::ops::ControlFlow::Continue(());
                match project.atlas_pages(&layout, go_on) {
                    Ok(Some(pages)) => Ok(Arc::new(pages)),
                    Ok(None) => Err("the layout has no atlas".to_owned()),
                    Err(error) => {
                        // The layout is plain to see: what is wrong is what matters.
                        let text = error.to_string();
                        let prefix =
                            format!("cannot make the pages of the atlas of {}: ", layout.name);
                        Err(text
                            .strip_prefix(&prefix)
                            .map_or(text.clone(), str::to_owned))
                    }
                }
            });
            self.job = Some((key, job));
        }
    }

    /// Shows another page, by how many on.
    pub fn turn(&mut self, by: isize) {
        if let Some(Ok(pages)) = &self.made {
            let last = pages.len().saturating_sub(1);
            self.page = self.page.saturating_add_signed(by).min(last);
        }
    }
}
