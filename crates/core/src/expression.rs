//! Expressions over the columns of features, such as `height > 10 and kind = 'roof'`, for selecting features,
//! filtering a table and calculating a column.
//!
//! A column is named bare or in double quotes, a text is in single quotes (two of them stand for one inside it), and
//! `$area`, `$length`, `$perimeter`, `$x` and `$y` measure the shape. A feature without an entry in a column has none
//! (`null`) there, and so has every result that it has part in, but for `is null`, `coalesce`, `if`, and `and` and `or`
//! when their other side decides alone.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::fmt::Write;
use std::ops::Range;

use crate::error::{Error, Result, printable};
use crate::features::{Entry, Features, Holds, ShapeKind};
use crate::formula::Mistake;
use crate::job::{OnProgress, report};
use crate::ruler::Ruler;

/// The most letters in an expression.
const LONGEST: usize = 10_000;

/// How deep brackets, signs and functions can lie in each other.
const DEEPEST: usize = 100;

/// How many signs an expression can join its parts with. A long sum lies in itself, and letting go of it takes room on
/// the stack for each part.
const MOST_JOINED: usize = 1000;

/// Up to here, each whole number is one of 64 bits with a fraction: 2^53.
const LARGEST_EXACT: u64 = 1 << 53;

/// How many features are looked at between two reports of progress.
const BETWEEN_REPORTS: usize = 4096;

/// What to work out for each feature.
#[derive(Debug, Clone, PartialEq)]
pub struct Expression {
    text: String,
    root: Node,
    /// The columns it names, each once, in the order they come.
    names: Vec<String>,
}

/// What an expression gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Number,
    Text,
    /// True or false.
    Truth,
    /// Only `null` itself, which goes with any of them.
    Null,
}

/// What an expression gives for one feature.
#[derive(Debug, Clone, PartialEq)]
pub enum Value<'a> {
    Null,
    Number(f64),
    /// A whole number so large that [`Value::Number`] could be another one, such as a long identifier.
    Whole(i64),
    Text(Cow<'a, str>),
    Truth(bool),
}

/// An expression, with its columns found in the features it is worked out for.
pub struct Bound<'a> {
    expression: &'a Expression,
    features: &'a Features,
    /// For each of the names, its column.
    columns: Vec<usize>,
    kind: Kind,
    /// Only when the expression measures.
    ruler: Option<Ruler>,
}

#[derive(Debug, Clone, PartialEq)]
enum Node {
    Null,
    Number(f64),
    Whole(i64),
    Text(String),
    Truth(bool),
    /// One of the names.
    Column(usize, Range<usize>),
    Measure(Measure),
    Minus(Box<Node>, Range<usize>),
    Not(Box<Node>, Range<usize>),
    Two(Two, Box<Node>, Box<Node>, Range<usize>),
    Like {
        value: Box<Node>,
        pattern: Box<Node>,
        any_case: bool,
        negated: bool,
        place: Range<usize>,
    },
    IsNull {
        value: Box<Node>,
        negated: bool,
    },
    In {
        value: Box<Node>,
        list: Vec<Node>,
        negated: bool,
        place: Range<usize>,
    },
    Call(Function, Vec<Node>, Range<usize>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Measure {
    Area,
    Length,
    Perimeter,
    X,
    Y,
}

const MEASURES: [(&str, Measure); 5] = [
    ("area", Measure::Area),
    ("length", Measure::Length),
    ("perimeter", Measure::Perimeter),
    ("x", Measure::X),
    ("y", Measure::Y),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Two {
    Or,
    And,
    Same,
    Other,
    Less,
    LessOrSame,
    More,
    MoreOrSame,
    Plus,
    Minus,
    Times,
    Over,
    Remainder,
    Join,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Function {
    Abs,
    Floor,
    Ceil,
    Sqrt,
    Round,
    Min,
    Max,
    Lower,
    Upper,
    Trim,
    Length,
    Coalesce,
    If,
}

/// Each with how many values it takes at least and at most.
const FUNCTIONS: [(&str, Function, usize, usize); 13] = [
    ("abs", Function::Abs, 1, 1),
    ("floor", Function::Floor, 1, 1),
    ("ceil", Function::Ceil, 1, 1),
    ("sqrt", Function::Sqrt, 1, 1),
    ("round", Function::Round, 1, 2),
    ("min", Function::Min, 1, usize::MAX),
    ("max", Function::Max, 1, usize::MAX),
    ("lower", Function::Lower, 1, 1),
    ("upper", Function::Upper, 1, 1),
    ("trim", Function::Trim, 1, 1),
    ("length", Function::Length, 1, 1),
    ("coalesce", Function::Coalesce, 1, usize::MAX),
    ("if", Function::If, 3, 3),
];

impl Expression {
    pub fn parse(text: &str) -> std::result::Result<Self, Mistake> {
        if text.len() > LONGEST {
            let message = format!("an expression has at most {LONGEST} letters");
            return Err(Mistake::new(text, 0..text.len(), message));
        }
        let mut reader = Reader {
            text,
            at: 0,
            token: Token::End,
            place: 0..0,
            depth: 0,
            joined: 0,
            names: Vec::new(),
        };
        reader.advance()?;
        if reader.token == Token::End {
            return Err(Mistake::new(text, 0..text.len(), "the expression is empty"));
        }
        let root = reader.or()?;
        if reader.token != Token::End {
            return Err(reader.unexpected("expected the end, not"));
        }
        Ok(Expression {
            text: text.to_owned(),
            root,
            names: reader.names,
        })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Finds the columns it names in these features, and checks that each part is given what it can work with.
    pub fn bind<'a>(&'a self, features: &'a Features) -> Result<Bound<'a>> {
        let all = &features.info().columns;
        let mut columns = Vec::with_capacity(self.names.len());
        for name in &self.names {
            let exact = all.iter().position(|column| column.name == *name);
            let found = exact.or_else(|| {
                let mut alike = (all.iter().enumerate())
                    .filter(|(_, column)| column.name.to_lowercase() == name.to_lowercase());
                match (alike.next(), alike.next()) {
                    (Some((index, _)), None) => Some(index),
                    _ => None,
                }
            });
            let Some(index) = found else {
                let known = match all.is_empty() {
                    true => "the features have no columns".to_owned(),
                    false => {
                        let names = all
                            .iter()
                            .map(|column| format!("\"{}\"", printable(&column.name)));
                        format!("the columns are {}", listed(names))
                    }
                };
                return Err(Error::new(format!(
                    "there is no column \"{}\": {known}. A text goes in single quotes, as '{}'",
                    printable(name),
                    printable(name)
                )));
            };
            columns.push(index);
        }
        let holds = |slot: usize| all[columns[slot]].holds;
        let kind = kind_of(&self.root, &holds).map_err(|mistake| self.wrong(mistake))?;
        let ruler = match self.measures() {
            true => Some(Ruler::new(features.info().crs.as_ref())?),
            false => None,
        };
        Ok(Bound {
            expression: self,
            features,
            columns,
            kind,
            ruler,
        })
    }

    fn measures(&self) -> bool {
        fn measures(node: &Node) -> bool {
            match node {
                Node::Measure(_) => true,
                Node::Null
                | Node::Number(_)
                | Node::Whole(_)
                | Node::Text(_)
                | Node::Truth(_)
                | Node::Column(..) => false,
                Node::Minus(one, _) | Node::Not(one, _) | Node::IsNull { value: one, .. } => {
                    measures(one)
                }
                Node::Two(_, one, other, _)
                | Node::Like {
                    value: one,
                    pattern: other,
                    ..
                } => measures(one) || measures(other),
                Node::In { value, list, .. } => measures(value) || list.iter().any(measures),
                Node::Call(_, values, _) => values.iter().any(measures),
            }
        }
        measures(&self.root)
    }

    fn wrong(&self, (place, message): (Range<usize>, String)) -> Error {
        let mistake = Mistake::new(&self.text, place, message);
        Error::new(format!("the expression is wrong {mistake}"))
    }
}

impl Features {
    /// The features, of `among` or of all, for which the expression is true, in their order.
    pub fn select(
        &self,
        expression: &Expression,
        among: Option<&[usize]>,
        on_progress: OnProgress,
    ) -> Result<Vec<usize>> {
        let bound = expression.bind(self)?;
        if !matches!(bound.kind, Kind::Truth | Kind::Null) {
            let gives = match bound.kind {
                Kind::Number => "a number",
                _ => "a text",
            };
            return Err(Error::new(format!(
                "the expression gives {gives}, not true or false: compare it with something, such as {} > 10",
                printable(expression.text())
            )));
        }
        let all = among.map_or(self.len(), <[usize]>::len);
        let row = |index: usize| among.map_or(index, |among| among[index]);
        let mut selected = Vec::new();
        for index in 0..all {
            if index % BETWEEN_REPORTS == 0 {
                report(on_progress, index, all)?;
            }
            if bound.value(row(index)) == Value::Truth(true) {
                selected.push(row(index));
            }
        }
        Ok(selected)
    }
}

impl<'a> Bound<'a> {
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// What it gives for a feature, counted from 0.
    pub fn value(&self, feature: usize) -> Value<'a> {
        self.of(&self.expression.root, feature)
    }

    fn of(&self, node: &'a Node, feature: usize) -> Value<'a> {
        match node {
            Node::Null => Value::Null,
            Node::Number(value) => Value::Number(*value),
            Node::Whole(value) => Value::whole(*value),
            Node::Text(text) => Value::Text(Cow::Borrowed(text)),
            Node::Truth(value) => Value::Truth(*value),
            Node::Column(slot, _) => match self.features.entry(feature, self.columns[*slot]) {
                None => Value::Null,
                Some(Entry::Text(text)) => Value::Text(Cow::Borrowed(text)),
                Some(Entry::Whole(value)) => Value::whole(value),
                Some(Entry::Number(value)) => number(value),
            },
            Node::Measure(measure) => self.measure(*measure, feature),
            Node::Minus(one, _) => match self.of(one, feature) {
                Value::Number(value) => Value::Number(-value),
                Value::Whole(value) => match value.checked_neg() {
                    Some(value) => Value::Whole(value),
                    None => Value::Number(-(value as f64)),
                },
                _ => Value::Null,
            },
            Node::Not(one, _) => match self.of(one, feature) {
                Value::Truth(value) => Value::Truth(!value),
                _ => Value::Null,
            },
            Node::Two(..) => {
                // A long sum lies in itself on its left: from the inside out, without a call for each part.
                let (first, rest) = chain(node);
                let mut value = self.of(first, feature);
                for (two, other, _) in rest {
                    value = match two {
                        Two::And | Two::Or => {
                            // The side that decides alone: false for "and", true for "or".
                            let decides = Value::Truth(two == Two::Or);
                            if value == decides {
                                continue;
                            }
                            match (value, self.of(other, feature)) {
                                (_, second) if second == decides => decides,
                                (Value::Truth(_), Value::Truth(_)) => Value::Truth(two == Two::And),
                                _ => Value::Null,
                            }
                        }
                        _ => two_values(two, value, self.of(other, feature)),
                    };
                }
                value
            }
            Node::Like {
                value,
                pattern,
                any_case,
                negated,
                ..
            } => match (self.of(value, feature), self.of(pattern, feature)) {
                (Value::Text(text), Value::Text(pattern)) => {
                    let found = match any_case {
                        true => is_like(&text.to_lowercase(), &pattern.to_lowercase()),
                        false => is_like(&text, &pattern),
                    };
                    Value::Truth(found != *negated)
                }
                _ => Value::Null,
            },
            Node::IsNull { value, negated } => {
                Value::Truth((self.of(value, feature) == Value::Null) != *negated)
            }
            Node::In {
                value,
                list,
                negated,
                ..
            } => {
                let value = self.of(value, feature);
                if value == Value::Null {
                    return Value::Null;
                }
                let mut has_null = false;
                for one in list {
                    match self.of(one, feature) {
                        Value::Null => has_null = true,
                        one if same(&value, &one) == Some(true) => return Value::Truth(!negated),
                        _ => {}
                    }
                }
                match has_null {
                    true => Value::Null,
                    false => Value::Truth(*negated),
                }
            }
            Node::Call(function, values, _) => self.call(*function, values, feature),
        }
    }

    fn call(&self, function: Function, values: &'a [Node], feature: usize) -> Value<'a> {
        let value = |index: usize| self.of(&values[index], feature);
        let with_number = |work: fn(f64) -> f64| match value(0).rounded() {
            Value::Number(one) => number(work(one)),
            _ => Value::Null,
        };
        let with_text = |work: fn(&str) -> String| match value(0) {
            Value::Text(text) => Value::Text(Cow::Owned(work(&text))),
            _ => Value::Null,
        };
        match function {
            Function::Abs => match value(0) {
                Value::Whole(value) if value > i64::MIN => Value::Whole(value.abs()),
                _ => with_number(f64::abs),
            },
            Function::Floor | Function::Ceil if matches!(value(0), Value::Whole(_)) => value(0),
            Function::Floor => with_number(f64::floor),
            Function::Ceil => with_number(f64::ceil),
            Function::Sqrt => with_number(f64::sqrt),
            Function::Round => {
                let places = match values.len() {
                    1 => Value::Number(0.0),
                    _ => value(1),
                };
                match (value(0), places) {
                    (Value::Whole(one), Value::Number(places)) if places.round() >= 0.0 => {
                        Value::Whole(one)
                    }
                    (Value::Whole(one), Value::Number(places)) if places.abs() <= 15.0 => {
                        let step = 10i128.pow(-places.round() as u32);
                        let half = step / 2 * i128::from(one.signum());
                        let rounded = (i128::from(one) + half) / step * step;
                        i64::try_from(rounded).map_or(number(rounded as f64), Value::whole)
                    }
                    (Value::Number(one), Value::Number(places)) if places.abs() <= 15.0 => {
                        let scale = 10f64.powi(places.round() as i32);
                        number((one * scale).round() / scale)
                    }
                    _ => Value::Null,
                }
            }
            Function::Min | Function::Max => {
                let wanted = match function {
                    Function::Min => Ordering::Less,
                    _ => Ordering::Greater,
                };
                let mut result = value(0);
                if !matches!(result, Value::Number(_) | Value::Whole(_)) {
                    return Value::Null;
                }
                for index in 1..values.len() {
                    let one = value(index);
                    match numbers_order(&one, &result) {
                        None => return Value::Null,
                        Some(order) if order == wanted => result = one,
                        Some(_) => {}
                    }
                }
                result
            }
            Function::Lower => with_text(str::to_lowercase),
            Function::Upper => with_text(str::to_uppercase),
            Function::Trim => with_text(|text| text.trim().to_owned()),
            Function::Length => match value(0) {
                Value::Text(text) => Value::Number(text.chars().count() as f64),
                _ => Value::Null,
            },
            Function::Coalesce => (0..values.len())
                .map(value)
                .find(|one| *one != Value::Null)
                .unwrap_or(Value::Null),
            Function::If => match value(0) {
                Value::Truth(true) => value(1),
                _ => value(2),
            },
        }
    }

    fn measure(&self, measure: Measure, feature: usize) -> Value<'a> {
        let Some(ruler) = &self.ruler else {
            return Value::Null;
        };
        let shapes = || self.features.shapes(feature);
        let total = |kind: ShapeKind, measure: &RingMeasure| {
            let mut total = 0.0;
            for shape in shapes().filter(|shape| shape.kind == kind) {
                for (index, (corners, _)) in shape.rings().enumerate() {
                    total += measure(index, corners)?;
                }
            }
            Some(total)
        };
        let measured = match measure {
            Measure::Area => total(ShapeKind::Polygon, &|index, corners| {
                let area = ruler.area(corners)?.value;
                // The first ring is the outline, the others holes in it.
                Some(if index == 0 { area } else { -area })
            }),
            Measure::Perimeter => total(ShapeKind::Polygon, &|_, corners| {
                Some(ruler.length(corners)?.value)
            }),
            Measure::Length => total(ShapeKind::Line, &|_, corners| {
                Some(ruler.length(corners)?.value)
            }),
            Measure::X | Measure::Y => {
                let mut all = shapes();
                let point = match (all.next(), all.next()) {
                    (Some(shape), None) if shape.kind == ShapeKind::Points => {
                        match shape.rings().next() {
                            Some((&[point], _)) => Some(point),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                point.map(|(x, y)| if measure == Measure::X { x } else { y })
            }
        };
        measured.map_or(Value::Null, number)
    }
}

impl Value<'_> {
    pub(crate) fn whole(value: i64) -> Self {
        match value.unsigned_abs() <= LARGEST_EXACT {
            true => Value::Number(value as f64),
            false => Value::Whole(value),
        }
    }

    /// With a large whole number as the nearest number, which is what arithmetic works with.
    fn rounded(self) -> Self {
        match self {
            Value::Whole(value) => Value::Number(value as f64),
            other => other,
        }
    }

    /// As the table shows it.
    pub fn text(&self) -> Cow<'_, str> {
        match self {
            Value::Null => Cow::Borrowed(""),
            Value::Number(value) => Cow::Owned(number_text(*value)),
            Value::Whole(value) => Cow::Owned(value.to_string()),
            Value::Text(text) => Cow::Borrowed(text),
            Value::Truth(true) => Cow::Borrowed("true"),
            Value::Truth(false) => Cow::Borrowed("false"),
        }
    }
}

/// The shortest text that reads back as the same number, without a fraction for whole numbers.
fn number_text(value: f64) -> String {
    let mut text = String::new();
    let _ = write!(text, "{value}");
    text
}

/// Not a number counts as none.
fn number(value: f64) -> Value<'static> {
    match value.is_finite() {
        true => Value::Number(value),
        false => Value::Null,
    }
}

fn two_values<'a>(two: Two, one: Value<'a>, other: Value<'a>) -> Value<'a> {
    if one == Value::Null || other == Value::Null {
        return Value::Null;
    }
    let order = || order(&one, &other);
    match two {
        Two::Same => same(&one, &other).map_or(Value::Null, Value::Truth),
        Two::Other => same(&one, &other).map_or(Value::Null, |same| Value::Truth(!same)),
        Two::Less => order().map_or(Value::Null, |order| Value::Truth(order.is_lt())),
        Two::LessOrSame => order().map_or(Value::Null, |order| Value::Truth(order.is_le())),
        Two::More => order().map_or(Value::Null, |order| Value::Truth(order.is_gt())),
        Two::MoreOrSame => order().map_or(Value::Null, |order| Value::Truth(order.is_ge())),
        Two::Join => Value::Text(Cow::Owned(format!("{}{}", one.text(), other.text()))),
        Two::Plus | Two::Minus | Two::Times | Two::Over | Two::Remainder => {
            let (Value::Number(one), Value::Number(other)) = (one.rounded(), other.rounded())
            else {
                return Value::Null;
            };
            number(match two {
                Two::Plus => one + other,
                Two::Minus => one - other,
                Two::Times => one * other,
                Two::Over => one / other,
                _ => one % other,
            })
        }
        Two::And | Two::Or => unreachable!("worked out where the other side may decide alone"),
    }
}

/// Which of two numbers is the larger, also when both are whole ones that are the same to 53 bits.
fn numbers_order(one: &Value, other: &Value) -> Option<Ordering> {
    match (one, other) {
        (Value::Number(one), Value::Number(other)) => one.partial_cmp(other),
        (Value::Whole(one), Value::Whole(other)) => Some(one.cmp(other)),
        // A number this large has no fraction.
        (Value::Whole(one), Value::Number(other)) => (*one as f64)
            .partial_cmp(other)
            .map(|order| order.then_with(|| i128::from(*one).cmp(&(*other as i128)))),
        (Value::Number(_), Value::Whole(_)) => numbers_order(other, one).map(Ordering::reverse),
        _ => None,
    }
}

fn same(one: &Value, other: &Value) -> Option<bool> {
    match (one, other) {
        (Value::Text(one), Value::Text(other)) => Some(one == other),
        (Value::Truth(one), Value::Truth(other)) => Some(one == other),
        _ => numbers_order(one, other).map(Ordering::is_eq),
    }
}

fn order(one: &Value, other: &Value) -> Option<Ordering> {
    match (one, other) {
        (Value::Text(one), Value::Text(other)) => Some(one.cmp(other)),
        (Value::Truth(one), Value::Truth(other)) => Some(one.cmp(other)),
        _ => numbers_order(one, other),
    }
}

/// Whether a text is like a pattern, in which `%` stands for any letters, none included, and `_` for one.
fn is_like(text: &str, pattern: &str) -> bool {
    let text: Vec<char> = text.chars().collect();
    let pattern: Vec<char> = pattern.chars().collect();
    // Where the text was when the pattern last met a `%`, and where in the pattern that was.
    let (mut at, mut in_pattern) = (0, 0);
    let mut back: Option<(usize, usize)> = None;
    while at < text.len() {
        match pattern.get(in_pattern) {
            Some('%') => {
                back = Some((at, in_pattern));
                in_pattern += 1;
            }
            Some(&wanted) if wanted == '_' || wanted == text[at] => {
                at += 1;
                in_pattern += 1;
            }
            _ => match back {
                Some((was, percent)) => {
                    at = was + 1;
                    in_pattern = percent + 1;
                    back = Some((was + 1, percent));
                }
                None => return false,
            },
        }
    }
    pattern[in_pattern..].iter().all(|&rest| rest == '%')
}

/// Measures a ring of a shape by its number in the shape and its corners.
type RingMeasure<'a> = dyn Fn(usize, &[(f64, f64)]) -> Option<f64> + 'a;

type Wrong = (Range<usize>, String);

/// A part of a chain such as a sum, with the sign that joins it to those before it, and the place of the sign.
type Joined<'a> = (Two, &'a Node, &'a Range<usize>);

/// The first part of a chain such as a sum, and what is joined to it, in that order.
fn chain(node: &Node) -> (&Node, Vec<Joined<'_>>) {
    let mut first = node;
    let mut rest = Vec::new();
    while let Node::Two(two, one, other, place) = first {
        rest.push((*two, &**other, place));
        first = one;
    }
    rest.reverse();
    (first, rest)
}

/// What two parts that give these give together.
fn kind_of_two(
    two: Two,
    first: Kind,
    second: Kind,
    place: &Range<usize>,
) -> std::result::Result<Kind, Wrong> {
    let wrong = |message: String| Err((place.clone(), message));
    let must = |wanted: Kind, what: &str| match [first, second]
        .into_iter()
        .find(|it| *it != wanted && *it != Kind::Null)
    {
        Some(kind) => wrong(format!("{what}, not {}", kind_name(kind))),
        None => Ok(wanted),
    };
    match two {
        Two::And | Two::Or => must(
            Kind::Truth,
            &format!("\"{}\" takes true or false", two_name(two)),
        ),
        Two::Plus => must(Kind::Number, "\"+\" adds numbers: \"||\" joins texts"),
        Two::Minus | Two::Times | Two::Over | Two::Remainder => must(
            Kind::Number,
            &format!("\"{}\" takes numbers", two_name(two)),
        ),
        Two::Join if first == Kind::Truth || second == Kind::Truth => {
            wrong("\"||\" joins texts and numbers, not true or false".to_owned())
        }
        Two::Join => Ok(Kind::Text),
        _ => {
            let is_ordered = !matches!(two, Two::Same | Two::Other);
            if is_ordered && (first == Kind::Truth || second == Kind::Truth) {
                return wrong("true and false are not in an order".to_owned());
            }
            match together(first, second) {
                Some(_) => Ok(Kind::Truth),
                None => wrong(format!(
                    "{} cannot be compared with {}",
                    kind_name(first),
                    kind_name(second)
                )),
            }
        }
    }
}

/// What a part gives, once the parts in it are given what they can work with.
fn kind_of(node: &Node, holds: &dyn Fn(usize) -> Holds) -> std::result::Result<Kind, Wrong> {
    let of = |node: &Node| kind_of(node, holds);
    let must = |node: &Node, wanted: Kind, place: &Range<usize>, what: &str| {
        let kind = of(node)?;
        match kind == wanted || kind == Kind::Null {
            true => Ok(()),
            false => Err((place.clone(), format!("{what}, not {}", kind_name(kind)))),
        }
    };
    Ok(match node {
        Node::Null => Kind::Null,
        Node::Number(_) | Node::Whole(_) | Node::Measure(_) => Kind::Number,
        Node::Text(_) => Kind::Text,
        Node::Truth(_) => Kind::Truth,
        Node::IsNull { value, .. } => {
            of(value)?;
            Kind::Truth
        }
        Node::Column(slot, _) => match holds(*slot) {
            Holds::Text => Kind::Text,
            Holds::Whole | Holds::Number => Kind::Number,
        },
        Node::Minus(one, place) => {
            must(one, Kind::Number, place, "\"-\" takes a number")?;
            Kind::Number
        }
        Node::Not(one, place) => {
            must(one, Kind::Truth, place, "\"not\" takes true or false")?;
            Kind::Truth
        }
        Node::Two(..) => {
            let (first, rest) = chain(node);
            let mut kind = of(first)?;
            for (two, other, place) in rest {
                kind = kind_of_two(two, kind, of(other)?, place)?;
            }
            kind
        }
        Node::Like {
            value,
            pattern,
            place,
            ..
        } => {
            must(value, Kind::Text, place, "\"like\" takes a text")?;
            must(
                pattern,
                Kind::Text,
                place,
                "\"like\" takes a text as its pattern",
            )?;
            Kind::Truth
        }
        Node::In {
            value, list, place, ..
        } => {
            let mut kind = of(value)?;
            for one in list {
                let next = of(one)?;
                kind = together(kind, next).ok_or_else(|| {
                    let message = format!(
                        "{} cannot be compared with {}",
                        kind_name(kind),
                        kind_name(next)
                    );
                    (place.clone(), message)
                })?;
            }
            Kind::Truth
        }
        Node::Call(function, values, place) => {
            let name = function_name(*function);
            let numbers = |values: &[Node]| {
                for value in values {
                    must(
                        value,
                        Kind::Number,
                        place,
                        &format!("\"{name}\" takes numbers"),
                    )?;
                }
                Ok(Kind::Number)
            };
            match function {
                Function::Abs
                | Function::Floor
                | Function::Ceil
                | Function::Sqrt
                | Function::Round
                | Function::Min
                | Function::Max => numbers(values)?,
                Function::Lower | Function::Upper | Function::Trim | Function::Length => {
                    must(
                        &values[0],
                        Kind::Text,
                        place,
                        &format!("\"{name}\" takes a text"),
                    )?;
                    match function {
                        Function::Length => Kind::Number,
                        _ => Kind::Text,
                    }
                }
                Function::Coalesce | Function::If => {
                    let choices = match function {
                        Function::If => {
                            let what = "the first value of \"if\" is true or false";
                            must(&values[0], Kind::Truth, place, what)?;
                            &values[1..]
                        }
                        _ => &values[..],
                    };
                    let mut kind = Kind::Null;
                    for choice in choices {
                        let next = of(choice)?;
                        kind = together(kind, next).ok_or_else(|| {
                            let message = format!(
                                "\"{name}\" gives one kind of value: {} and {} differ",
                                kind_name(kind),
                                kind_name(next)
                            );
                            (place.clone(), message)
                        })?;
                    }
                    kind
                }
            }
        }
    })
}

/// The kind that two values have together, as both sides of a comparison: `None` when they differ.
fn together(one: Kind, other: Kind) -> Option<Kind> {
    match (one, other) {
        (Kind::Null, other) => Some(other),
        (one, Kind::Null) => Some(one),
        (one, other) if one == other => Some(one),
        _ => None,
    }
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Number => "a number",
        Kind::Text => "a text",
        Kind::Truth => "true or false",
        Kind::Null => "null",
    }
}

fn two_name(two: Two) -> &'static str {
    match two {
        Two::Or => "or",
        Two::And => "and",
        Two::Same => "=",
        Two::Other => "<>",
        Two::Less => "<",
        Two::LessOrSame => "<=",
        Two::More => ">",
        Two::MoreOrSame => ">=",
        Two::Plus => "+",
        Two::Minus => "-",
        Two::Times => "*",
        Two::Over => "/",
        Two::Remainder => "%",
        Two::Join => "||",
    }
}

fn function_name(function: Function) -> &'static str {
    let found = FUNCTIONS.iter().find(|(_, one, ..)| *one == function);
    found.map_or("", |(name, ..)| name)
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    /// A whole number that [`Token::Number`] could not hold as it is.
    Whole(i64),
    Word(String),
    /// A name in double quotes.
    Quoted(String),
    /// A text in single quotes.
    Text(String),
    /// After a `$`.
    Measure(String),
    Sign(&'static str),
    End,
}

/// Longer ones first, where one begins like another.
const SIGNS: [&str; 17] = [
    "<=", ">=", "<>", "!=", "==", "||", "<", ">", "=", "+", "-", "*", "/", "%", "(", ")", ",",
];

/// Reads an expression from left to right, one token ahead.
struct Reader<'a> {
    text: &'a str,
    /// Where the next token begins.
    at: usize,
    token: Token,
    place: Range<usize>,
    depth: usize,
    /// How many signs have joined two parts.
    joined: usize,
    names: Vec<String>,
}

type Read<T> = std::result::Result<T, Mistake>;

impl Reader<'_> {
    fn mistake(&self, place: Range<usize>, message: impl Into<String>) -> Mistake {
        Mistake::new(self.text, place, message)
    }

    /// Says what is wrong before or with the current token.
    fn unexpected(&self, problem: &str) -> Mistake {
        let token = match &self.token {
            Token::End => "the end".to_owned(),
            _ => format!("\"{}\"", printable(&self.text[self.place.clone()])),
        };
        self.mistake(self.place.clone(), format!("{problem} {token}"))
    }

    fn advance(&mut self) -> Read<()> {
        let rest = &self.text[self.at..];
        let start = self.at + rest.len() - rest.trim_start().len();
        let rest = &self.text[start..];
        let Some(first) = rest.chars().next() else {
            (self.token, self.place) = (Token::End, start..start);
            return Ok(());
        };
        let is_part = |it: char| it.is_alphanumeric() || it == '_';
        let (token, length) = if first.is_ascii_digit() || first == '.' {
            let length = number_length(rest);
            let whole = rest[..length].parse::<i64>().ok();
            match rest[..length].parse::<f64>() {
                _ if whole.is_some_and(|it| it.unsigned_abs() > LARGEST_EXACT) => {
                    (Token::Whole(whole.unwrap_or_default()), length)
                }
                Ok(value) if value.is_finite() => (Token::Number(value), length),
                _ => {
                    let message = format!("{} is not a number", &rest[..length]);
                    return Err(self.mistake(start..start + length, message));
                }
            }
        } else if first.is_alphabetic() || first == '_' {
            let length = rest.find(|it| !is_part(it)).unwrap_or(rest.len());
            (Token::Word(rest[..length].to_owned()), length)
        } else if first == '$' {
            let length = 1 + rest[1..].find(|it| !is_part(it)).unwrap_or(rest.len() - 1);
            (Token::Measure(rest[1..length].to_lowercase()), length)
        } else if first == '"' {
            let Some(length) = rest[1..].find('"') else {
                return Err(self.mistake(start..self.text.len(), "the quote has no end"));
            };
            (Token::Quoted(rest[1..=length].to_owned()), length + 2)
        } else if first == '\'' {
            // Two quotes stand for one inside the text.
            let (mut text, mut at) = (String::new(), 1);
            loop {
                let Some(next) = rest[at..].find('\'') else {
                    return Err(self.mistake(start..self.text.len(), "the text has no end"));
                };
                text.push_str(&rest[at..at + next]);
                at += next + 1;
                match rest[at..].starts_with('\'') {
                    true => {
                        text.push('\'');
                        at += 1;
                    }
                    false => break,
                }
            }
            (Token::Text(text), at)
        } else if let Some(sign) = SIGNS.iter().find(|sign| rest.starts_with(**sign)) {
            (Token::Sign(sign), sign.len())
        } else {
            let message = match printable(&first.to_string()) {
                shown if shown.is_empty() => "this character means nothing here".to_owned(),
                shown => format!("\"{shown}\" means nothing here"),
            };
            return Err(self.mistake(start..start + first.len_utf8(), message));
        };
        self.token = token;
        self.place = start..start + length;
        self.at = start + length;
        Ok(())
    }

    fn takes(&mut self, sign: &str) -> Read<bool> {
        let is_next = matches!(self.token, Token::Sign(next) if next == sign);
        if is_next {
            self.advance()?;
        }
        Ok(is_next)
    }

    fn takes_word(&mut self, wanted: &str) -> Read<bool> {
        let is_next = self.is_word(wanted);
        if is_next {
            self.advance()?;
        }
        Ok(is_next)
    }

    fn is_word(&self, wanted: &str) -> bool {
        matches!(&self.token, Token::Word(word) if word.eq_ignore_ascii_case(wanted))
    }

    fn deeper<T>(&mut self, read: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        self.depth += 1;
        if self.depth > DEEPEST {
            let message =
                format!("more than {DEEPEST} brackets, signs or functions lie in each other");
            return Err(self.mistake(self.place.clone(), message));
        }
        let read = read(self)?;
        self.depth -= 1;
        Ok(read)
    }

    /// Two parts joined by a sign or a word at this place.
    fn join(&mut self, two: Two, one: Node, other: Node, place: Range<usize>) -> Read<Node> {
        self.joined += 1;
        if self.joined > MOST_JOINED {
            let message =
                format!("it joins more than {MOST_JOINED} parts: use \"in\" for a long list");
            return Err(self.mistake(place, message));
        }
        Ok(Node::Two(two, Box::new(one), Box::new(other), place))
    }

    fn or(&mut self) -> Read<Node> {
        let mut node = self.and()?;
        loop {
            let place = self.place.clone();
            if !self.takes_word("or")? {
                return Ok(node);
            }
            let other = self.deeper(Self::and)?;
            node = self.join(Two::Or, node, other, place)?;
        }
    }

    fn and(&mut self) -> Read<Node> {
        let mut node = self.not()?;
        loop {
            let place = self.place.clone();
            if !self.takes_word("and")? {
                return Ok(node);
            }
            let other = self.deeper(Self::not)?;
            node = self.join(Two::And, node, other, place)?;
        }
    }

    fn not(&mut self) -> Read<Node> {
        let place = self.place.clone();
        match self.takes_word("not")? {
            true => {
                let one = self.deeper(Self::not)?;
                Ok(Node::Not(Box::new(one), place))
            }
            false => self.compared(),
        }
    }

    fn compared(&mut self) -> Read<Node> {
        let value = self.sum()?;
        let place = self.place.clone();
        const COMPARISONS: [(&str, Two); 8] = [
            ("=", Two::Same),
            ("==", Two::Same),
            ("<>", Two::Other),
            ("!=", Two::Other),
            ("<", Two::Less),
            ("<=", Two::LessOrSame),
            (">", Two::More),
            (">=", Two::MoreOrSame),
        ];
        for (sign, two) in COMPARISONS {
            if self.takes(sign)? {
                let other = self.deeper(Self::sum)?;
                return Ok(Node::Two(two, Box::new(value), Box::new(other), place));
            }
        }
        if self.takes_word("is")? {
            let negated = self.takes_word("not")?;
            if !self.takes_word("null")? {
                return Err(self.unexpected("expected \"null\" after \"is\", not"));
            }
            return Ok(Node::IsNull {
                value: Box::new(value),
                negated,
            });
        }
        let negated = self.takes_word("not")?;
        let place = match negated {
            true => place.start..self.place.end,
            false => place,
        };
        if self.is_word("like") || self.is_word("ilike") {
            let any_case = self.is_word("ilike");
            self.advance()?;
            let pattern = self.deeper(Self::sum)?;
            return Ok(Node::Like {
                value: Box::new(value),
                pattern: Box::new(pattern),
                any_case,
                negated,
                place,
            });
        }
        if self.takes_word("in")? {
            if !self.takes("(")? {
                return Err(self.unexpected("expected \"(\" after \"in\", not"));
            }
            let list = self.deeper(Self::values)?;
            if list.is_empty() {
                return Err(self.mistake(place, "\"in\" needs at least one value"));
            }
            return Ok(Node::In {
                value: Box::new(value),
                list,
                negated,
                place,
            });
        }
        match negated {
            true => {
                Err(self.unexpected("expected \"like\", \"ilike\" or \"in\" after \"not\", not"))
            }
            false => Ok(value),
        }
    }

    /// Values apart by commas, up to a closing bracket, which it goes past.
    fn values(&mut self) -> Read<Vec<Node>> {
        let mut values = Vec::new();
        if self.takes(")")? {
            return Ok(values);
        }
        loop {
            values.push(self.or()?);
            if self.takes(")")? {
                return Ok(values);
            }
            if !self.takes(",")? {
                return Err(self.unexpected("expected \",\" or \")\", not"));
            }
        }
    }

    fn sum(&mut self) -> Read<Node> {
        let mut node = self.product()?;
        loop {
            let place = self.place.clone();
            let two = match &self.token {
                Token::Sign("+") => Two::Plus,
                Token::Sign("-") => Two::Minus,
                Token::Sign("||") => Two::Join,
                _ => return Ok(node),
            };
            self.advance()?;
            let other = self.deeper(Self::product)?;
            node = self.join(two, node, other, place)?;
        }
    }

    fn product(&mut self) -> Read<Node> {
        let mut node = self.sign()?;
        loop {
            let place = self.place.clone();
            let two = match &self.token {
                Token::Sign("*") => Two::Times,
                Token::Sign("/") => Two::Over,
                Token::Sign("%") => Two::Remainder,
                _ => return Ok(node),
            };
            self.advance()?;
            let other = self.deeper(Self::sign)?;
            node = self.join(two, node, other, place)?;
        }
    }

    fn sign(&mut self) -> Read<Node> {
        let place = self.place.clone();
        if self.takes("-")? {
            let one = self.deeper(Self::sign)?;
            return Ok(Node::Minus(Box::new(one), place));
        }
        if self.takes("+")? {
            return self.deeper(Self::sign);
        }
        self.single()
    }

    fn single(&mut self) -> Read<Node> {
        let place = self.place.clone();
        let token = std::mem::replace(&mut self.token, Token::End);
        let node = match token {
            Token::Number(value) => Node::Number(value),
            Token::Whole(value) => Node::Whole(value),
            Token::Text(text) => Node::Text(text),
            Token::Quoted(name) => self.column(name, place),
            Token::Measure(name) => {
                let found = MEASURES.iter().find(|(known, _)| *known == name);
                let Some(&(_, measure)) = found else {
                    let known = MEASURES.iter().map(|(known, _)| format!("${known}"));
                    let message = format!("${name} is not known: there are {}", listed(known));
                    return Err(self.mistake(place, message));
                };
                Node::Measure(measure)
            }
            Token::Sign("(") => {
                self.advance()?;
                let inside = self.deeper(Self::or)?;
                if !self.takes(")")? {
                    return Err(self.unexpected("expected \")\", not"));
                }
                return Ok(inside);
            }
            Token::Word(word) => {
                self.advance()?;
                let lower = word.to_lowercase();
                match lower.as_str() {
                    "null" => return Ok(Node::Null),
                    "true" => return Ok(Node::Truth(true)),
                    "false" => return Ok(Node::Truth(false)),
                    _ => {}
                }
                if !self.takes("(")? {
                    return Ok(self.column(word, place));
                }
                let found = FUNCTIONS.iter().find(|(name, ..)| *name == lower);
                let Some(&(name, function, least, most)) = found else {
                    let known = FUNCTIONS.iter().map(|(name, ..)| (*name).to_owned());
                    let message = format!(
                        "\"{}\" is not a function: there are {}",
                        printable(&word),
                        listed(known)
                    );
                    return Err(self.mistake(place, message));
                };
                let values = self.deeper(Self::values)?;
                if values.len() < least || values.len() > most {
                    let wanted = match (least, most) {
                        (least, most) if least == most => format!("{least}"),
                        (least, usize::MAX) => format!("at least {least}"),
                        (least, most) => format!("{least} or {most}"),
                    };
                    let message = format!("\"{name}\" takes {wanted} values, not {}", values.len());
                    return Err(self.mistake(place.start..self.place.start, message));
                }
                return Ok(Node::Call(function, values, place));
            }
            token => {
                self.token = token;
                return Err(self.unexpected("expected a value, not"));
            }
        };
        self.advance()?;
        Ok(node)
    }

    fn column(&mut self, name: String, place: Range<usize>) -> Node {
        let slot = match self.names.iter().position(|known| *known == name) {
            Some(slot) => slot,
            None => {
                self.names.push(name);
                self.names.len() - 1
            }
        };
        Node::Column(slot, place)
    }
}

/// Names for a message, the first twenty of them.
fn listed(names: impl Iterator<Item = String>) -> String {
    const NAMED: usize = 20;
    let mut all: Vec<String> = names.collect();
    if all.len() > NAMED {
        let more = all.len() - NAMED;
        all.truncate(NAMED);
        all.push(format!("and {more} more"));
    }
    all.join(", ")
}

fn number_length(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut length = 0;
    let digits = |from: usize| {
        from + bytes[from..]
            .iter()
            .take_while(|it| it.is_ascii_digit())
            .count()
    };
    length = digits(length);
    if bytes.get(length) == Some(&b'.') {
        length = digits(length + 1);
    }
    if matches!(bytes.get(length), Some(b'e' | b'E')) {
        let mut exponent = length + 1;
        if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        if bytes.get(exponent).is_some_and(u8::is_ascii_digit) {
            length = digits(exponent);
        }
    }
    length
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crs::Crs;
    use crate::features::Shapes;
    use std::ops::ControlFlow;

    /// Four features: a point, a line, a square with a hole, and one without a place, with columns `name`, `count` and `size`.
    fn features(crs: Option<Crs>) -> Features {
        let point: Shapes = vec![(ShapeKind::Points, vec![vec![(3.0, 4.0)]])];
        let line: Shapes = vec![(
            ShapeKind::Line,
            vec![vec![(0.0, 0.0), (3.0, 4.0), (3.0, 10.0)]],
        )];
        let square = vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        let hole = vec![(2.0, 2.0), (4.0, 2.0), (4.0, 4.0), (2.0, 4.0)];
        let polygon: Shapes = vec![(ShapeKind::Polygon, vec![square, hole])];
        let mut features = Features::from_shapes(crs, &[point, line, polygon, vec![]]);
        features.set_columns_for_tests(&[
            (Some("Roof"), Some(3), Some(2.5)),
            (Some("road 'A'"), Some(-7), None),
            (None, Some(12), Some(10.0)),
            (Some("roof"), None, Some(f64::NAN)),
        ]);
        features
    }

    #[test]
    fn whole_numbers_longer_than_a_number_holds_stay_as_they_are() {
        use Value::{Number, Truth, Whole};
        let large = 9_007_199_254_740_993;
        assert_eq!(values("9007199254740993")[0], Whole(large));
        for (text, rounded) in [
            ("round(9007199254740993, -3)", 9_007_199_254_741_000),
            ("round(-9007199254740993, -2)", -9_007_199_254_741_000),
            ("round(9007199254740993, -1)", 9_007_199_254_740_990),
        ] {
            assert_eq!(values(text)[0], Value::whole(rounded), "{text}");
        }
        assert_eq!(
            values("9007199254740992")[0],
            Number(9_007_199_254_740_992.0)
        );
        for (text, expected) in [
            ("9007199254740993 = 9007199254740992", false),
            ("9007199254740993 > 9007199254740992", true),
            ("9007199254740992 < 9007199254740993", true),
            ("9007199254740993 in (1, 9007199254740993)", true),
        ] {
            assert_eq!(values(text)[0], Truth(expected), "{text}");
        }
        for text in [
            "-(-9007199254740993)",
            "abs(-9007199254740993)",
            "round(9007199254740993)",
            "max(1, 9007199254740993)",
            "coalesce(null, 9007199254740993)",
        ] {
            assert_eq!(values(text)[0], Whole(large), "{text}");
        }
        assert_eq!(
            values("'A' || 9007199254740993")[0].text(),
            "A9007199254740993"
        );
        assert_eq!(
            values("9007199254740993 / 9007199254740993")[0],
            Number(1.0)
        );
    }

    #[test]
    fn a_long_sum_is_worked_out_and_a_far_longer_one_is_refused() {
        // In a thread with as little room as the first one of a program has on Windows.
        let worked_out = || values(&vec!["1"; 1000].join(" + "))[0].clone();
        let thread = std::thread::Builder::new()
            .stack_size(1 << 20)
            .spawn(worked_out);
        assert_eq!(thread.unwrap().join().unwrap(), Value::Number(1000.0));
        for (sign, part) in [
            (" + ", "1"),
            (" * ", "1"),
            (" or ", "true"),
            (" and ", "true"),
        ] {
            let wrong = Expression::parse(&vec![part; 1100].join(sign)).unwrap_err();
            assert!(
                wrong.to_string().contains("more than 1000 parts"),
                "{wrong}"
            );
        }
    }

    fn values(text: &str) -> Vec<Value<'static>> {
        let features = features(None);
        let expression = Expression::parse(text).unwrap();
        let bound = expression.bind(&features).unwrap();
        let values = (0..features.len()).map(|feature| match bound.value(feature) {
            Value::Text(text) => Value::Text(Cow::Owned(text.into_owned())),
            Value::Null => Value::Null,
            Value::Number(value) => Value::Number(value),
            Value::Whole(value) => Value::Whole(value),
            Value::Truth(value) => Value::Truth(value),
        });
        values.collect()
    }

    fn selected(text: &str) -> Vec<usize> {
        let features = features(None);
        let expression = Expression::parse(text).unwrap();
        features
            .select(&expression, None, &mut |_| ControlFlow::Continue(()))
            .unwrap()
    }

    fn wrong(text: &str) -> String {
        let features = features(None);
        match Expression::parse(text) {
            Err(mistake) => mistake.to_string(),
            Ok(expression) => match expression.bind(&features) {
                Err(error) => error.to_string(),
                Ok(_) => {
                    match features.select(&expression, None, &mut |_| ControlFlow::Continue(())) {
                        Err(error) => error.to_string(),
                        Ok(_) => panic!("{text} is not wrong"),
                    }
                }
            },
        }
    }

    use Value::{Null, Number};

    fn text(text: &str) -> Value<'static> {
        Value::Text(Cow::Owned(text.to_owned()))
    }

    #[test]
    fn columns_are_named_bare_or_in_double_quotes_and_a_missing_entry_is_null() {
        assert_eq!(
            values("count"),
            [Number(3.0), Number(-7.0), Number(12.0), Null]
        );
        assert_eq!(values("\"size\""), [Number(2.5), Null, Number(10.0), Null]);
        // In any case of letters, when only one column fits.
        assert_eq!(values("NAME")[0], text("Roof"));
    }

    #[test]
    fn numbers_follow_the_usual_order_of_signs_and_division_by_zero_is_null() {
        assert_eq!(values("1 + 2 * 3 - 4 / 2")[0], Number(5.0));
        assert_eq!(values("(1 + 2) * -count")[0], Number(-9.0));
        assert_eq!(
            values("count % 5"),
            [Number(3.0), Number(-2.0), Number(2.0), Null]
        );
        assert_eq!(values("count / 0")[0], Null);
        assert_eq!(values("1.5e2 + .5")[0], Number(150.5));
    }

    #[test]
    fn texts_are_in_single_quotes_and_two_quotes_stand_for_one() {
        assert_eq!(selected("name = 'road ''A'''"), [1]);
        assert_eq!(values("name || '-' || count")[0], text("Roof-3"));
        assert_eq!(values("upper(name)")[1], text("ROAD 'A'"));
        assert_eq!(values("length(name)")[1], Number(8.0));
    }

    #[test]
    fn null_takes_part_as_sql_has_it() {
        // Unknown and false is false, unknown or true is true; otherwise unknown, which selects nothing.
        assert_eq!(selected("size > 5 or count > 0"), [0, 2]);
        assert_eq!(selected("not (size > 5 and count < 0)"), [0, 2]);
        assert_eq!(selected("size is null"), [1, 3]);
        assert_eq!(selected("name is not null and count is not null"), [0, 1]);
        assert_eq!(
            values("coalesce(size, count, 0)"),
            [Number(2.5), Number(-7.0), Number(10.0), Number(0.0)]
        );
        assert_eq!(
            values("if(size > 5, 'big', 'small')"),
            [text("small"), text("small"), text("big"), text("small")]
        );
    }

    #[test]
    fn like_matches_percent_and_underscore_and_ilike_any_case() {
        assert_eq!(selected("name like 'R%'"), [0]);
        assert_eq!(selected("name ilike 'r_of'"), [0, 3]);
        assert_eq!(selected("name not like '%A%'"), [0, 3]);
        assert_eq!(selected("name like '%'"), [0, 1, 3]);
        assert!(is_like("abcabd", "%ab_"));
        assert!(!is_like("abc", "a%d"));
        assert!(is_like("", "%%"));
    }

    #[test]
    fn in_compares_with_each_of_a_list() {
        assert_eq!(selected("count in (3, 12)"), [0, 2]);
        assert_eq!(selected("count not in (3, 12)"), [1]);
        assert_eq!(selected("lower(name) in ('roof')"), [0, 3]);
    }

    #[test]
    fn functions_of_numbers() {
        assert_eq!(values("round(size / 3, 2)")[0], Number(0.83));
        assert_eq!(values("round(-2.5)")[0], Number(-3.0));
        assert_eq!(values("min(count, 5, size)")[0], Number(2.5));
        assert_eq!(values("max(count, size)")[1], Null);
        assert_eq!(values("sqrt(count)")[1], Null);
        assert_eq!(values("abs(floor(-1.5)) + ceil(0.2)")[0], Number(3.0));
    }

    #[test]
    fn measures_of_the_shape_without_a_system_are_in_its_units() {
        assert_eq!(
            values("$area"),
            [Number(0.0), Number(0.0), Number(96.0), Number(0.0)]
        );
        assert_eq!(
            values("$length"),
            [Number(0.0), Number(11.0), Number(0.0), Number(0.0)]
        );
        assert_eq!(values("$perimeter")[2], Number(48.0));
        assert_eq!(values("$x || ',' || $y"), [text("3,4"), Null, Null, Null]);
    }

    #[test]
    fn measures_in_a_system_are_on_the_ellipsoid() {
        let features = features(Some(Crs::from_epsg(32633).unwrap()));
        let expression = Expression::parse("$area").unwrap();
        let bound = expression.bind(&features).unwrap();
        let Number(area) = bound.value(2) else {
            panic!("no area")
        };
        // 96 square metres on the plane of UTM, 500 km west of its middle, where the plane is longer than the ellipsoid by
        // 0.9996 * (1 + (500 / 6371)^2 / 2) = 1.0027: the area is smaller by the square of that.
        let expected = 96.0 / 1.0027_f64.powi(2);
        assert!((area - expected).abs() < 0.02, "{area}");
    }

    #[test]
    fn mistakes_say_where_and_what() {
        assert_eq!(
            wrong("count >"),
            "at character 8: expected a value, not the end"
        );
        assert_eq!(wrong("name = 'roof"), "at character 8: the text has no end");
        assert_eq!(
            wrong("count = = 1"),
            "at character 9: expected a value, not \"=\""
        );
        assert_eq!(wrong(""), "at character 1: the expression is empty");
        assert_eq!(
            wrong("$volume"),
            "at character 1: $volume is not known: there are $area, $length, $perimeter, $x, $y"
        );
        assert_eq!(
            wrong("mean(count)"),
            "at character 1: \"mean\" is not a function: there are abs, floor, ceil, sqrt, round, min, max, lower, upper, trim, length, coalesce, if"
        );
        assert_eq!(
            wrong("round(1, 2, 3)"),
            "at character 1: \"round\" takes 1 or 2 values, not 3"
        );
        assert_eq!(
            wrong("height > 1"),
            "there is no column \"height\": the columns are \"name\", \"count\", \"size\". A text goes in single quotes, as 'height'"
        );
        assert_eq!(
            wrong("name + 1"),
            "the expression is wrong at character 6: \"+\" adds numbers: \"||\" joins texts, not a text"
        );
        assert_eq!(
            wrong("name > 3"),
            "the expression is wrong at character 6: a text cannot be compared with a number"
        );
        assert_eq!(
            wrong("count and true"),
            "the expression is wrong at character 7: \"and\" takes true or false, not a number"
        );
        assert_eq!(
            wrong("count + 1"),
            "the expression gives a number, not true or false: compare it with something, such as count + 1 > 10"
        );
        assert_eq!(
            wrong("name is 3"),
            "at character 9: expected \"null\" after \"is\", not \"3\""
        );
    }

    #[test]
    fn deep_and_long_expressions_are_refused_without_a_crash() {
        let deep = format!("{}1{}", "(".repeat(200), ")".repeat(200));
        assert!(
            Expression::parse(&deep)
                .unwrap_err()
                .to_string()
                .contains("more than 100 brackets")
        );
        let long = "1 + ".repeat(3000) + "1";
        assert!(
            Expression::parse(&long)
                .unwrap_err()
                .to_string()
                .contains("at most 10000 letters")
        );
        let minus = "-".repeat(500) + "1";
        assert!(Expression::parse(&minus).is_err());
    }

    #[test]
    fn a_column_named_twice_in_other_cases_must_be_named_exactly() {
        let mut features = features(None);
        features.set_column_name_for_tests(1, "Name");
        let expression = Expression::parse("NAME = 'x'").unwrap();
        assert!(expression.bind(&features).is_err());
        let exact = Expression::parse("Name > 1").unwrap();
        assert!(exact.bind(&features).is_ok());
    }

    #[test]
    fn selecting_among_some_keeps_their_order() {
        let features = features(None);
        let expression = Expression::parse("count > 0").unwrap();
        let among = [2, 1, 0];
        let found = features.select(
            &expression,
            Some(&among),
            &mut |_| ControlFlow::Continue(()),
        );
        assert_eq!(found.unwrap(), [2, 0]);
    }
}
