//! A report as a document of its own: headings, text, tables, pictures and charts. A writer turns it into a file: HTML now, and
//! other forms, such as PDF, later, without changing what a report holds.

use std::fmt::Write as _;
use std::fs::File;
use std::io::Write as _;
use std::path::Path;

use crate::error::{Error, Result};
use crate::new_file::NewFile;
use crate::picture::Picture;

/// What a report says, from the top down.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub title: String,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading(String),
    Text(String),
    Table(ReportTable),
    Figure(Figure),
    Chart(Chart),
    /// A smaller heading, for one of many things of a kind.
    Subheading(String),
    /// A photo, with what it shows.
    Photo(Photo),
    /// What follows begins a new page when the report is printed.
    NewPage,
    /// Blocks that stay on one page when the report is printed, as long as they fit on one.
    Together(Vec<Block>),
    /// Two columns, the first the wider one, where there is room for them: on paper, and in a wide window.
    Beside(Vec<Block>, Vec<Block>),
}

/// A photo as a JPEG file, which holds nothing but its pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Photo {
    pub jpeg: Vec<u8>,
    pub width: usize,
    pub height: usize,
    pub caption: String,
    /// On paper it is at most this high, in millimetres, so that a known number of them fits a page.
    pub tallest: u16,
}

/// Rows of text beneath titles. Cells that are numbers line up on the right.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportTable {
    pub titles: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// A picture, with lines drawn over it in its own pixels, from the top left.
#[derive(Debug, Clone, PartialEq)]
pub struct Figure {
    pub picture: Picture,
    /// Closed rings.
    pub outlines: Vec<Vec<(f64, f64)>>,
    /// Points, drawn over the rings, the first one at the bottom.
    pub dots: Vec<Dot>,
    /// Texts, each beginning a little right of its place.
    pub labels: Vec<(String, (f64, f64))>,
    pub caption: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dot {
    pub place: (f64, f64),
    /// Red, green and blue.
    pub colour: [u8; 3],
}

/// Lines of values along a distance, such as a section.
#[derive(Debug, Clone, PartialEq)]
pub struct Chart {
    pub caption: String,
    /// What the distances across are, with their unit.
    pub across: String,
    /// The same for the values up.
    pub up: String,
    pub distances: Vec<f64>,
    pub lines: Vec<ChartLine>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChartLine {
    pub name: String,
    /// One for each distance. `None` where there is no data: the line has a gap there.
    pub values: Vec<Option<f64>>,
}

/// The colours of the lines of a chart, in this order: blue, orange, green, purple.
const INKS: [&str; 4] = ["#2f6fdb", "#e5702a", "#2e9e5b", "#8c5cc7"];

const CHART_WIDTH: f64 = 640.0;
const CHART_HEIGHT: f64 = 240.0;

impl Report {
    /// One HTML file that holds everything, its pictures too, and runs no script.
    pub fn html(&self) -> Result<String> {
        let mut html = String::new();
        let title = escaped(&self.title);
        html += "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n";
        html += "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n";
        // Nothing from elsewhere: no scripts, and pictures only from inside the file.
        html += "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\">\n";
        let _ = writeln!(html, "<title>{title}</title>");
        html += STYLE;
        let _ = writeln!(html, "</head>\n<body>\n<h1>{title}</h1>");
        blocks_html(&mut html, &self.blocks)?;
        html += "</body>\n</html>\n";
        Ok(html)
    }

    /// Writes it as a file of the kind its ending names: `.html` or `.htm`. A failure leaves an existing one as it was. `sources`
    /// are never replaced.
    pub fn save(&self, file: &Path, sources: &[&Path], overwrite: bool) -> Result<()> {
        let save = || {
            let ending = file
                .extension()
                .map(|it| it.to_string_lossy().to_lowercase());
            let text = match ending.as_deref() {
                Some("html" | "htm") => self.html()?,
                _ => return Err(Error::new("its name must end in .html")),
            };
            let new = NewFile::create(file, sources, overwrite)?;
            File::create_new(new.path())
                .and_then(|mut file| file.write_all(text.as_bytes()))
                .map_err(|error| Error::new(error.to_string()))?;
            new.finish()
        };
        save()
            .map_err(|error: Error| error.context(format_args!("cannot write {}", file.display())))
    }
}

fn blocks_html(html: &mut String, blocks: &[Block]) -> Result<()> {
    let mut blocks = blocks.iter().peekable();
    while let Some(block) = blocks.next() {
        match block {
            Block::Heading(text) => _ = writeln!(html, "<h2>{}</h2>", escaped(text)),
            Block::Subheading(text) => _ = writeln!(html, "<h3>{}</h3>", escaped(text)),
            Block::Text(text) => _ = writeln!(html, "<p>{}</p>", escaped(text)),
            Block::Table(table) => table_html(html, table),
            Block::Figure(figure) => figure_html(html, figure)?,
            Block::Chart(chart) => chart_html(html, chart),
            Block::Photo(photo) => photo_html(html, photo),
            // What stays together begins the page itself: a break of its own before it would leave a page empty when
            // it is longer than one.
            Block::NewPage => match blocks.next_if(|next| matches!(next, Block::Together(_))) {
                Some(Block::Together(together)) => together_html(html, together, true)?,
                _ => *html += "<div class=\"new-page\"></div>\n",
            },
            Block::Together(together) => together_html(html, together, false)?,
            Block::Beside(first, second) => {
                *html += "<div class=\"beside\">\n<div>\n";
                blocks_html(html, first)?;
                *html += "</div>\n<div>\n";
                blocks_html(html, second)?;
                *html += "</div>\n</div>\n";
            }
        }
    }
    Ok(())
}

fn together_html(html: &mut String, blocks: &[Block], new_page: bool) -> Result<()> {
    let class = match new_page {
        true => "together new-page",
        false => "together",
    };
    let _ = writeln!(html, "<section class=\"{class}\">");
    blocks_html(html, blocks)?;
    *html += "</section>\n";
    Ok(())
}

fn photo_html(html: &mut String, photo: &Photo) {
    let caption = escaped(&photo.caption);
    // The height on paper is a class, since the file allows no style but its own.
    let _ = writeln!(
        html,
        "<figure class=\"photo tall-{}\">\n<img width=\"{}\" height=\"{}\" alt=\"{caption}\" src=\"data:image/jpeg;base64,{}\">\n<figcaption>{caption}</figcaption>\n</figure>",
        tall_class(photo.tallest),
        photo.width,
        photo.height,
        base64(&photo.jpeg)
    );
}

/// The heights on paper that the style knows, in millimetres: the nearest one that is not higher, or the lowest.
const TALLEST: [u16; 4] = [45, 70, 110, 170];

fn tall_class(tallest: u16) -> u16 {
    let fitting = TALLEST.into_iter().rev().find(|it| *it <= tallest);
    fitting.unwrap_or(TALLEST[0])
}

const STYLE: &str = "<style>
body { font-family: system-ui, sans-serif; color: #1d1d1f; max-width: 60rem; margin: 2rem auto; padding: 0 1rem; line-height: 1.45; }
h1 { font-size: 1.6rem; } h2 { font-size: 1.25rem; margin-top: 2.2rem; border-top: 1px solid #ddd; padding-top: 1rem; }
table { border-collapse: collapse; margin: 1rem 0; font-variant-numeric: tabular-nums; }
th, td { padding: 0.3rem 0.7rem; border-bottom: 1px solid #e3e3e3; text-align: left; }
th { font-weight: 600; border-bottom: 2px solid #bbb; } td.number { text-align: right; }
figure { margin: 1rem 0; } figcaption { color: #555; font-size: 0.9rem; }
svg text { font-family: system-ui, sans-serif; font-size: 12px; fill: #444; }
h3 { font-size: 1.1rem; margin-top: 1.6rem; } p { white-space: pre-line; }
figure.photo { display: inline-block; vertical-align: top; margin: 0.5rem 1rem 0.5rem 0; max-width: 100%; }
figure.photo img { max-width: 100%; height: auto; max-height: 32rem; width: auto; display: block; }
.new-page { border-top: 1px dashed #bbb; margin-top: 2.5rem; padding-top: 1rem; }
.beside { display: grid; grid-template-columns: 3fr 2fr; gap: 0 1.5rem; align-items: start; }
@media screen and (max-width: 44rem) { .beside { display: block; } }
@page { margin: 15mm; }
@media print { body { margin: 0; padding: 0; max-width: none; } h2 { break-before: auto; } h2, h3 { break-after: avoid; }
figure, table, tr, section.together { break-inside: avoid; } svg { max-width: 100%; height: auto; }
.new-page { break-before: page; border: 0; margin: 0; padding: 0; }
figure.tall-45, figure.tall-70 { max-width: 46%; } .beside figure.photo { max-width: 100%; }
figure.tall-45 img { max-height: 45mm; } figure.tall-70 img { max-height: 70mm; } figure.tall-110 img { max-height: 110mm; } figure.tall-170 img { max-height: 170mm; } }
</style>
";

fn table_html(html: &mut String, table: &ReportTable) {
    *html += "<table>\n<thead><tr>";
    for title in &table.titles {
        let _ = write!(html, "<th>{}</th>", escaped(title));
    }
    *html += "</tr></thead>\n<tbody>\n";
    for row in &table.rows {
        *html += "<tr>";
        for cell in row {
            match is_number(cell) {
                true => _ = write!(html, "<td class=\"number\">{}</td>", escaped(cell)),
                false => _ = write!(html, "<td>{}</td>", escaped(cell)),
            }
        }
        *html += "</tr>\n";
    }
    *html += "</tbody>\n</table>\n";
}

/// Whether a cell holds a number, with spaces between its thousands.
fn is_number(cell: &str) -> bool {
    let digits: String = cell
        .chars()
        .filter(|it| !matches!(it, ' ' | '\u{202f}'))
        .collect();
    !digits.is_empty() && digits.parse::<f64>().is_ok()
}

fn figure_html(html: &mut String, figure: &Figure) -> Result<()> {
    let picture = &figure.picture;
    let mut png = Vec::new();
    picture
        .write_png(&mut png, &[])
        .map_err(|error| Error::new(error.to_string()))?;
    let (width, height) = (picture.width, picture.height);
    let _ = writeln!(
        html,
        "<figure>\n<svg width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" role=\"img\" aria-label=\"{}\">",
        escaped(&figure.caption)
    );
    let _ = writeln!(
        html,
        "<image width=\"{width}\" height=\"{height}\" href=\"data:image/png;base64,{}\"/>",
        base64(&png)
    );
    for ring in &figure.outlines {
        let points: Vec<String> = (ring.iter())
            .map(|(x, y)| format!("{x:.1},{y:.1}"))
            .collect();
        let points = points.join(" ");
        // White under black, to be seen over light and dark alike.
        let _ = writeln!(
            html,
            "<polygon points=\"{points}\" fill=\"none\" stroke=\"#fff\" stroke-width=\"4\"/>\n<polygon points=\"{points}\" fill=\"none\" stroke=\"#111\" stroke-width=\"1.6\"/>"
        );
    }
    for Dot { place, colour } in &figure.dots {
        let [red, green, blue] = colour;
        let _ = writeln!(
            html,
            "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"4\" fill=\"#{red:02x}{green:02x}{blue:02x}\" stroke=\"#111\"/>",
            place.0, place.1
        );
    }
    for (text, (x, y)) in &figure.labels {
        // Begins at the other side where it would leave the picture.
        let (at, anchor) = match *x > width as f64 * 0.8 {
            true => (x - 7.0, "end"),
            false => (x + 7.0, "start"),
        };
        let _ = writeln!(
            html,
            "<text x=\"{at:.1}\" y=\"{:.1}\" text-anchor=\"{anchor}\" style=\"fill:#111;stroke:#fff;stroke-width:3px;paint-order:stroke\">{}</text>",
            y + 4.0,
            escaped(text)
        );
    }
    let _ = writeln!(
        html,
        "</svg>\n<figcaption>{}</figcaption>\n</figure>",
        escaped(&figure.caption)
    );
    Ok(())
}

fn chart_html(html: &mut String, chart: &Chart) {
    let values = (chart.lines.iter()).flat_map(|line| line.values.iter().flatten());
    let (low, high) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), &it| {
        (low.min(it), high.max(it))
    });
    let first = chart.distances.first().copied().unwrap_or(0.0);
    let last = chart.distances.last().copied().unwrap_or(0.0);
    let _ = writeln!(html, "<figure>");
    if !(low <= high && last > first) {
        let _ = writeln!(
            html,
            "<p>There is no data along it.</p>\n<figcaption>{}</figcaption>\n</figure>",
            escaped(&chart.caption)
        );
        return;
    }
    let (low, high) = match high > low {
        true => (low - (high - low) * 0.05, high + (high - low) * 0.05),
        false => (low - 1.0, high + 1.0),
    };
    let (left, right, top, bottom) = (64.0, CHART_WIDTH - 16.0, 16.0, CHART_HEIGHT - 40.0);
    let x = |distance: f64| left + (distance - first) / (last - first) * (right - left);
    let y = |value: f64| bottom - (value - low) / (high - low) * (bottom - top);
    let _ = writeln!(
        html,
        "<svg width=\"{CHART_WIDTH}\" height=\"{CHART_HEIGHT}\" viewBox=\"0 0 {CHART_WIDTH} {CHART_HEIGHT}\" role=\"img\" aria-label=\"{}\">",
        escaped(&chart.caption)
    );
    // Thin lines at the lowest and highest values and at the axis, with their numbers.
    for value in [low, high] {
        let _ = writeln!(
            html,
            "<line x1=\"{left}\" x2=\"{right}\" y1=\"{0:.1}\" y2=\"{0:.1}\" stroke=\"#e3e3e3\"/>\n<text x=\"{1}\" y=\"{2:.1}\" text-anchor=\"end\">{3}</text>",
            y(value),
            left - 6.0,
            y(value) + 4.0,
            short(value, low.abs().max(high.abs()))
        );
    }
    let _ = writeln!(
        html,
        "<line x1=\"{left}\" x2=\"{right}\" y1=\"{bottom}\" y2=\"{bottom}\" stroke=\"#999\"/>"
    );
    for distance in [first, last] {
        let anchor = if distance == first { "start" } else { "end" };
        let _ = writeln!(
            html,
            "<text x=\"{:.1}\" y=\"{}\" text-anchor=\"{anchor}\">{}</text>",
            x(distance),
            bottom + 16.0,
            short(distance, first.abs().max(last.abs()))
        );
    }
    let _ = writeln!(
        html,
        "<text x=\"{:.1}\" y=\"{}\" text-anchor=\"middle\">{}</text>",
        (left + right) / 2.0,
        bottom + 32.0,
        escaped(&chart.across)
    );
    let _ = writeln!(
        html,
        "<text x=\"14\" y=\"{:.1}\" text-anchor=\"middle\" transform=\"rotate(-90 14 {:.1})\">{}</text>",
        (top + bottom) / 2.0,
        (top + bottom) / 2.0,
        escaped(&chart.up)
    );
    for (index, line) in chart.lines.iter().enumerate() {
        let ink = INKS[index % INKS.len()];
        let mut piece: Vec<String> = Vec::new();
        let mut pieces = Vec::new();
        for (distance, value) in chart.distances.iter().zip(&line.values) {
            match value {
                Some(value) => piece.push(format!("{:.1},{:.1}", x(*distance), y(*value))),
                None => pieces.push(std::mem::take(&mut piece)),
            }
        }
        pieces.push(piece);
        for piece in pieces.iter().filter(|it| !it.is_empty()) {
            let _ = writeln!(
                html,
                "<polyline points=\"{}\" fill=\"none\" stroke=\"{ink}\" stroke-width=\"2\"/>",
                piece.join(" ")
            );
        }
    }
    let _ = writeln!(html, "</svg>");
    if chart.lines.len() > 1 {
        let keys: Vec<String> = (chart.lines.iter().enumerate())
            .map(|(index, line)| {
                format!(
                    "<span style=\"color:{}\">&#9644;</span> {}",
                    INKS[index % INKS.len()],
                    escaped(&line.name)
                )
            })
            .collect();
        let _ = writeln!(html, "<div>{}</div>", keys.join(" &nbsp; "));
    }
    let _ = writeln!(
        html,
        "<figcaption>{}</figcaption>\n</figure>",
        escaped(&chart.caption)
    );
}

/// A number for an axis: as many decimals as the largest number of that axis asks for, so that both ends have as many.
fn short(value: f64, largest: f64) -> String {
    let decimals = match largest {
        size if size >= 100.0 => 0,
        size if size >= 1.0 => 1,
        _ => 3,
    };
    format!("{value:.decimals$}")
}

/// A number with a narrow space between its thousands, as many style guides ask, and so many decimals.
pub fn grouped(value: f64, decimals: usize) -> String {
    let text = format!("{:.decimals$}", value.abs());
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let mut digits = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            digits.push('\u{202f}');
        }
        digits.push(digit);
    }
    let sign = if value < 0.0 && text.chars().any(|it| ('1'..='9').contains(&it)) {
        "-"
    } else {
        ""
    };
    match part.is_empty() {
        true => format!("{sign}{digits}"),
        false => format!("{sign}{digits}.{part}"),
    }
}

/// Text as HTML shows it, also inside the quotes of an attribute: a name such as `<script>` stays a name.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\'' => out += "&#39;",
            letter if letter.is_control() && letter != '\n' && letter != '\t' => out.push(' '),
            letter => out.push(letter),
        }
    }
    out
}

/// Bytes as the letters of base64, for a picture inside the file.
fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let three = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let number = u32::from(three[0]) << 16 | u32::from(three[1]) << 8 | u32::from(three[2]);
        for place in 0..4 {
            match place <= chunk.len() {
                true => out.push(LETTERS[(number >> (18 - 6 * place) & 63) as usize] as char),
                false => out.push('='),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_is_that_of_the_standard() {
        // RFC 4648, section 10.
        for (bytes, letters) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(bytes.as_bytes()), letters);
        }
    }

    #[test]
    fn a_photo_is_as_high_on_paper_as_the_style_knows() {
        assert_eq!(
            [30, 45, 69, 70, 120, 400].map(tall_class),
            [45, 45, 45, 70, 110, 170]
        );
        for tallest in TALLEST {
            assert!(STYLE.contains(&format!("figure.tall-{tallest} img")));
        }
    }

    #[test]
    fn text_from_files_is_never_markup() {
        assert_eq!(
            escaped("<script>alert('x')</script> & \"y\""),
            "&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt; &amp; &quot;y&quot;"
        );
    }

    #[test]
    fn both_ends_of_an_axis_have_as_many_decimals() {
        assert_eq!([short(0.0, 92.0), short(92.0, 92.0)], ["0.0", "92.0"]);
        assert_eq!([short(0.0, 109.0), short(109.4, 109.4)], ["0", "109"]);
        assert_eq!([short(0.25, 0.5), short(-0.5, 0.5)], ["0.250", "-0.500"]);
    }

    #[test]
    fn numbers_have_spaces_between_their_thousands() {
        assert_eq!(
            grouped(1_355_971_322.25, 1),
            "1\u{202f}355\u{202f}971\u{202f}322.2"
        );
        assert_eq!(grouped(-1234.5, 0), "-1\u{202f}234");
        assert_eq!(grouped(999.0, 2), "999.00");
        assert_eq!(grouped(-0.001, 1), "0.0");
        assert!(is_number("1\u{202f}234.5") && !is_number("pile 3") && !is_number(""));
    }
}
