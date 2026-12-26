//! Where an item that is moved or sized on the page "Layouts" snaps to: the edges, middle and margins of the page, and the
//! edges and middles of the other items. All in millimetres from the top left of the page.

/// A rectangle of the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rectangle {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rectangle {
    fn across(&self) -> [f64; 3] {
        [self.x, self.x + self.width / 2.0, self.x + self.width]
    }

    fn down(&self) -> [f64; 3] {
        [self.y, self.y + self.height / 2.0, self.y + self.height]
    }
}

/// Which edges of a rectangle follow the pointer: one of the eight handles, or all of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edges {
    /// -1 for the left edge, 1 for the right, 0 for neither.
    pub across: i8,
    /// -1 for the top edge, 1 for the bottom, 0 for neither.
    pub down: i8,
}

impl Edges {
    /// The eight handles, from the top left round to the left.
    pub const HANDLES: [Edges; 8] = [
        Edges {
            across: -1,
            down: -1,
        },
        Edges {
            across: 0,
            down: -1,
        },
        Edges {
            across: 1,
            down: -1,
        },
        Edges { across: 1, down: 0 },
        Edges { across: 1, down: 1 },
        Edges { across: 0, down: 1 },
        Edges {
            across: -1,
            down: 1,
        },
        Edges {
            across: -1,
            down: 0,
        },
    ];

    /// Where its handle is on a rectangle.
    pub fn handle(self, rectangle: &Rectangle) -> (f64, f64) {
        let at = |side: i8, from: f64, long: f64| from + (f64::from(side) + 1.0) / 2.0 * long;
        (
            at(self.across, rectangle.x, rectangle.width),
            at(self.down, rectangle.y, rectangle.height),
        )
    }
}

/// The lines a rectangle may snap to, across and down.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Guides {
    pub across: Vec<f64>,
    pub down: Vec<f64>,
}

impl Guides {
    /// Those of a page of this size and margin, and of the other items.
    pub fn of(
        page: (f64, f64),
        margin: f64,
        others: impl IntoIterator<Item = Rectangle>,
    ) -> Guides {
        let mut guides = Guides {
            across: vec![0.0, margin, page.0 / 2.0, page.0 - margin, page.0],
            down: vec![0.0, margin, page.1 / 2.0, page.1 - margin, page.1],
        };
        for other in others {
            guides.across.extend(other.across());
            guides.down.extend(other.down());
        }
        guides
    }
}

/// A rectangle moved or sized, and the guides it snapped to, if any.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapped {
    pub rectangle: Rectangle,
    pub across: Option<f64>,
    pub down: Option<f64>,
}

/// The smallest side of an item, in millimetres.
pub const SMALLEST: f64 = 1.0;

/// Moves the edges of `start` by `(dx, dy)` as `edges` says, then snaps the edges that moved to the nearest guide within
/// `reach`. When all of it moves, its left edge, middle and right edge may each snap, and the nearest wins. A side never
/// becomes shorter than [`SMALLEST`].
pub fn snap(
    start: Rectangle,
    edges: Option<Edges>,
    (dx, dy): (f64, f64),
    guides: Option<&Guides>,
    reach: f64,
) -> Snapped {
    let (across, across_line) = along(
        (start.x, start.width),
        edges.map(|edges| edges.across),
        dx,
        guides.map(|guides| &guides.across[..]),
        reach,
    );
    let (down, down_line) = along(
        (start.y, start.height),
        edges.map(|edges| edges.down),
        dy,
        guides.map(|guides| &guides.down[..]),
        reach,
    );
    Snapped {
        rectangle: Rectangle {
            x: across.0,
            width: across.1,
            y: down.0,
            height: down.1,
        },
        across: across_line,
        down: down_line,
    }
}

/// The same along one side: from where and how long, whether one edge moves (`Some(side)`) or all of it (`None`).
fn along(
    (from, long): (f64, f64),
    side: Option<i8>,
    by: f64,
    guides: Option<&[f64]>,
    reach: f64,
) -> ((f64, f64), Option<f64>) {
    let nearest = |value: f64| -> Option<(f64, f64)> {
        let guides = guides?;
        (guides.iter())
            .map(|guide| (guide - value, *guide))
            .filter(|(off, _)| off.abs() <= reach)
            .min_by(|one, other| one.0.abs().total_cmp(&other.0.abs()))
    };
    match side {
        None => {
            let moved = from + by;
            let points = [moved, moved + long / 2.0, moved + long];
            let best = (points.iter().filter_map(|point| nearest(*point)))
                .min_by(|one, other| one.0.abs().total_cmp(&other.0.abs()));
            match best {
                Some((off, guide)) => ((moved + off, long), Some(guide)),
                None => ((moved, long), None),
            }
        }
        Some(0) => ((from, long), None),
        Some(side) => {
            let (low, high) = (from, from + long);
            let edge = if side < 0 { low } else { high } + by;
            let (edge, line) = match nearest(edge) {
                Some((off, guide)) => (edge + off, Some(guide)),
                None => (edge, None),
            };
            match side < 0 {
                true => {
                    let edge = edge.min(high - SMALLEST);
                    ((edge, high - edge), line.filter(|line| *line == edge))
                }
                false => {
                    let edge = edge.max(low + SMALLEST);
                    ((low, edge - low), line.filter(|line| *line == edge))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A4: (f64, f64) = (297.0, 210.0);

    fn rectangle(x: f64, y: f64, width: f64, height: f64) -> Rectangle {
        Rectangle {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_moved_item_snaps_its_nearest_edge_or_middle_to_the_margins_and_to_other_items() {
        let other = rectangle(100.0, 100.0, 50.0, 20.0);
        let guides = Guides::of(A4, 10.0, [other]);
        let start = rectangle(30.0, 30.0, 40.0, 40.0);
        // Its left edge comes to 11, within 2 of the margin at 10.
        let snapped = snap(start, None, (-19.0, 0.0), Some(&guides), 2.0);
        assert_eq!(snapped.rectangle, rectangle(10.0, 30.0, 40.0, 40.0));
        assert_eq!((snapped.across, snapped.down), (Some(10.0), None));
        // Its middle comes to 124.5 across, near the other's middle at 125; its top to 99, near the other's top.
        let snapped = snap(start, None, (74.5, 69.0), Some(&guides), 2.0);
        assert_eq!(snapped.rectangle, rectangle(105.0, 100.0, 40.0, 40.0));
        assert_eq!((snapped.across, snapped.down), (Some(125.0), Some(100.0)));
        // Of two guides in reach, the nearer.
        let close = Guides {
            across: vec![49.0, 50.5],
            down: Vec::new(),
        };
        let snapped = snap(start, None, (20.0, 0.0), Some(&close), 2.0);
        assert_eq!(snapped.rectangle.x, 50.5);
        // Without guides, as Alt asks, it goes where it is put.
        let snapped = snap(start, None, (-19.0, 0.5), None, 2.0);
        assert_eq!(snapped.rectangle, rectangle(11.0, 30.5, 40.0, 40.0));
        assert_eq!((snapped.across, snapped.down), (None, None));
    }

    #[test]
    fn a_handle_moves_only_its_edges_and_never_makes_a_side_shorter_than_a_millimetre() {
        let guides = Guides::of(A4, 10.0, []);
        let start = rectangle(30.0, 30.0, 40.0, 40.0);
        let bottom_right = Edges { across: 1, down: 1 };
        // The right edge to 286, near the margin at 287; the bottom to 150, near nothing.
        let snapped = snap(start, Some(bottom_right), (216.0, 80.0), Some(&guides), 2.0);
        assert_eq!(snapped.rectangle, rectangle(30.0, 30.0, 257.0, 120.0));
        assert_eq!((snapped.across, snapped.down), (Some(287.0), None));
        // The top handle: only the top edge, to the margin.
        let top = Edges {
            across: 0,
            down: -1,
        };
        let snapped = snap(start, Some(top), (100.0, -21.0), Some(&guides), 2.0);
        assert_eq!(snapped.rectangle, rectangle(30.0, 10.0, 40.0, 60.0));
        // Past the other edge, it stops a millimetre short.
        let left = Edges {
            across: -1,
            down: 0,
        };
        let snapped = snap(start, Some(left), (80.0, 0.0), None, 2.0);
        assert_eq!(snapped.rectangle, rectangle(69.0, 30.0, 1.0, 40.0));
        // The handles, at the corners and the middles of the sides.
        let handles: Vec<(f64, f64)> = (Edges::HANDLES.iter())
            .map(|edges| edges.handle(&start))
            .collect();
        assert_eq!(
            handles,
            [
                (30.0, 30.0),
                (50.0, 30.0),
                (70.0, 30.0),
                (70.0, 50.0),
                (70.0, 70.0),
                (50.0, 70.0),
                (30.0, 70.0),
                (30.0, 50.0)
            ]
        );
    }
}
