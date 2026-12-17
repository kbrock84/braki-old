use crate::diagnostics::{Span, closest};
use crate::looks::size;
use crate::parse::Word;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Down,
    Right,
    Left,
    Up,
}

/// How a diagram, group, row, column or grid sets out what is directly inside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Arrangement {
    /// The arrows decide.
    #[default]
    Flow,
    /// Side by side, in the order written.
    Row,
    /// Stacked, in the order written.
    Column,
    /// One row for each line written.
    Grid,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    /// Left or top edges.
    Start,
    #[default]
    Middle,
    /// Right or bottom edges.
    End,
}

/// Everything the words in `row(...)`, `group[X](...)` and `diagram(...)` can say about position.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placing {
    pub arrangement: Arrangement,
    /// Which way arrows run. Without one, it is the same as outside.
    pub direction: Option<Direction>,
    /// Left, center or right, within a column.
    pub across: Align,
    /// Top, middle or bottom, within a row.
    pub down: Align,
    /// The least space between neighbours, across and down.
    pub gap: Option<(f64, f64)>,
    /// Scales the usual space between things. Without one, it is the same as outside.
    pub scale: Option<f64>,
    /// Everything directly inside gets the size of the largest.
    pub equal: bool,
}

/// The words that make a container of their own: `row { {a}, {b} }`.
pub const CONTAINERS: [&str; 3] = ["row", "column", "grid"];

pub const PLACING_WORDS: [&str; 15] = [
    "row", "column", "grid", "right", "down", "left", "up", "top", "middle", "bottom", "center", "compact", "roomy",
    "equal", "gap",
];

pub struct Misplaced {
    pub span: Span,
    pub message: String,
    pub hint: String,
}

impl Placing {
    pub fn container(kind: &str) -> Placing {
        Placing { arrangement: arrangement(kind).unwrap_or_default(), ..Placing::default() }
    }

    /// Takes in every word that is about position, and returns the others.
    pub fn read(&mut self, words: &[Word]) -> (Vec<Word>, Vec<Misplaced>) {
        // What left and right mean depends on the arrangement, which may come after them.
        for word in words {
            self.arrangement = arrangement(&word.value).unwrap_or(self.arrangement);
        }
        let (mut others, mut problems) = (Vec::new(), Vec::new());
        let mut words = words.iter().peekable();
        while let Some(word) = words.next() {
            let w = word.value.as_str();
            match w {
                "row" | "column" | "grid" => {}
                "compact" => self.scale = Some(0.65),
                "roomy" => self.scale = Some(1.5),
                "equal" => self.equal = true,
                "middle" => self.down = Align::Middle,
                "center" => self.across = Align::Middle,
                "gap" => match words.peek().and_then(|next| gap(&next.value)) {
                    Some(gap) => {
                        self.gap = Some(gap);
                        words.next();
                    }
                    None => problems.push(Misplaced {
                        span: word.span,
                        message: "'gap' needs a size after it".to_string(),
                        hint: "gap 40, or gap 40x20 for across and down".to_string(),
                    }),
                },
                "top" | "bottom" | "left" | "right" | "up" | "down" => {
                    if let Err(hint) = self.turn(w) {
                        let what = match self.arrangement {
                            Arrangement::Flow => "a flow",
                            Arrangement::Row => "a row",
                            Arrangement::Column => "a column",
                            Arrangement::Grid => "a grid",
                        };
                        let message = format!("{what} can't be '{w}'");
                        problems.push(Misplaced { span: word.span, message, hint: hint.to_string() });
                    }
                }
                _ => others.push(word.clone()),
            }
        }
        (others, problems)
    }

    fn turn(&mut self, word: &str) -> Result<(), &'static str> {
        use Arrangement::*;
        match (word, self.arrangement) {
            ("down", Flow) => self.direction = Some(Direction::Down),
            ("up", Flow) => self.direction = Some(Direction::Up),
            ("left", Flow) => self.direction = Some(Direction::Left),
            ("right", Flow) => self.direction = Some(Direction::Right),
            ("top", Row | Grid) => self.down = Align::Start,
            ("bottom", Row | Grid) => self.down = Align::End,
            ("left", Column | Grid) => self.across = Align::Start,
            ("right", Column | Grid) => self.across = Align::End,
            (_, Flow) => return Err("a flow runs down, right, left or up; a row lines up top, middle or bottom"),
            (_, Row) => return Err("a row lines up top, middle or bottom"),
            (_, Column) => return Err("a column lines up left, center or right"),
            (_, Grid) => return Err("a grid lines up top, middle or bottom, and left, center or right"),
        }
        Ok(())
    }
}

/// What to suggest for a word that a row, column or grid doesn't know.
pub fn container_hint(kind: &str, word: &str) -> String {
    match closest(word, PLACING_WORDS) {
        Some(near) => format!("did you mean '{near}'?"),
        None => {
            format!("a {kind} isn't drawn; to give it a box and looks, write group[Label]({kind} {word}) {{ ... }}")
        }
    }
}

fn arrangement(word: &str) -> Option<Arrangement> {
    Some(match word {
        "row" => Arrangement::Row,
        "column" => Arrangement::Column,
        "grid" => Arrangement::Grid,
        _ => return None,
    })
}

/// `40`, or `40x20` for across and down.
fn gap(word: &str) -> Option<(f64, f64)> {
    size(word).or_else(|| size(&format!("{word}x{word}")))
}
