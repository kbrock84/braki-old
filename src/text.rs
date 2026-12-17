use unicode_width::UnicodeWidthChar;

pub const FONT: &str = "'Segoe UI', system-ui, -apple-system, Roboto, Helvetica, Arial, sans-serif";

#[derive(Debug)]
pub struct TextBlock {
    pub lines: Vec<String>,
    pub width: f64,
    pub height: f64,
    pub size: f64,
    pub line_height: f64,
}

impl TextBlock {
    pub fn new(text: &str, size: f64, max_width: f64) -> TextBlock {
        let lines = match text {
            "" => Vec::new(),
            _ => text.split('\n').flat_map(|line| wrap(line, size, max_width)).collect(),
        };
        let line_height = (size * 1.3).round();
        TextBlock {
            width: lines.iter().map(|line| measure(line, size)).fold(0.0, f64::max),
            height: lines.len() as f64 * line_height,
            lines,
            size,
            line_height,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// Widths are estimated so that rendering needs no browser. The estimate leans
/// slightly wide because the reader's font is unknown.
pub fn measure(text: &str, size: f64) -> f64 {
    let em = |c: char| match c {
        'i' | 'l' | 'j' | 'I' | '.' | ',' | ':' | ';' | '\'' | '|' | '!' | '(' | ')' | '[' | ']' | '`' => 0.3,
        ' ' | 'f' | 'r' | 't' | '-' | '/' | '\\' | '"' => 0.37,
        'm' | 'w' | 'M' | 'W' | '@' | '%' => 0.9,
        'A'..='Z' | '&' | '+' | '=' | '<' | '>' | '~' | '#' => 0.69,
        _ => match c.width() {
            Some(2) => 1.15,
            Some(0) => 0.0,
            _ => 0.57,
        },
    };
    text.chars().map(em).sum::<f64>() * size
}

fn wrap(line: &str, size: f64, max_width: f64) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in line.split_whitespace() {
        let longer = if current.is_empty() { word.to_string() } else { format!("{current} {word}") };
        if !current.is_empty() && measure(&longer, size) > max_width {
            lines.push(std::mem::replace(&mut current, word.to_string()));
        } else {
            current = longer;
        }
    }
    lines.push(current);
    lines
}
