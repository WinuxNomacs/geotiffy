//! Pages written as PDF: lines, shapes and text where the page has them, and pictures where its layers are pixels. Each
//! object is written to the file as soon as it is made, so that a page of large pictures is not held whole in memory.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Write};
use std::sync::atomic::{AtomicU64, Ordering};

use flate2::Compression;
use flate2::write::ZlibEncoder;
use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Chunk, Filter, Finish, Name, Rect, Ref, Settings, Str, TextStr};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::OutlinePen;
use skrifa::{FontRef, MetadataProvider};

use crate::canvas::Canvas;
use crate::crs::OnEarth;
use crate::decorations::Mark;
use crate::engine;
use crate::error::{Error, Result};
use crate::picture::Picture;
use crate::text::{FONT, Writer, Written};

/// The file, with where each of its objects begins.
struct Out<W: Write> {
    out: W,
    at: u64,
    /// By the number of each object, from 1: where it begins, or `None` while it is not written.
    offsets: Vec<Option<u64>>,
    /// Of all that was written, for the name of the file inside it: the same page gives the same file.
    hash: [u64; 2],
}

impl<W: Write> Out<W> {
    fn new(out: W) -> io::Result<Self> {
        let mut file = Out {
            out,
            at: 0,
            offsets: Vec::new(),
            hash: [0xcbf2_9ce4_8422_2325, 0x6c62_272e_07bb_0142],
        };
        // Bytes beyond 127 on the second line say that the file is not text.
        file.bytes(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")?;
        Ok(file)
    }

    fn bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.out.write_all(bytes)?;
        self.at += bytes.len() as u64;
        for byte in bytes {
            for (hash, prime) in self.hash.iter_mut().zip([0x100_0000_01b3, 0x100_0000_01b5]) {
                *hash = (*hash ^ u64::from(*byte)).wrapping_mul(prime);
            }
        }
        Ok(())
    }

    fn reserve(&mut self) -> Ref {
        self.offsets.push(None);
        Ref::new(self.offsets.len() as i32)
    }

    /// Writes the one object that `write` puts in a chunk.
    fn object(&mut self, write: impl FnOnce(&mut Chunk)) -> io::Result<()> {
        let mut chunk = Chunk::with_settings(Settings { pretty: false });
        write(&mut chunk);
        let mut ids = chunk.refs();
        let (Some(id), None) = (ids.next(), ids.next()) else {
            unreachable!("each chunk holds one object");
        };
        self.offsets[(id.get() - 1) as usize] = Some(self.at);
        self.bytes(chunk.as_bytes())
    }

    /// Writes an object whose body is given as it is.
    fn written(&mut self, id: Ref, body: &str) -> io::Result<()> {
        self.offsets[(id.get() - 1) as usize] = Some(self.at);
        self.bytes(format!("{} 0 obj\n{body}\nendobj\n\n", id.get()).as_bytes())
    }

    /// Writes the table of where the objects begin, and gives the file back.
    fn finish(mut self, catalog: Ref, info: Ref) -> io::Result<W> {
        // An object that was reserved and never written is nothing.
        for number in 0..self.offsets.len() {
            if self.offsets[number].is_none() {
                let id = Ref::new(number as i32 + 1);
                self.object(|chunk| {
                    chunk.indirect(id).primitive(pdf_writer::Null);
                })?;
            }
        }
        let start = self.at;
        let mut table = format!("xref\n0 {}\n0000000000 65535 f\r\n", self.offsets.len() + 1);
        for offset in self.offsets.iter().flatten() {
            table.push_str(&format!("{offset:010} 00000 n\r\n"));
        }
        let name = format!("{:016x}{:016x}", self.hash[0], self.hash[1]);
        table.push_str(&format!(
            "trailer\n<</Size {} /Root {} 0 R /Info {} 0 R /ID [<{name}> <{name}>]>>\nstartxref\n{start}\n%%EOF\n",
            self.offsets.len() + 1,
            catalog.get(),
            info.get()
        ));
        self.bytes(table.as_bytes())?;
        self.out.flush()?;
        Ok(self.out)
    }
}

fn compressed(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).expect("memory takes all");
    encoder.finish().expect("memory takes all")
}

/// The operators of a content stream.
#[derive(Default)]
pub(crate) struct Ops {
    bytes: Vec<u8>,
}

impl Ops {
    fn number(&mut self, value: f64) {
        // A thousandth of a pixel or point is finer than anything drawn.
        let rounded = (value * 1000.0).round() / 1000.0;
        let rounded = if rounded == 0.0 || !rounded.is_finite() {
            0.0
        } else {
            rounded
        };
        write!(self.bytes, "{rounded} ").expect("memory takes all");
    }

    pub(crate) fn op(&mut self, numbers: &[f64], operator: &str) {
        for &number in numbers {
            self.number(number);
        }
        self.bytes.extend_from_slice(operator.as_bytes());
        self.bytes.push(b'\n');
    }

    pub(crate) fn raw(&mut self, text: &str) {
        self.bytes.extend_from_slice(text.as_bytes());
        self.bytes.push(b'\n');
    }

    fn colour(&mut self, [red, green, blue]: [u8; 3]) {
        let part = |value: u8| f64::from(value) / 255.0;
        self.op(&[part(red), part(green), part(blue)], "rg");
        self.op(&[part(red), part(green), part(blue)], "RG");
    }

    pub(crate) fn append(&mut self, other: &Ops) {
        self.bytes.extend_from_slice(&other.bytes);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// A circle, as four curves.
    fn circle(&mut self, (x, y): (f64, f64), radius: f64) {
        // How far the handles of a quarter circle reach.
        let handle = radius * 0.552_284_75;
        self.op(&[x + radius, y], "m");
        self.op(
            &[
                x + radius,
                y + handle,
                x + handle,
                y + radius,
                x,
                y + radius,
            ],
            "c",
        );
        self.op(
            &[
                x - handle,
                y + radius,
                x - radius,
                y + handle,
                x - radius,
                y,
            ],
            "c",
        );
        self.op(
            &[
                x - radius,
                y - handle,
                x - handle,
                y - radius,
                x,
                y - radius,
            ],
            "c",
        );
        self.op(
            &[
                x + handle,
                y - radius,
                x + radius,
                y - handle,
                x + radius,
                y,
            ],
            "c",
        );
        self.raw("h");
    }
}

/// A viewport with the geospatial measure of ISO 32000-2 (section 12.10), as the body of its object: the unit square of its
/// rectangle, from its bottom left, at the latitudes and longitudes of its corners. Written by hand, since pdf-writer has
/// numbers only as f32, which would put a corner up to a metre away.
fn viewport_object(viewport: &Viewport) -> String {
    const CORNERS: &str = "[0 0 0 1 1 1 1 0]";
    let on_earth = &viewport.on_earth;
    let [left, bottom, right, top] = viewport.bounds;
    // Nine places of a degree are finer than a millimetre.
    let degrees: Vec<String> = (on_earth.degrees.iter())
        .flat_map(|&(latitude, longitude)| [latitude, longitude])
        .map(|degree| format!("{degree:.9}"))
        .collect();
    let kind = match on_earth.is_projected {
        true => "PROJCS",
        false => "GEOGCS",
    };
    let epsg = on_earth
        .epsg
        .map(|code| format!("/EPSG {code} "))
        .unwrap_or_default();
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|byte| format!("{byte:02X}")).collect() };
    format!(
        "<</Type /Viewport /BBox [{left} {bottom} {right} {top}] /Name {} /Measure <</Type /Measure /Subtype /GEO \
         /Bounds {CORNERS} /LPTS {CORNERS} /GPTS [{}] /PDU [/M /SQM /DEG] /GCS <</Type /{kind} {epsg}/WKT <{}>>>>>>>",
        text_string(&viewport.name),
        degrees.join(" "),
        hex(on_earth.wkt.as_bytes()),
    )
}

/// Colours of `width` by `height` pixels, three bytes each, as a JPEG of a quality from 1 to 100, written by GDAL in memory.
fn jpeg(colours: &[u8], width: usize, height: usize, quality: u8) -> Result<Vec<u8>> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    engine::start();
    engine::forget_error();
    let memory = gdal::DriverManager::get_driver_by_name("MEM")?;
    let dataset = memory.create_with_band_type::<u8, _>("", width, height, 3)?;
    for band in 0..3 {
        let values: Vec<u8> = colours.iter().skip(band).step_by(3).copied().collect();
        let mut buffer = gdal::raster::Buffer::new((width, height), values);
        (dataset.rasterband(band + 1)?).write((0, 0), (width, height), &mut buffer)?;
    }
    let name = format!(
        "/vsimem/geotiffy-pdf-{}.jpg",
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let driver = gdal::DriverManager::get_driver_by_name("JPEG")?;
    let options = gdal::raster::RasterCreationOptions::from_iter([format!("QUALITY={quality}")]);
    let written = dataset.create_copy(&driver, &name, &options);
    // Closed, so that all of it is in the file.
    drop(written?);
    let bytes = gdal::vsi::get_vsi_mem_file_bytes_owned(&name).map_err(Error::from);
    // GDAL may keep what it knows of a file beside it.
    let _ = gdal::vsi::unlink_mem_file(format!("{name}.aux.xml"));
    bytes
}

/// The text of a PDF as it is written in a content stream: UTF-16, in hexadecimal.
fn text_string(text: &str) -> String {
    let mut written = String::from("<FEFF");
    for unit in text.encode_utf16() {
        written.push_str(&format!("{unit:04X}"));
    }
    written.push('>');
    written
}

/// A PDF of one page, being written into a file.
pub(crate) type PdfFile = Pdf<io::BufWriter<std::fs::File>>;

/// A PDF of one page, being written.
pub(crate) struct Pdf<W: Write> {
    out: Out<W>,
    /// Of the page and of every group in it.
    resources: Ref,
    /// The ways of covering what lies below, in thousandths.
    alphas: BTreeSet<u16>,
    /// Pictures and groups, each named by its place here.
    objects: Vec<Ref>,
    /// The letters of the font that are used, each with a character it stands for.
    glyphs: BTreeMap<u16, char>,
    font: Ref,
    /// The quality of pictures that may be JPEG, from 1 to 100: `None` keeps them lossless.
    jpeg: Option<u8>,
    /// Maps placed on the earth, on the page being written.
    viewports: Vec<Viewport>,
    /// The tree of pages, and the pages written so far.
    pages: Ref,
    kids: Vec<Ref>,
    /// The pictures written so far, by what they hold, with their places in `objects`: a picture that is the same on
    /// many pages, as a map that does not follow the feature of an atlas, is written once.
    pictures: HashMap<(u64, usize, usize, Option<u8>), usize>,
    /// With keys of its own, so that no file can be made whose pictures look the same to it.
    hashing: RandomState,
}

/// A rectangle of the page that shows a map, and where its corners lie on the earth.
struct Viewport {
    name: String,
    /// Left, bottom, right and top, in points from the bottom left of the page, as a PDF counts them.
    bounds: [f32; 4],
    /// From the bottom left corner, up, then across: as the measure's corners of the unit square.
    on_earth: OnEarth,
}

/// What the document says of itself.
pub(crate) struct About<'a> {
    pub(crate) title: &'a str,
    /// Of the map data it shows, as a picture's Copyright.
    pub(crate) credits: &'a [String],
}

impl<W: Write> Pdf<W> {
    /// With `jpeg`, the quality of the pictures that may be JPEG.
    pub(crate) fn new(out: W, jpeg: Option<u8>) -> io::Result<Self> {
        let mut out = Out::new(out)?;
        let (resources, font, pages) = (out.reserve(), out.reserve(), out.reserve());
        Ok(Pdf {
            out,
            resources,
            alphas: BTreeSet::new(),
            objects: Vec::new(),
            glyphs: BTreeMap::new(),
            font,
            jpeg,
            viewports: Vec::new(),
            pages,
            kids: Vec::new(),
            pictures: HashMap::new(),
            hashing: RandomState::new(),
        })
    }

    /// Says that a rectangle of the page, `left`, `top`, `right` and `bottom` in points from its top left, shows a map whose
    /// corners lie where `on_earth` says: the bottom left, top left, top right and bottom right.
    pub(crate) fn place_on_earth(
        &mut self,
        name: &str,
        [left, top, right, bottom]: [f64; 4],
        page_height: f64,
        on_earth: OnEarth,
    ) {
        let up = |y: f64| (page_height - y) as f32;
        self.viewports.push(Viewport {
            name: name.to_owned(),
            bounds: [left as f32, up(bottom), right as f32, up(top)],
            on_earth,
        });
    }

    /// The operators that begin the content of a page `height` points high, which turn it so that places are counted
    /// from its top left, as in a picture.
    pub(crate) fn page_ops(&self, height: f64) -> Ops {
        let mut ops = Ops::default();
        ops.op(&[1.0, 0.0, 0.0, -1.0, 0.0, height], "cm");
        ops.raw("1 J 1 j");
        ops
    }

    /// Sets how much of what lies below the drawing covers, from 0 to 1.
    fn alpha(&mut self, ops: &mut Ops, alpha: f32) {
        let thousandths = (alpha.clamp(0.0, 1.0) * 1000.0).round() as u16;
        if thousandths < 1000 {
            self.alphas.insert(thousandths);
            ops.raw(&format!("/A{thousandths} gs"));
        }
    }

    /// Lays a mark of a sketch over the page, in points.
    pub(crate) fn mark(&mut self, ops: &mut Ops, mark: &Mark) {
        let point = |(x, y): (f32, f32)| [f64::from(x), f64::from(y)];
        let split =
            |[red, green, blue, alpha]: [u8; 4]| ([red, green, blue], f32::from(alpha) / 255.0);
        match mark {
            Mark::Line {
                points,
                width,
                colour,
            } => {
                let Some((first, rest)) = points.split_first() else {
                    return;
                };
                let (rgb, alpha) = split(*colour);
                ops.raw("q");
                self.alpha(ops, alpha);
                ops.colour(rgb);
                if rest.iter().all(|point| point == first) {
                    ops.circle(
                        (f64::from(first.0), f64::from(first.1)),
                        f64::from(*width) / 2.0,
                    );
                    ops.raw("f");
                } else {
                    ops.op(&[f64::from(*width)], "w");
                    ops.op(&point(*first), "m");
                    for corner in rest {
                        ops.op(&point(*corner), "l");
                    }
                    ops.raw("S");
                }
                ops.raw("Q");
            }
            Mark::Fill { corners, colour } => {
                let Some((first, rest)) = corners.split_first() else {
                    return;
                };
                let (rgb, alpha) = split(*colour);
                ops.raw("q");
                self.alpha(ops, alpha);
                ops.colour(rgb);
                ops.op(&point(*first), "m");
                for corner in rest {
                    ops.op(&point(*corner), "l");
                }
                ops.raw("h f Q");
            }
            Mark::Text {
                text,
                from,
                size,
                colour,
                ..
            } => {
                let writer = Writer::new(*size);
                let written = writer.write(text);
                let (rgb, alpha) = split(*colour);
                ops.raw("q");
                self.alpha(ops, alpha);
                ops.colour(rgb);
                self.text(ops, &writer, &written, text, *from, (1.0, 0.0), 0.0);
                ops.raw("Q");
            }
        }
    }

    /// Text in the colour set before, filled, and with a `weight` also stroked by a line of that width.
    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        ops: &mut Ops,
        writer: &Writer,
        written: &Written,
        text: &str,
        from: (f32, f32),
        direction: (f32, f32),
        weight: f32,
    ) {
        if written.letters.is_empty() {
            return;
        }
        let mut letters = String::from("<");
        for (&(letter, _), character) in written.letters.iter().zip(text.chars()) {
            let number = letter.to_u32() as u16;
            self.glyphs.entry(number).or_insert(character);
            letters.push_str(&format!("{number:04X}"));
        }
        letters.push('>');
        let size = f64::from(writer.size());
        let (along, up) = (direction, (direction.1, -direction.0));
        ops.raw(&format!("/Span <</ActualText {}>> BDC", text_string(text)));
        if weight > 0.0 {
            ops.op(&[f64::from(weight)], "w");
        }
        ops.raw("BT /F 1 Tf");
        ops.raw(if weight > 0.0 { "2 Tr" } else { "0 Tr" });
        ops.op(
            &[
                f64::from(along.0) * size,
                f64::from(along.1) * size,
                f64::from(up.0) * size,
                f64::from(up.1) * size,
                f64::from(from.0),
                f64::from(from.1),
            ],
            "Tm",
        );
        ops.raw(&format!("{letters} Tj ET EMC"));
    }

    /// Lays a picture over the rectangle of `left`, `top`, `width` and `height`. With `may_be_jpeg`, its colours are a JPEG
    /// when the document was asked for them; what it covers stays lossless.
    pub(crate) fn picture(
        &mut self,
        ops: &mut Ops,
        picture: &Picture,
        (left, top, width, height): (f64, f64, f64, f64),
        may_be_jpeg: bool,
    ) -> io::Result<()> {
        if picture.width == 0 || picture.height == 0 {
            return Ok(());
        }
        let quality = self.jpeg.filter(|_| may_be_jpeg);
        let held = (
            self.hashing.hash_one(&picture.rgba),
            picture.width,
            picture.height,
            quality,
        );
        let index = match self.pictures.get(&held) {
            Some(&index) => index,
            None => {
                let index = self.write_picture(picture, quality)?;
                self.pictures.insert(held, index);
                index
            }
        };
        ops.raw("q");
        // A picture fills the square from 0 to 1 with its first row at the top, which in a page turned to count from
        // its top is the bottom.
        ops.op(&[width, 0.0, 0.0, -height, left, top + height], "cm");
        ops.raw(&format!("/X{index} Do Q"));
        Ok(())
    }

    /// Writes a picture, its colours a JPEG of `quality` if there is one, and gives its place in `objects`.
    fn write_picture(&mut self, picture: &Picture, quality: Option<u8>) -> io::Result<usize> {
        let pixels = picture.rgba.as_chunks::<4>().0;
        let is_whole = pixels.iter().all(|pixel| pixel[3] == 255);
        let colours: Vec<u8> = (pixels.iter())
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
            .collect();
        let mask = match is_whole {
            true => None,
            false => {
                let alpha: Vec<u8> = pixels.iter().map(|pixel| pixel[3]).collect();
                let id = self.out.reserve();
                let data = compressed(&alpha);
                self.out.object(|chunk| {
                    let mut image = chunk.image_xobject(id, &data);
                    image.filter(Filter::FlateDecode);
                    image.width(picture.width as i32);
                    image.height(picture.height as i32);
                    image.color_space().device_gray();
                    image.bits_per_component(8);
                })?;
                Some(id)
            }
        };
        let id = self.out.reserve();
        let (data, filter) = match quality {
            Some(quality) => {
                let data = jpeg(&colours, picture.width, picture.height, quality)
                    .map_err(|error| io::Error::other(error.to_string()))?;
                (data, Filter::DctDecode)
            }
            None => (compressed(&colours), Filter::FlateDecode),
        };
        self.out.object(|chunk| {
            let mut image = chunk.image_xobject(id, &data);
            image.filter(filter);
            image.width(picture.width as i32);
            image.height(picture.height as i32);
            image.color_space().device_rgb();
            image.bits_per_component(8);
            if let Some(mask) = mask {
                image.s_mask(mask);
            }
        })?;
        self.objects.push(id);
        Ok(self.objects.len() - 1)
    }

    /// A group of `content`, which lies within `bounds` (left, top, right and bottom), laid down at once covering
    /// `alpha` of what lies below: where its parts meet, nothing gets darker.
    pub(crate) fn group(
        &mut self,
        ops: &mut Ops,
        content: &Ops,
        bounds: [f64; 4],
        alpha: f32,
    ) -> io::Result<()> {
        let id = self.out.reserve();
        let mut inside = Ops::default();
        inside.raw("1 J 1 j");
        inside.append(content);
        let data = compressed(&inside.bytes);
        let resources = self.resources;
        let [left, top, right, bottom] = bounds.map(|it| it as f32);
        self.out.object(|chunk| {
            let mut form = chunk.form_xobject(id, &data);
            form.filter(Filter::FlateDecode);
            form.bbox(Rect::new(left, top, right, bottom));
            form.group().transparency().color_space().device_rgb();
            form.pair(Name(b"Resources"), resources);
        })?;
        self.objects.push(id);
        ops.raw("q");
        self.alpha(ops, alpha);
        ops.raw(&format!("/X{} Do Q", self.objects.len() - 1));
        Ok(())
    }

    /// Writes a page of `width` by `height` points with its content, and the maps on it that were placed on the earth.
    /// What its pictures and letters use is written once, for all pages, by [`Pdf::finish`].
    pub(crate) fn add_page(&mut self, page: Ops, (width, height): (f64, f64)) -> io::Result<()> {
        let (contents, page_id) = (self.out.reserve(), self.out.reserve());
        let data = compressed(&page.bytes);
        self.out.object(|chunk| {
            chunk.stream(contents, &data).filter(Filter::FlateDecode);
        })?;
        let viewports: Vec<Ref> = (std::mem::take(&mut self.viewports).iter())
            .map(|viewport| {
                let id = self.out.reserve();
                self.out.written(id, &viewport_object(viewport))?;
                Ok(id)
            })
            .collect::<io::Result<_>>()?;
        let (pages, resources) = (self.pages, self.resources);
        self.out.object(|chunk| {
            let mut page = chunk.page(page_id);
            page.parent(pages);
            page.media_box(Rect::new(0.0, 0.0, width as f32, height as f32));
            page.contents(contents);
            page.pair(Name(b"Resources"), resources);
            if !viewports.is_empty() {
                page.insert(Name(b"VP"))
                    .array()
                    .items(viewports.iter().copied());
            }
        })?;
        self.kids.push(page_id);
        Ok(())
    }

    /// Writes what the pages use, the tree of them and what the document says of itself, and gives the file back.
    pub(crate) fn finish(mut self, about: &About) -> io::Result<W> {
        let used = !self.glyphs.is_empty();
        if used {
            self.write_font()?;
        }
        let resources = self.resources;
        let (alphas, objects) = (
            std::mem::take(&mut self.alphas),
            std::mem::take(&mut self.objects),
        );
        let font = self.font;
        self.out.object(|chunk| {
            let mut dict = chunk.indirect(resources).dict();
            let mut states = dict.insert(Name(b"ExtGState")).dict();
            for alpha in &alphas {
                let name = format!("A{alpha}");
                let mut state = states.insert(Name(name.as_bytes())).dict();
                state.pair(Name(b"ca"), f32::from(*alpha) / 1000.0);
                state.pair(Name(b"CA"), f32::from(*alpha) / 1000.0);
            }
            states.finish();
            let mut named = dict.insert(Name(b"XObject")).dict();
            for (index, object) in objects.iter().enumerate() {
                let name = format!("X{index}");
                named.pair(Name(name.as_bytes()), *object);
            }
            named.finish();
            if used {
                dict.insert(Name(b"Font")).dict().pair(Name(b"F"), font);
            }
        })?;
        let (pages, catalog, info) = (self.pages, self.out.reserve(), self.out.reserve());
        let kids = std::mem::take(&mut self.kids);
        self.out.object(|chunk| {
            chunk
                .pages(pages)
                .kids(kids.iter().copied())
                .count(kids.len() as i32);
        })?;
        self.out.object(|chunk| {
            let mut dict = chunk.indirect(catalog).dict();
            dict.pair(Name(b"Type"), Name(b"Catalog"));
            dict.pair(Name(b"Pages"), pages);
        })?;
        let creator = format!("Geotiffy {}", env!("CARGO_PKG_VERSION"));
        let credits = about.credits.join("; ");
        self.out.object(|chunk| {
            let mut dict = chunk.indirect(info).dict();
            dict.pair(Name(b"Title"), TextStr(about.title));
            dict.pair(Name(b"Creator"), TextStr(&creator));
            dict.pair(Name(b"Producer"), TextStr(&creator));
            if !credits.is_empty() {
                dict.pair(Name(b"Copyright"), TextStr(&credits));
            }
        })?;
        self.out.finish(catalog, info)
    }

    /// The built-in font, whole, with the widths and characters of the letters used.
    fn write_font(&mut self) -> io::Result<()> {
        let font = FontRef::new(FONT).expect("the built-in font is whole");
        let metrics = font.metrics(Size::unscaled(), LocationRef::default());
        let units = f32::from(metrics.units_per_em);
        let per_thousand = |value: f32| value * 1000.0 / units;
        let widths = font.glyph_metrics(Size::unscaled(), LocationRef::default());
        let (descendant, descriptor, file, unicode) = (
            self.out.reserve(),
            self.out.reserve(),
            self.out.reserve(),
            self.out.reserve(),
        );
        const NAME: Name = Name(b"Ubuntu-Light");
        let system = SystemInfo {
            registry: Str(b"Adobe"),
            ordering: Str(b"Identity"),
            supplement: 0,
        };
        let font_id = self.font;
        self.out.object(|chunk| {
            chunk
                .type0_font(font_id)
                .base_font(NAME)
                .encoding_predefined(Name(b"Identity-H"))
                .descendant_font(descendant)
                .to_unicode(unicode);
        })?;
        let glyphs = &self.glyphs;
        self.out.object(|chunk| {
            let mut cid = chunk.cid_font(descendant);
            cid.subtype(CidFontType::Type2);
            cid.base_font(NAME);
            cid.system_info(system);
            cid.font_descriptor(descriptor);
            cid.cid_to_gid_map_predefined(Name(b"Identity"));
            let mut all = cid.widths();
            for &glyph in glyphs.keys() {
                let advance = widths.advance_width(skrifa::GlyphId::new(u32::from(glyph)));
                all.consecutive(glyph, [per_thousand(advance.unwrap_or(0.0))]);
            }
        })?;
        let bounds = metrics.bounds.unwrap_or_default();
        self.out.object(|chunk| {
            chunk
                .font_descriptor(descriptor)
                .name(NAME)
                .flags(FontFlags::NON_SYMBOLIC)
                .bbox(Rect::new(
                    per_thousand(bounds.x_min),
                    per_thousand(bounds.y_min),
                    per_thousand(bounds.x_max),
                    per_thousand(bounds.y_max),
                ))
                .italic_angle(0.0)
                .ascent(per_thousand(metrics.ascent))
                .descent(per_thousand(metrics.descent))
                .cap_height(per_thousand(metrics.cap_height.unwrap_or(metrics.ascent)))
                .stem_v(80.0)
                .font_file2(file);
        })?;
        let data = compressed(FONT);
        self.out.object(|chunk| {
            chunk
                .stream(file, &data)
                .filter(Filter::FlateDecode)
                .pair(Name(b"Length1"), FONT.len() as i32);
        })?;
        let mut map = UnicodeCmap::new(Name(b"Geotiffy-UTF16"), system);
        for (&glyph, &character) in glyphs {
            map.pair(glyph, character);
        }
        let map = map.finish();
        self.out.object(|chunk| {
            chunk.cmap(unicode, &map);
        })?;
        Ok(())
    }
}

/// What is drawn but not yet laid down: it is laid in one colour, at once.
#[derive(Default)]
struct Pending {
    ops: Ops,
    /// How many times it paints.
    paints: usize,
    /// How much of each pixel it covers, at most.
    strength: f32,
}

/// Corners joined by lines.
type Run = Vec<(f32, f32)>;

/// Lines, shapes and letters in pixels of a picture, written as the paths and text of a PDF.
pub(crate) struct PdfCanvas<'a, W: Write> {
    pdf: &'a mut Pdf<W>,
    target: &'a mut Ops,
    /// What lies farther out is cut off before it is written: left, top, right and bottom, in pixels.
    bounds: [f64; 4],
    /// The rings of the outline being added; the last one may not be closed yet.
    rings: Vec<Vec<(f64, f64)>>,
    is_open: bool,
    /// Lines being added, of one width, as runs of corners.
    lines: Option<(f32, Vec<Run>)>,
    pending: Pending,
    error: Option<io::Error>,
}

impl<'a, W: Write> PdfCanvas<'a, W> {
    /// Writing to `target`, in whose space places are pixels. What lies beyond `bounds` by more than half the widest line
    /// is not seen.
    pub(crate) fn new(pdf: &'a mut Pdf<W>, target: &'a mut Ops, bounds: [f64; 4]) -> Self {
        PdfCanvas {
            pdf,
            target,
            bounds,
            rings: Vec::new(),
            is_open: false,
            lines: None,
            pending: Pending::default(),
            error: None,
        }
    }

    /// Whether all of it could be written.
    pub(crate) fn finish(mut self) -> io::Result<()> {
        self.end_lines();
        match self.error.take() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn end_lines(&mut self) {
        let Some((width, runs)) = self.lines.take() else {
            return;
        };
        let ops = &mut self.pending.ops;
        ops.op(&[f64::from(width)], "w");
        for run in &runs {
            let mut corners = run.iter().map(|&(x, y)| [f64::from(x), f64::from(y)]);
            let first = corners.next().expect("a run has a corner");
            ops.op(&first, "m");
            for corner in corners {
                ops.op(&corner, "l");
            }
        }
        ops.raw("S");
        self.pending.paints += 1;
        self.pending.strength = self.pending.strength.max(1.0);
    }

    fn painted(&mut self, strength: f32) {
        self.pending.paints += 1;
        self.pending.strength = self.pending.strength.max(strength);
    }
}

impl<W: Write> Canvas for PdfCanvas<'_, W> {
    fn side(&mut self, from: (f64, f64), to: (f64, f64)) {
        let continues =
            self.is_open && self.rings.last().and_then(|ring| ring.last()) == Some(&from);
        if !continues {
            self.rings.push(vec![from]);
            self.is_open = true;
        }
        self.rings.last_mut().expect("a ring was begun").push(to);
    }

    fn close_ring(&mut self) {
        self.is_open = false;
    }

    fn fill(&mut self, strength: f32) {
        self.end_lines();
        self.is_open = false;
        let rings = std::mem::take(&mut self.rings);
        let mut any = false;
        for ring in rings {
            let ring = clipped(&ring, self.bounds);
            let Some((first, rest)) = ring.split_first() else {
                continue;
            };
            let ops = &mut self.pending.ops;
            ops.op(&[first.0, first.1], "m");
            for corner in rest {
                ops.op(&[corner.0, corner.1], "l");
            }
            ops.raw("h");
            any = true;
        }
        if any {
            self.pending.ops.raw("f*");
            self.painted(strength);
        }
    }

    fn line(&mut self, from: (f32, f32), to: (f32, f32), width: f32) {
        if from == to {
            self.end_lines();
            let ops = &mut self.pending.ops;
            ops.circle(
                (f64::from(from.0), f64::from(from.1)),
                f64::from(width) / 2.0,
            );
            ops.raw("f");
            self.painted(1.0);
            return;
        }
        if self.lines.as_ref().is_some_and(|(wide, _)| *wide != width) {
            self.end_lines();
        }
        let (_, runs) = self.lines.get_or_insert_with(|| (width, Vec::new()));
        match runs.last_mut() {
            Some(run) if run.last() == Some(&from) => run.push(to),
            _ => runs.push(vec![from, to]),
        }
    }

    fn edges(
        &mut self,
        writer: &Writer,
        written: &Written,
        from: (f32, f32),
        direction: (f32, f32),
        width: f32,
    ) {
        self.end_lines();
        let mut pen = Path {
            ops: &mut self.pending.ops,
            last: (0.0, 0.0),
        };
        writer.trace(written, from, direction, &mut pen);
        let ops = &mut self.pending.ops;
        ops.op(&[f64::from(width)], "w");
        ops.raw("B*");
        // Its fill and its line are two.
        self.pending.paints += 2;
        self.pending.strength = 1.0;
    }

    fn letters(
        &mut self,
        writer: &Writer,
        written: &Written,
        text: &str,
        from: (f32, f32),
        direction: (f32, f32),
        weight: f32,
    ) {
        self.end_lines();
        let mut ops = std::mem::take(&mut self.pending.ops);
        self.pdf
            .text(&mut ops, writer, written, text, from, direction, weight);
        self.pending.ops = ops;
        self.pending.paints += 2;
        self.pending.strength = 1.0;
    }

    fn lay(&mut self, colour: [u8; 3], alpha: f32) {
        self.end_lines();
        let pending = std::mem::take(&mut self.pending);
        if pending.ops.is_empty() {
            return;
        }
        let alpha = pending.strength * alpha;
        if alpha <= 0.0 {
            return;
        }
        let mut content = Ops::default();
        content.colour(colour);
        content.append(&pending.ops);
        // What paints once, or covers all below, cannot get darker where its parts meet.
        if pending.paints <= 1 || alpha >= 0.999 {
            self.target.raw("q");
            self.pdf.alpha(self.target, alpha);
            self.target.append(&content);
            self.target.raw("Q");
            return;
        }
        let [left, top, right, bottom] = self.bounds;
        if let Err(error) = self
            .pdf
            .group(self.target, &content, [left, top, right, bottom], alpha)
            && self.error.is_none()
        {
            self.error = Some(error);
        }
    }
}

/// The part of a ring that lies within `bounds`, cut along its edges: what lies inside is filled as before.
fn clipped(ring: &[(f64, f64)], [left, top, right, bottom]: [f64; 4]) -> Vec<(f64, f64)> {
    let mut corners = ring.to_vec();
    // Each edge in turn: what is inside, and where a side crosses it.
    type Inside = fn((f64, f64), f64) -> bool;
    type Across = fn((f64, f64), (f64, f64), f64) -> (f64, f64);
    let edges: [(Inside, Across, f64); 4] = [
        (|at, edge| at.0 >= edge, across_x, left),
        (|at, edge| at.0 <= edge, across_x, right),
        (|at, edge| at.1 >= edge, across_y, top),
        (|at, edge| at.1 <= edge, across_y, bottom),
    ];
    for (is_inside, across, edge) in edges {
        if corners.is_empty() {
            break;
        }
        let mut kept = Vec::with_capacity(corners.len());
        let mut before = *corners.last().expect("not empty");
        for &corner in &corners {
            match (is_inside(before, edge), is_inside(corner, edge)) {
                (true, true) => kept.push(corner),
                (true, false) => kept.push(across(before, corner, edge)),
                (false, true) => {
                    kept.push(across(before, corner, edge));
                    kept.push(corner);
                }
                (false, false) => {}
            }
            before = corner;
        }
        corners = kept;
    }
    corners
}

fn across_x(from: (f64, f64), to: (f64, f64), x: f64) -> (f64, f64) {
    let part = (x - from.0) / (to.0 - from.0);
    (x, from.1 + (to.1 - from.1) * part)
}

fn across_y(from: (f64, f64), to: (f64, f64), y: f64) -> (f64, f64) {
    let part = (y - from.1) / (to.1 - from.1);
    (from.0 + (to.0 - from.0) * part, y)
}

/// Writes the outlines of letters as a path.
struct Path<'a> {
    ops: &'a mut Ops,
    last: (f32, f32),
}

impl OutlinePen for Path<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.ops.op(&[f64::from(x), f64::from(y)], "m");
        self.last = (x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.ops.op(&[f64::from(x), f64::from(y)], "l");
        self.last = (x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        // The same curve with two handles, each two thirds of the way to the one.
        let (from, control) = (self.last, (cx0, cy0));
        let towards = |end: (f32, f32)| {
            (
                end.0 + (control.0 - end.0) * 2.0 / 3.0,
                end.1 + (control.1 - end.1) * 2.0 / 3.0,
            )
        };
        let (one, other) = (towards(from), towards((x, y)));
        self.curve_to(one.0, one.1, other.0, other.1, x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let numbers = [cx0, cy0, cx1, cy1, x, y].map(f64::from);
        self.ops.op(&numbers, "c");
        self.last = (x, y);
    }

    fn close(&mut self) {
        self.ops.raw("h");
    }
}
