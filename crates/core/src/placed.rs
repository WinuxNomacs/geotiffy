use std::sync::Mutex;

use crate::crs::{Conversion, Crs};
use crate::error::{Error, Result};
use crate::finish::Finish;
use crate::flow::{Downhill, FlowField, Watershed};
use crate::identify::Pixel;
use crate::job::OnProgress;
use crate::map_picture::{Drawn, draw_map};
use crate::picture::Picture;
use crate::raster::{Raster, Window};
use crate::relief::Shade;
use crate::scene::HeightGrid;
use crate::style::{Colours, Range, Rule, Style};
use crate::viewshed::{Seeing, Viewshed};
use crate::water::{Filling, Water};

/// A rectangle on a map, in the units of its coordinate system.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

impl Area {
    pub fn width(&self) -> f64 {
        self.east - self.west
    }

    pub fn height(&self) -> f64 {
        self.north - self.south
    }

    pub fn centre(&self) -> (f64, f64) {
        (
            (self.west + self.east) / 2.0,
            (self.south + self.north) / 2.0,
        )
    }

    /// The smallest area that holds both.
    pub fn with(&self, other: &Area) -> Area {
        Area {
            west: self.west.min(other.west),
            south: self.south.min(other.south),
            east: self.east.max(other.east),
            north: self.north.max(other.north),
        }
    }

    /// An area that a view or a picture can show. A single point, a level line, or points that differ only in their last
    /// digits (by less than a billionth of their coordinates: millimetres on a map in metres) have no width or height to
    /// speak of: such a side gets a millionth of its coordinates, or of 1 around nothing, and then the length of the
    /// other side. Whatever is larger stays as it is, however small.
    pub fn with_a_size(self) -> Area {
        let least = |centre: f64| (centre.abs() * 1e-6).max(1e-6);
        let (x, y) = self.centre();
        let has_length = |length: f64, centre: f64| length >= least(centre) * 1e-3;
        let (is_wide, is_high) = (has_length(self.width(), x), has_length(self.height(), y));
        let grown = |from: f64, to: f64, centre: f64, is_long: bool| match is_long {
            true => (from, to),
            false => (centre - least(centre), centre + least(centre)),
        };
        let ((west, east), (south, north)) = (
            grown(self.west, self.east, x, is_wide),
            grown(self.south, self.north, y, is_high),
        );
        // As wide as it is high, when one of them was nothing.
        let side = (east - west).max(north - south);
        let wider = |from: f64, to: f64, is_long: bool| match is_long {
            true => (from, to),
            false => ((from + to - side) / 2.0, (from + to + side) / 2.0),
        };
        let ((west, east), (south, north)) =
            (wider(west, east, is_wide), wider(south, north, is_high));
        Area {
            west,
            south,
            east,
            north,
        }
    }

    pub fn around(points: impl Iterator<Item = (f64, f64)>) -> Option<Area> {
        points
            .filter(is_real)
            .map(|(x, y)| Area {
                west: x,
                south: y,
                east: x,
                north: y,
            })
            .reduce(|all, point| all.with(&point))
    }
}

/// A raster on a map, which may have another coordinate system.
pub struct PlacedRaster {
    raster: Raster,
    to_raster: Option<Conversion>,
    to_map: Option<Conversion>,
    /// From a column and a row to the coordinates of the raster.
    from_pixels: Affine,
    to_pixels: Affine,
    extent: Area,
    pixel_size: f64,
    shorter_side: f64,
    /// The range of values of a band, without those that a finish hides, once it has been found.
    ranges: Mutex<Vec<(BandRange, Option<Range>)>>,
}

/// What the range of a band is found for: the band, and the values hidden and the limits of what is seen.
type BandRange = (usize, Vec<Range>, Option<Range>);

/// Part of a map, drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawing {
    pub picture: Picture,
    /// Drawn from samples, since reading every pixel would take too long without overviews.
    pub is_rough: bool,
}

/// The distance in pixels between the points that are converted exactly. Those between them follow a straight line.
const STEP: usize = 8;

impl PlacedRaster {
    /// Places a raster on a map. One without a coordinate system, or on a map without one, lies at its own coordinates,
    /// and one that has no position at all has its top left corner at 0, 0 and pixels of size 1.
    pub fn new(raster: Raster, map: Option<&Crs>) -> Result<Self> {
        PlacedRaster::assuming(raster, None, map)
    }

    /// The same, where a raster without a coordinate system is taken to be in the `assumed` one.
    pub(crate) fn assuming(
        raster: Raster,
        assumed: Option<&Crs>,
        map: Option<&Crs>,
    ) -> Result<Self> {
        let (to_map, to_raster) = match (raster.info().crs.as_ref().or(assumed), map) {
            (Some(own), Some(map)) => (
                Conversion::between(own, map)?,
                Conversion::between(map, own)?,
            ),
            _ => (None, None),
        };
        let (from_pixels, to_pixels) = raster
            .dataset()
            .geo_transform()
            .ok()
            .and_then(|transform| {
                let affine = Affine(transform);
                Some((affine, affine.inverse()?))
            })
            .unwrap_or((Affine::UNPLACED, Affine::UNPLACED));

        let (width, height) = (raster.info().width as f64, raster.info().height as f64);
        let on_map = |points: &mut [(f64, f64)]| {
            for point in points.iter_mut() {
                *point = from_pixels.apply(*point);
            }
            if let Some(conversion) = &to_map {
                conversion.convert(points);
            }
        };
        // A net over the whole raster: the widest place need not be on the edge.
        const NET: usize = 32;
        let mut net: Vec<_> = (0..=NET)
            .flat_map(|row| (0..=NET).map(move |column| (column, row)))
            .map(|(column, row)| {
                (
                    width * column as f64 / NET as f64,
                    height * row as f64 / NET as f64,
                )
            })
            .collect();
        let pixels = net.clone();
        on_map(&mut net);
        let cannot = || Error::new("it cannot be shown in the coordinate system of the map");
        let extent = Area::around(net.iter().copied()).ok_or_else(cannot)?;

        // Beside the point nearest to the middle that the map can show.
        let from_middle = |index: &usize| {
            let (column, row) = (index % (NET + 1), index / (NET + 1));
            column.abs_diff(NET / 2) + row.abs_diff(NET / 2)
        };
        let nearest = (0..net.len())
            .filter(|&index| is_real(&net[index]))
            .min_by_key(from_middle)
            .ok_or_else(cannot)?;
        let (x, y) = pixels[nearest];
        let mut pixel = [(x - 0.5, y), (x + 0.5, y), (x, y - 0.5), (x, y + 0.5)];
        on_map(&mut pixel);
        let across = (pixel[1].0 - pixel[0].0, pixel[1].1 - pixel[0].1);
        let down = (pixel[3].0 - pixel[2].0, pixel[3].1 - pixel[2].1);
        let pixel_size = (across.0 * down.1 - across.1 * down.0).abs().sqrt();
        if !(pixel_size.is_finite() && pixel_size > 0.0) {
            return Err(cannot());
        }
        Ok(PlacedRaster {
            raster,
            to_raster,
            to_map,
            from_pixels,
            to_pixels,
            extent,
            pixel_size,
            shorter_side: (across.0.hypot(across.1)).min(down.0.hypot(down.1)),
            ranges: Mutex::default(),
        })
    }

    pub fn raster(&self) -> &Raster {
        &self.raster
    }

    /// The part of the map that holds the raster.
    pub fn extent(&self) -> Area {
        self.extent
    }

    /// The side of a pixel near the middle of the raster, in the units of the map.
    pub fn pixel_size(&self) -> f64 {
        self.pixel_size
    }

    /// The shorter side of a pixel there. Steps of this length along a line pass over none.
    pub fn shorter_side(&self) -> f64 {
        self.shorter_side
    }

    /// Whether the file says where it lies. If not, its pixels are counted from 0, 0.
    pub fn has_position(&self) -> bool {
        self.from_pixels != Affine::UNPLACED
    }

    /// The pixel at a place on the map, as the file stores it. `None` beside the raster.
    pub fn identify(&self, place: (f64, f64)) -> Result<Option<Pixel>> {
        let mut place = [place];
        self.find_pixels(&mut place);
        let [(x, y)] = place;
        let info = self.raster.info();
        if !(x >= 0.0 && y >= 0.0 && x < info.width as f64 && y < info.height as f64) {
            return Ok(None);
        }
        self.raster.pixel(x as usize, y as usize).map(Some)
    }

    /// Takes places on the map to columns and rows of the raster, also beside it.
    /// The columns and rows of the raster at places on the map, also beside it.
    pub fn pixels_at(&self, places: &[(f64, f64)]) -> Vec<(f64, f64)> {
        let mut places = places.to_vec();
        self.find_pixels(&mut places);
        places
    }

    pub(crate) fn find_pixels(&self, places: &mut [(f64, f64)]) {
        if let Some(conversion) = &self.to_raster {
            conversion.convert(places);
        }
        for place in places {
            *place = self.to_pixels.apply(*place);
        }
    }

    /// The water of the hollow that water from a place on the map gathers in, with its places on the map. `band` holds the
    /// heights, counted from 1.
    pub fn water(
        &self,
        band: usize,
        place: (f64, f64),
        filling: &Filling,
        on_progress: OnProgress,
    ) -> Result<Water> {
        let mut place = [place];
        self.find_pixels(&mut place);
        let mut water = self.raster.water(band, place[0], filling, on_progress)?;
        if let Some(conversion) = &self.to_map {
            water.convert_places(|places| conversion.convert(places));
        }
        Ok(water)
    }

    /// The way that water takes from a place on the map, with its places on the map. `field` was worked out from `band`
    /// of this raster.
    pub fn downhill(
        &self,
        field: &FlowField,
        band: usize,
        place: (f64, f64),
        least_depth: f64,
        on_progress: OnProgress,
    ) -> Result<Downhill> {
        let mut at = [place];
        self.find_pixels(&mut at);
        let mut downhill = field.downhill(&self.raster, band, at[0], least_depth, on_progress)?;
        if let Some(conversion) = &self.to_map {
            downhill.convert_places(|places| conversion.convert(places));
        }
        Ok(downhill)
    }

    /// The land that drains to a place on the map, moved first onto the cell within `snap` pixels that most drains to, with
    /// its outlet on the map. `field` was worked out from this raster.
    pub fn drains_to(
        &self,
        field: &FlowField,
        place: (f64, f64),
        snap: usize,
        on_progress: OnProgress,
    ) -> Result<Watershed> {
        let mut at = [place];
        self.find_pixels(&mut at);
        let mut watershed = field.drains_to(at[0], snap, on_progress)?;
        if let Some(conversion) = &self.to_map {
            watershed.convert_places(|places| conversion.convert(places));
        }
        Ok(watershed)
    }

    /// What can be seen from an eye above a place on the map, with the place of the eye on the map. `band` holds the
    /// heights, counted from 1.
    pub fn viewshed(
        &self,
        band: usize,
        place: (f64, f64),
        seeing: &Seeing,
        on_progress: OnProgress,
    ) -> Result<Viewshed> {
        let mut at = [place];
        self.find_pixels(&mut at);
        let mut viewshed = self.raster.viewshed(band, at[0], seeing, on_progress)?;
        if let Some(conversion) = &self.to_map {
            viewshed.convert_places(|places| conversion.convert(places));
        }
        Ok(viewshed)
    }

    /// The style with its ranges found again, from the whole file or from what `view` shows of it, as each asks for.
    pub fn find_ranges(&self, style: &Style, view: Area) -> Result<Style> {
        self.raster.find_ranges_in(style, Some(self.window(view)))
    }

    /// The pixels that lie in part of the map, with those around them where another coordinate system bends it.
    fn window(&self, area: Area) -> Option<Window> {
        let area = Area {
            west: area.west.max(self.extent.west),
            south: area.south.max(self.extent.south),
            east: area.east.min(self.extent.east),
            north: area.north.min(self.extent.north),
        };
        if !(area.width() > 0.0 && area.height() > 0.0) {
            return None;
        }
        const SIDE: usize = 256;
        let seen = Area::around(self.net(area, SIDE, SIDE).points.into_iter())?;
        let info = self.raster.info();
        let along = |from: f64, to: f64, whole: usize| {
            let start = from.floor().clamp(0.0, whole as f64) as usize;
            let end = to.ceil().clamp(0.0, whole as f64) as usize;
            (end > start).then(|| (start, end - start))
        };
        let (x, width) = along(seen.west, seen.east, info.width)?;
        let (y, height) = along(seen.south, seen.north, info.height)?;
        Some(Window {
            x,
            y,
            width,
            height,
        })
    }

    /// Draws part of the map in `width` by `height` pixels, each with the nearest pixel of the raster, or of an overview
    /// when the raster is finer than the drawing.
    pub fn draw(&self, style: &Style, area: Area, width: usize, height: usize) -> Result<Drawing> {
        let pixels = width
            .checked_mul(height)
            .filter(|&pixels| pixels > 0 && pixels <= MAX_DRAWING);
        if pixels.is_none() || !(area.width() > 0.0 && area.height() > 0.0) {
            return Err(Error::new(format!(
                "cannot draw {width} x {height} pixels at once"
            )));
        }
        let mut drawing = Drawing {
            picture: Picture {
                width,
                height,
                rgba: vec![0; width * height * 4],
            },
            is_rough: false,
        };
        // Its contour lines are drawn over nothing.
        if style.has_lines_alone() {
            style.check(self.raster.info())?;
            return Ok(drawing);
        }
        let net = self.net(area, width, height);
        let whole = Window {
            x: 0,
            y: 0,
            width,
            height,
        };
        self.draw_part(style, &net, whole, &mut drawing)?;
        Ok(drawing)
    }

    /// Lays the light on the heights of this raster over a drawing of `area`, where they reach, and says whether that is rough.
    pub fn shade(&self, drawing: &mut Picture, shade: &Shade, area: Area) -> Result<bool> {
        if !shade.is_possible() {
            return Err(Error::new("such shading cannot be"));
        }
        let relief = Style::from(Colours::Relief {
            band: shade.band,
            light: shade.light,
        });
        relief.check(self.raster.info())?;
        let light = self.draw(&relief, area, drawing.width, drawing.height)?;
        shade.lay(&mut drawing.rgba, &light.picture.rgba);
        Ok(light.is_rough)
    }

    /// Draws the whole raster, with its longer side at most `longest_side` pixels, and no finer than the raster itself.
    pub fn draw_whole(&self, style: &Style, longest_side: usize) -> Result<Drawing> {
        let (width, height) = self.whole_size(longest_side);
        let drawn = Drawn::Raster {
            raster: self,
            style,
            opacity: 1.0,
            shade: None,
        };
        draw_map(&[drawn], self.extent, width, height)
    }

    /// The width and height of what [`PlacedRaster::draw_whole`] draws.
    pub fn whole_size(&self, longest_side: usize) -> (usize, usize) {
        let across = self.extent.width() / self.pixel_size;
        let down = self.extent.height() / self.pixel_size;
        let scale = (longest_side as f64 / across.max(down)).min(1.0);
        let side = |length: f64| ((length * scale).round() as usize).clamp(1, longest_side.max(1));
        (side(across), side(down))
    }

    /// The values of a band, in its units, at the middles of the pixels of a drawing of `area` in `width` by `height` pixels,
    /// each between the four pixels of the raster around it, or of an overview where the raster is finer than the drawing.
    /// Not a number where one of those four has no data or is hidden by the finish, beside the raster, and everywhere
    /// when reading would take too long.
    pub(crate) fn values_at(
        &self,
        band: usize,
        finish: &Finish,
        area: Area,
        width: usize,
        height: usize,
    ) -> Result<Vec<f64>> {
        let mut values = vec![f64::NAN; width * height];
        let net = self.net(area, width, height);
        let whole = Window {
            x: 0,
            y: 0,
            width,
            height,
        };
        let cells: Vec<Cell> = net.cells(whole).collect();
        let Some(seen) = Area::around(cells.iter().flat_map(|cell| cell.corners)) else {
            return Ok(values);
        };
        let mut scales: Vec<f64> = cells.iter().map(|cell| cell.scale(net.step)).collect();
        let middle = scales.len() / 2;
        let scale = *scales.select_nth_unstable_by(middle, f64::total_cmp).1;
        let info = self.raster.info();
        let mut power = (scale.max(1.0).log2() + 0.25).floor().min(30.0) as u32;
        let window = loop {
            let along = |from: f64, to: f64, whole: usize| {
                let reduction = 1_usize << power;
                // The pixels on each side that a value between them needs, and one more for the bend of the net.
                let more = 1.0 + 2.0 * reduction as f64;
                let start = (from.floor() - more).clamp(0.0, whole as f64) as usize;
                let end = (to.ceil() + more).clamp(0.0, whole as f64) as usize;
                let start = start / reduction * reduction;
                let end = end.next_multiple_of(reduction).min(whole);
                (end > start).then(|| (start, end - start))
            };
            let (Some((x, width)), Some((y, height))) = (
                along(seen.west, seen.east, info.width),
                along(seen.south, seen.north, info.height),
            ) else {
                return Ok(values);
            };
            let window = Window {
                x,
                y,
                width,
                height,
            };
            let read = (width >> power)
                .max(1)
                .saturating_mul((height >> power).max(1));
            if read <= 8 * values.len() + 4096 || power >= 30 {
                break window;
            }
            power += 1;
        };
        let (across, down) = (
            window.width.div_ceil(1 << power),
            window.height.div_ceil(1 << power),
        );
        if !self.raster.is_worth_reading(window, across, down) {
            return Ok(values);
        }
        let read = self.raster.read(band, window, across, down)?;
        let opacity = self.raster.opacity(window, across, down)?;
        let about = &info.bands[band - 1];
        let (times, plus) = about.conversion;
        let heights: Vec<f64> = (read.iter().enumerate())
            .map(|(index, &value)| {
                let is_unseen = (opacity.as_ref())
                    .is_some_and(|opacity| (opacity[index] * 255.0).round() == 0.0);
                match is_unseen
                    || about.is_missing(value)
                    || finish.hides(about, value)
                    || finish.leaves_out(about, value)
                {
                    true => f64::NAN,
                    false => value * times + plus,
                }
            })
            .collect();
        let scale = (
            across as f64 / window.width as f64,
            down as f64 / window.height as f64,
        );
        for cell in &cells {
            for row in cell.y..(cell.y + net.step.1).min(height) {
                for column in cell.x..(cell.x + net.step.0).min(width) {
                    let (x, y) = cell.at(column, row, net.step);
                    let is_inside =
                        x >= 0.0 && y >= 0.0 && x < info.width as f64 && y < info.height as f64;
                    if is_inside {
                        let place = (
                            (x - window.x as f64) * scale.0 - 0.5,
                            (y - window.y as f64) * scale.1 - 0.5,
                        );
                        values[row * width + column] = between(&heights, across, place);
                    }
                }
            }
        }
        Ok(values)
    }

    /// The heights of a band over a tile of the 3D view, from the overview that suits `cells`, each between the four pixels
    /// around it.
    pub fn heights(&self, band: usize, area: Area, cells: usize) -> Result<HeightGrid> {
        self.check_band(band)?;
        if cells == 0 || cells > MOST_CELLS || !(area.width() > 0.0 && area.height() > 0.0) {
            return Err(Error::new(format!(
                "cannot give the heights of {cells} cells"
            )));
        }
        let side = cells + 3;
        let sampled = HeightGrid::sampled_area(&area, cells);
        let values = self.values_at(band, &Finish::default(), sampled, side, side)?;
        Ok(HeightGrid {
            area,
            cells,
            heights: values.into_iter().map(|value| value as f32).collect(),
        })
    }

    /// The heights of a band between which lie all but the lowest and the highest few. `None` when it has no data.
    pub fn height_range(&self, band: usize) -> Result<Option<(f64, f64)>> {
        self.check_band(band)?;
        let range = self.band_range(band, &Finish::default())?;
        Ok(range.map(|range| (range.low(), range.high())))
    }

    fn check_band(&self, band: usize) -> Result<()> {
        let count = self.raster.info().bands.len();
        match (1..=count).contains(&band) {
            true => Ok(()),
            false => Err(Error::new(format!("it has no band {band}"))),
        }
    }

    /// The values of a band, in its units, between which lie all but the lowest and the highest few, as the finish leaves
    /// them. Found once, from the whole file or from enough of it. `None` when it has no data.
    pub(crate) fn band_range(&self, band: usize, finish: &Finish) -> Result<Option<Range>> {
        let key = (band, finish.hidden.clone(), finish.only);
        let mut ranges = self
            .ranges
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((_, range)) = ranges.iter().find(|(found, _)| *found == key) {
            return Ok(*range);
        }
        let (values, _) = self.raster.sampled(band, finish)?;
        let (times, plus) = self.raster.info().bands[band - 1].conversion;
        let range = crate::ranges::range(values, Rule::USUAL).and_then(|range| {
            let (one, other) = (range.low() * times + plus, range.high() * times + plus);
            Range::new(one.min(other), one.max(other))
        });
        ranges.push((key, range));
        Ok(range)
    }

    fn net(&self, area: Area, width: usize, height: usize) -> Net {
        // Without a conversion everything is a straight line, and one cell covers exactly what is drawn.
        let step = match self.to_raster {
            Some(_) => (STEP, STEP),
            None => (width, height),
        };
        let (columns, rows) = (width.div_ceil(step.0) + 1, height.div_ceil(step.1) + 1);
        let mut points: Vec<_> = (0..rows)
            .flat_map(|row| (0..columns).map(move |column| (column, row)))
            .map(|(column, row)| {
                (
                    area.west + area.width() * (column * step.0) as f64 / width as f64,
                    area.north - area.height() * (row * step.1) as f64 / height as f64,
                )
            })
            .collect();
        self.find_pixels(&mut points);
        Net::new(points, columns, step)
    }

    fn draw_part(
        &self,
        style: &Style,
        net: &Net,
        part: Window,
        drawing: &mut Drawing,
    ) -> Result<()> {
        let info = self.raster.info();
        // A slope and a smooth colour follow from the pixels around, also at the edge of the drawing.
        let smoothing = style.finish.smoothing;
        let around = u8::from(style.light().is_some()) + smoothing.reach();
        let cells: Vec<Cell> = net.cells(part).collect();
        let corners = cells.iter().flat_map(|cell| cell.corners);
        let Some(seen) = Area::around(corners) else {
            return Ok(());
        };
        let mut scales: Vec<f64> = cells.iter().map(|cell| cell.scale(net.step)).collect();
        let middle = scales.len() / 2;
        let scale = *scales.select_nth_unstable_by(middle, f64::total_cmp).1;

        // Read in steps of a power of two, as overviews are stored, from a place where one of their pixels begins.
        let mut power = (scale.max(1.0).log2() + 0.25).floor().min(30.0) as u32;
        let window = loop {
            let along = |from: f64, to: f64, whole: usize| {
                let reduction = 1_usize << power;
                // One more on each side, for the bend between the points of the net.
                let more = 1.0 + f64::from(around) * reduction as f64;
                let start = (from.floor() - more).clamp(0.0, whole as f64) as usize;
                let end = (to.ceil() + more).clamp(0.0, whole as f64) as usize;
                let start = start / reduction * reduction;
                let end = end.next_multiple_of(reduction).min(whole);
                (end > start).then(|| (start, end - start))
            };
            let (Some((x, width)), Some((y, height))) = (
                along(seen.west, seen.east, info.width),
                along(seen.south, seen.north, info.height),
            ) else {
                return Ok(());
            };
            let window = Window {
                x,
                y,
                width,
                height,
            };
            let read = (width >> power)
                .max(1)
                .saturating_mul((height >> power).max(1));
            let enough = 8 * part.width * part.height + 4096;
            if read <= enough {
                break window;
            }
            // Bent so much that most of what would be read is not seen. Smaller parts are bent less.
            if part.width > 4 * STEP && part.height > 4 * STEP && self.to_raster.is_some() {
                for quarter in quarters(part) {
                    self.draw_part(style, net, quarter, drawing)?;
                }
                return Ok(());
            }
            power += 1;
        };

        let width = window.width.div_ceil(1 << power);
        let height = window.height.div_ceil(1 << power);
        let source = if self.raster.is_worth_reading(window, width, height) {
            self.raster.draw_window(style, window, width, height)?
        } else {
            drawing.is_rough = true;
            self.raster.draw_roughly(style, window)?
        };
        let across = source.width as f64 / window.width as f64;
        let down = source.height as f64 / window.height as f64;
        let from = source.rgba.as_chunks::<4>().0;
        let row_length = drawing.picture.width;
        let to = drawing.picture.rgba.as_chunks_mut::<4>().0;
        for cell in &cells {
            for row in cell.y.max(part.y)..(cell.y + net.step.1).min(part.y + part.height) {
                for column in cell.x.max(part.x)..(cell.x + net.step.0).min(part.x + part.width) {
                    let (x, y) = cell.at(column, row, net.step);
                    let is_inside =
                        x >= 0.0 && y >= 0.0 && x < info.width as f64 && y < info.height as f64;
                    if !is_inside {
                        continue;
                    }
                    // The bend between the points of the net can lie just outside what was read.
                    let place = ((x - window.x as f64) * across, (y - window.y as f64) * down);
                    to[row * row_length + column] = smoothing.colour(from, source.width, place);
                }
            }
        }
        Ok(())
    }
}

/// The most pixels in one drawing.
pub(crate) const MAX_DRAWING: usize = 16 * 1024 * 1024;

/// Along each side of the heights of a tile.
const MOST_CELLS: usize = 1024;

/// The value at a place between the middles of values `width` to a row, at whole numbers, from the four around it.
fn between(values: &[f64], width: usize, (x, y): (f64, f64)) -> f64 {
    let height = values.len() / width;
    let within = |place: f64, length: usize| (place.max(0.0) as usize).min(length - 1);
    let (left, top) = (x.floor(), y.floor());
    let (right, below) = (x - left, y - top);
    let at = |column: f64, row: f64| values[within(row, height) * width + within(column, width)];
    let upper = at(left, top) * (1.0 - right) + at(left + 1.0, top) * right;
    let lower = at(left, top + 1.0) * (1.0 - right) + at(left + 1.0, top + 1.0) * right;
    upper * (1.0 - below) + lower * below
}

fn quarters(part: Window) -> [Window; 4] {
    // Cut between cells, so that no cell is drawn by halves.
    let (left, top) = (
        (part.width / 2).next_multiple_of(STEP),
        (part.height / 2).next_multiple_of(STEP),
    );
    let quarter = |right: bool, bottom: bool| Window {
        x: part.x + if right { left } else { 0 },
        y: part.y + if bottom { top } else { 0 },
        width: if right { part.width - left } else { left },
        height: if bottom { part.height - top } else { top },
    };
    [
        quarter(false, false),
        quarter(true, false),
        quarter(false, true),
        quarter(true, true),
    ]
}

/// Points of the drawing, evenly spread, with the place in the raster that each of them shows.
struct Net {
    points: Vec<(f64, f64)>,
    columns: usize,
    /// The width and height of a cell, in pixels of the drawing.
    step: (usize, usize),
    /// Cells that stretch further than this lie across a seam of the map, such as the 180th meridian.
    longest: f64,
}

/// A square between four points of the net.
struct Cell {
    /// In the drawing.
    x: usize,
    y: usize,
    /// In the raster: top left, top right, bottom left, bottom right.
    corners: [(f64, f64); 4],
}

impl Net {
    fn new(points: Vec<(f64, f64)>, columns: usize, step: (usize, usize)) -> Self {
        let mut net = Net {
            points,
            columns,
            step,
            longest: f64::INFINITY,
        };
        let mut lengths: Vec<f64> = net.all_cells().map(|cell| cell.length()).collect();
        if !lengths.is_empty() {
            let middle = lengths.len() / 2;
            net.longest = 20.0 * *lengths.select_nth_unstable_by(middle, f64::total_cmp).1;
        }
        net
    }

    fn all_cells(&self) -> impl Iterator<Item = Cell> {
        let rows = self.points.len() / self.columns;
        (0..rows - 1)
            .flat_map(move |row| (0..self.columns - 1).map(move |column| (column, row)))
            .filter_map(move |(column, row)| {
                let first = row * self.columns + column;
                let corners = [
                    first,
                    first + 1,
                    first + self.columns,
                    first + self.columns + 1,
                ]
                .map(|index| self.points[index]);
                corners.iter().all(is_real).then_some(Cell {
                    x: column * self.step.0,
                    y: row * self.step.1,
                    corners,
                })
            })
    }

    /// Those that lie in this part of the drawing and can be shown.
    fn cells(&self, part: Window) -> impl Iterator<Item = Cell> {
        self.all_cells().filter(move |cell| {
            cell.x < part.x + part.width
                && cell.x + self.step.0 > part.x
                && cell.y < part.y + part.height
                && cell.y + self.step.1 > part.y
                && cell.length() <= self.longest
        })
    }
}

impl Cell {
    /// The longer diagonal, in pixels of the raster.
    fn length(&self) -> f64 {
        let [a, b, c, d] = self.corners;
        let between = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).hypot(p.1 - q.1);
        between(a, d).max(between(b, c))
    }

    /// Pixels of the raster for each pixel of the drawing.
    fn scale(&self, step: (usize, usize)) -> f64 {
        let [a, b, c, _] = self.corners;
        let (across, down) = ((b.0 - a.0, b.1 - a.1), (c.0 - a.0, c.1 - a.1));
        let pixels = step.0 as f64 * step.1 as f64;
        ((across.0 * down.1 - across.1 * down.0).abs() / pixels).sqrt()
    }

    /// The place in the raster that the middle of a pixel of the drawing shows.
    fn at(&self, column: usize, row: usize, step: (usize, usize)) -> (f64, f64) {
        let across = ((column - self.x) as f64 + 0.5) / step.0 as f64;
        let down = ((row - self.y) as f64 + 0.5) / step.1 as f64;
        let between = |from: f64, to: f64, part: f64| from + (to - from) * part;
        let [a, b, c, d] = self.corners;
        (
            between(between(a.0, b.0, across), between(c.0, d.0, across), down),
            between(between(a.1, b.1, across), between(c.1, d.1, across), down),
        )
    }
}

/// GDAL's six numbers: where the top left corner lies, and how far a column and a row go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Affine(pub(crate) [f64; 6]);

impl Affine {
    /// Its own inverse.
    pub(crate) const UNPLACED: Affine = Affine([0.0, 1.0, 0.0, 0.0, 0.0, -1.0]);

    pub(crate) fn apply(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let t = &self.0;
        (t[0] + x * t[1] + y * t[2], t[3] + x * t[4] + y * t[5])
    }

    /// The same numbers for pixels that are counted from this column and row.
    pub(crate) fn from(&self, (column, row): (f64, f64)) -> [f64; 6] {
        let (x, y) = self.apply((column, row));
        let [_, across, x_down, _, y_across, down] = self.0;
        [x, across, x_down, y, y_across, down]
    }

    /// `None` when the pixels have no size, or lie on one line.
    pub(crate) fn inverse(&self) -> Option<Affine> {
        let t = &self.0;
        let size = t[1] * t[5] - t[2] * t[4];
        let inverse = [
            (t[2] * t[3] - t[0] * t[5]) / size,
            t[5] / size,
            -t[2] / size,
            (t[0] * t[4] - t[1] * t[3]) / size,
            -t[4] / size,
            t[1] / size,
        ];
        (size != 0.0 && inverse.iter().all(|number| number.is_finite())).then_some(Affine(inverse))
    }
}

fn is_real(point: &(f64, f64)) -> bool {
    point.0.is_finite() && point.1.is_finite()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_area_without_a_size_to_speak_of_gets_one() {
        let area = |west: f64, south: f64, east: f64, north: f64| Area {
            west,
            south,
            east,
            north,
        };
        // What has a size stays as it is.
        let field = area(500_000.0, 4_000_000.0, 500_100.0, 4_000_050.0);
        assert_eq!(field.with_a_size(), field);
        // Also a small one: two metres are far more than last digits.
        let small = area(391_000.0, 5_818_000.0, 391_002.0, 5_818_002.0);
        assert_eq!(small.with_a_size(), small);
        // A point gets a millionth of its coordinates to each side.
        let point = area(500_000.0, 4_000_000.0, 500_000.0, 4_000_000.0).with_a_size();
        assert_eq!((point.width(), point.height()), (8.0, 8.0));
        assert_eq!(point.centre(), (500_000.0, 4_000_000.0));
        let nothing = area(0.0, 0.0, 0.0, 0.0).with_a_size();
        assert_eq!((nothing.width(), nothing.height()), (2e-6, 2e-6));
        // A level line becomes as high as it is long.
        let line = area(3.0, 45.0, 3.5, 45.0).with_a_size();
        assert_eq!(
            (line.west, line.east, line.south, line.north),
            (3.0, 3.5, 44.75, 45.25)
        );
        // Two points that differ in their last digits are one point to a view.
        let close = area(
            500_000.0,
            4_000_000.0,
            500_000.000_000_1,
            4_000_000.000_000_1,
        );
        let close = close.with_a_size();
        assert!(close.width() > 7.9 && close.height() > 7.9, "{close:?}");
    }

    #[test]
    fn the_inverse_takes_a_place_back_to_its_pixel() {
        let affine = Affine([500_000.0, 8.0, 3.0, 4_983_000.0, 2.0, -9.0]);
        let (x, y) = affine
            .inverse()
            .unwrap()
            .apply(affine.apply((120.5, 77.25)));
        assert!(
            (x - 120.5).abs() < 1e-6 && (y - 77.25).abs() < 1e-6,
            "{x} {y}"
        );
        assert_eq!(Affine::UNPLACED.inverse(), Some(Affine::UNPLACED));
    }

    #[test]
    fn pixels_without_a_size_have_no_inverse() {
        for transform in [[0.0; 6], [1.0, 2.0, 4.0, 1.0, 1.0, 2.0], [f64::NAN; 6]] {
            assert_eq!(Affine(transform).inverse(), None);
        }
    }

    #[test]
    fn quarters_cover_every_pixel_once() {
        for (width, height) in [(512, 512), (40, 100), (35, 33)] {
            let part = Window {
                x: 16,
                y: 8,
                width,
                height,
            };
            let covered: usize = quarters(part).iter().map(|q| q.width * q.height).sum();
            assert_eq!(covered, width * height);
            assert!(quarters(part).iter().all(|q| q.width > 0 && q.height > 0));
        }
    }
}
