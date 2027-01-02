use std::error::Error;
use std::path::PathBuf;

use clap::Args;
use geotiffy_core::{
    LONGEST_PHOTO_PICTURE, MarkColour, MarkKind, PhotoMark, keep_marks, photo_facts, photo_marks,
    save_marked,
};
use serde_json::json;

use crate::output;

#[derive(Args)]
pub struct Arguments {
    /// The photo, a JPEG or PNG picture, such as a copy in the folder beside a file of findings. It is never changed:
    /// its marks are kept in a file beside it, whose name is that of the photo with .marks behind it
    photo: PathBuf,
    /// Draw an arrow from its tail to its tip. Places are fractions of the picture as it is seen upright: across from the
    /// left, and down from the top, each from 0 to 1. Can be given several times, as the other marks can
    #[arg(long, value_name = "ACROSS,DOWN,ACROSS,DOWN", value_parser = places::<4>, allow_hyphen_values = true)]
    arrow: Vec<[f64; 4]>,
    /// Draw the circle or oval that fills the box between two corners
    #[arg(long, value_name = "ACROSS,DOWN,ACROSS,DOWN", value_parser = places::<4>, allow_hyphen_values = true)]
    circle: Vec<[f64; 4]>,
    /// Hide the box between two corners, for good wherever the photo is shown: large squares of one colour each
    #[arg(long, value_name = "ACROSS,DOWN,ACROSS,DOWN", value_parser = places::<4>, allow_hyphen_values = true)]
    blur: Vec<[f64; 4]>,
    /// Write text with its top left corner at a place: the place, a comma, and the words
    #[arg(long, value_name = "ACROSS,DOWN,WORDS", value_parser = text, allow_hyphen_values = true)]
    text: Vec<([f64; 2], String)>,
    /// The colour of the arrows, circles and text that this adds: red, yellow, white or black
    #[arg(long, value_name = "COLOUR", value_parser = colour, default_value = "red")]
    colour: MarkColour,
    /// Take a mark away, by its number in the list. Can be given several times
    #[arg(long, value_name = "NUMBER")]
    remove: Vec<usize>,
    /// Take all marks away, before any that this adds
    #[arg(long)]
    clear: bool,
    /// Save the photo with its marks on it as a picture of its own, a JPEG or, when the name ends in .png, a PNG. It holds
    /// pixels and nothing else: not where the photo was taken, nor when or with what
    #[arg(long, value_name = "FILE")]
    save: Option<PathBuf>,
    /// For --save: the longest side of the picture in pixels, at most
    #[arg(long, value_name = "PIXELS", requires = "save", default_value_t = LONGEST_PHOTO_PICTURE, value_parser = longest)]
    longest: usize,
    /// For --save: replace a file that exists
    #[arg(long, requires = "save")]
    overwrite: bool,
    /// Print the marks as JSON
    #[arg(long)]
    json: bool,
}

fn places<const COUNT: usize>(text: &str) -> Result<[f64; COUNT], String> {
    let numbers: Result<Vec<f64>, _> = text.split(',').map(|it| it.trim().parse()).collect();
    (numbers.ok())
        .filter(|numbers| numbers.iter().all(|it| it.is_finite()))
        .and_then(|numbers| numbers.try_into().ok())
        .ok_or_else(|| format!("{COUNT} numbers with commas between them"))
}

fn text(text: &str) -> Result<([f64; 2], String), String> {
    let wrong = || "two numbers and the words, with commas between them".to_owned();
    let mut parts = text.splitn(3, ',');
    let place = [parts.next(), parts.next()].map(|it| it.unwrap_or_default());
    let place = places::<2>(&place.join(",")).map_err(|_| wrong())?;
    Ok((place, parts.next().ok_or_else(wrong)?.to_owned()))
}

fn longest(text: &str) -> Result<usize, String> {
    (text.parse().ok())
        .filter(|pixels| *pixels >= 1)
        .ok_or_else(|| "a whole number of pixels, 1 or more".to_owned())
}

fn colour(text: &str) -> Result<MarkColour, String> {
    MarkColour::named(text).ok_or_else(|| "red, yellow, white or black".to_owned())
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let photo = &arguments.photo;
    // A photo that is not there has no marks file either, and would seem to have no marks.
    if !photo.is_file() {
        return Err(format!("the photo {} is not there", photo.display()).into());
    }
    // Marks beside a file that is no photo would never be drawn.
    photo_facts(photo)?;
    // --clear also takes away marks that cannot be read, which nothing else mends.
    let (mut marks, is_damaged) = match photo_marks(photo) {
        Ok(marks) => (marks, false),
        Err(_) if arguments.clear => (Vec::new(), true),
        Err(error) => return Err(error.into()),
    };
    let before = marks.clone();
    for number in &arguments.remove {
        if !(1..=marks.len()).contains(number) {
            return Err(format!("{} has no mark {number}", photo.display()).into());
        }
    }
    let mut at = 0;
    marks.retain(|_| {
        at += 1;
        !arguments.clear && !arguments.remove.contains(&at)
    });
    let boxes = [
        (MarkKind::Arrow, &arguments.arrow),
        (MarkKind::Circle, &arguments.circle),
        (MarkKind::Blur, &arguments.blur),
    ];
    for (kind, places) in boxes {
        marks.extend(places.iter().map(|place| PhotoMark {
            kind,
            from: (place[0], place[1]),
            to: Some((place[2], place[3])),
            words: String::new(),
            colour: arguments.colour,
        }));
    }
    marks.extend(arguments.text.iter().map(|(place, words)| PhotoMark {
        kind: MarkKind::Text,
        from: (place[0], place[1]),
        to: None,
        words: words.clone(),
        colour: arguments.colour,
    }));
    if marks != before || is_damaged {
        keep_marks(photo, &marks)?;
        // As they are kept: inside the picture, and text on one line.
        marks = photo_marks(photo)?;
    }
    if let Some(result) = &arguments.save {
        save_marked(photo, result, arguments.longest, arguments.overwrite)?;
    }
    if arguments.json {
        let marks: Vec<_> = (marks.iter())
            .map(|mark| {
                json!({
                    "kind": mark.kind.name(),
                    "from": [mark.from.0, mark.from.1],
                    "to": mark.to.map(|to| [to.0, to.1]),
                    "words": (mark.kind == MarkKind::Text).then_some(&mark.words),
                    "colour": (mark.kind != MarkKind::Blur).then(|| mark.colour.name()),
                })
            })
            .collect();
        return output::print_json(&json!({
            "photo": photo,
            "marks": marks,
            "saved": arguments.save,
        }));
    }
    let mut text = String::new();
    for (number, mark) in marks.iter().enumerate() {
        let place = |(across, down): (f64, f64)| format!("{across:.3}, {down:.3}");
        let what = match (mark.kind, mark.to) {
            (MarkKind::Text, _) | (_, None) => {
                format!("at {}: {}", place(mark.from), mark.words)
            }
            (_, Some(to)) => format!("from {} to {}", place(mark.from), place(to)),
        };
        let colour = match mark.kind {
            MarkKind::Blur => String::new(),
            _ => format!(", {}", mark.colour.name()),
        };
        text += &format!("{:>3}  {}{colour}, {what}\n", number + 1, mark.kind.name());
    }
    text += &match marks.len() {
        0 => "No marks\n".to_owned(),
        1 => "1 mark\n".to_owned(),
        count => format!("{count} marks\n"),
    };
    if let Some(result) = &arguments.save {
        text += &format!("Saved {}\n", result.display());
    }
    output::print(&text)
}
