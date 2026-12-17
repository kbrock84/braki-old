use std::rc::Rc;

use crate::plugin::Template;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fill {
    #[default]
    Soft,
    Solid,
    Outline,
}

/// An `#rrggbb` colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub [u8; 3]);

/// How something is drawn. Looks are layered, so a field that says nothing leaves the layer below alone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub shape: Option<String>,
    pub icon: Option<String>,
    pub color: Option<Color>,
    pub fill: Option<Fill>,
    pub dashed: bool,
    pub thick: bool,
    pub faded: bool,
    pub size: Option<(f64, f64)>,
    pub href: Option<String>,
    pub template: Option<Rc<Template>>,
}

impl Look {
    /// Puts another look on top of this one.
    pub fn add(&mut self, top: Look) {
        self.shape = top.shape.or(self.shape.take());
        self.icon = top.icon.or(self.icon.take());
        self.color = top.color.or(self.color);
        self.fill = top.fill.or(self.fill);
        self.dashed |= top.dashed;
        self.thick |= top.thick;
        self.faded |= top.faded;
        self.size = top.size.or(self.size);
        self.href = top.href.or(self.href.take());
        self.template = top.template.or(self.template.take());
    }
}

pub const GRAY: Color = Color([0x64, 0x74, 0x8b]);

pub const COLORS: &[(&str, Color)] = &[
    ("gray", GRAY),
    ("red", Color([0xdc, 0x3d, 0x43])),
    ("orange", Color([0xe8, 0x70, 0x2a])),
    ("yellow", Color([0xd3, 0x9e, 0x00])),
    ("green", Color([0x2f, 0x9e, 0x5b])),
    ("teal", Color([0x0d, 0x94, 0x9e])),
    ("blue", Color([0x3b, 0x7d, 0xdd])),
    ("purple", Color([0x82, 0x57, 0xd9])),
    ("pink", Color([0xd6, 0x48, 0x9a])),
];

pub const MODIFIERS: &[&str] = &["soft", "solid", "outline", "dashed", "thick", "faded"];

/// Reads a word that needs no knowledge of the diagram's own types, shapes or colours.
pub fn basic_look(word: &str) -> Option<Look> {
    let look = Look::default();
    Some(match word {
        "soft" => Look { fill: Some(Fill::Soft), ..look },
        "solid" => Look { fill: Some(Fill::Solid), ..look },
        "outline" => Look { fill: Some(Fill::Outline), ..look },
        "dashed" => Look { dashed: true, ..look },
        "thick" => Look { thick: true, ..look },
        "faded" => Look { faded: true, ..look },
        _ if is_link(word) => Look { href: Some(word.to_string()), ..look },
        _ => match (Color::from_hex(word), size(word)) {
            (Some(color), _) => Look { color: Some(color), ..look },
            (_, Some(size)) => Look { size: Some(size), ..look },
            _ => return None,
        },
    })
}

/// Only schemes that can't run code.
fn is_link(word: &str) -> bool {
    ["http://", "https://", "mailto:", "/", "./", "../"].iter().any(|prefix| word.starts_with(prefix))
}

/// `220x90`
pub fn size(word: &str) -> Option<(f64, f64)> {
    let side = |digits: &str| -> Option<f64> {
        let plain = (1..=4).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
        digits.parse().ok().filter(|n| plain && *n > 0.0)
    };
    let (width, height) = word.split_once('x')?;
    Some((side(width)?, side(height)?))
}

impl Color {
    /// `#rgb` or `#rrggbb`
    pub fn from_hex(text: &str) -> Option<Color> {
        let digits: Vec<u8> =
            text.strip_prefix('#')?.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
        match digits[..] {
            [r, g, b] => Some(Color([r * 17, g * 17, b * 17])),
            [a, b, c, d, e, f] => Some(Color([a * 16 + b, c * 16 + d, e * 16 + f])),
            _ => None,
        }
    }

    pub fn mix(self, to: Color, amount: f64) -> Color {
        Color(std::array::from_fn(|i| {
            let (a, b) = (f64::from(self.0[i]), f64::from(to.0[i]));
            (a + (b - a) * amount).round() as u8
        }))
    }

    fn luminance(self) -> f64 {
        let [r, g, b] = self.0.map(|v| {
            let c = f64::from(v) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// Black or white-ish text, whichever stands out more on this colour.
    fn readable_text(self) -> Color {
        let on_white = 1.05 / (self.luminance() + 0.05);
        let on_ink = (self.luminance() + 0.05) / (LIGHT.ink.luminance() + 0.05);
        if on_white >= on_ink { LIGHT.background } else { LIGHT.ink }
    }
}

impl std::fmt::Display for Color {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub dark: bool,
    pub background: Color,
    pub ink: Color,
}

pub const LIGHT: Theme = Theme { dark: false, background: Color([0xff, 0xff, 0xff]), ink: Color([0x1c, 0x24, 0x30]) };
pub const DARK: Theme = Theme { dark: true, background: Color([0x11, 0x15, 0x1c]), ink: Color([0xe9, 0xed, 0xf3]) };

#[derive(Clone, Copy, Debug)]
pub struct Paint {
    pub fill: Color,
    pub stroke: Color,
    pub text: Color,
}

/// One formula derives every colour, so custom hex colours suit both themes too.
pub fn paint(color: Option<Color>, fill: Fill, theme: Theme) -> Paint {
    let color = color.unwrap_or(GRAY);
    if fill == Fill::Solid {
        return Paint { fill: color, stroke: color.mix(theme.ink, 0.2), text: color.readable_text() };
    }
    let tint = match (fill, theme.dark) {
        (Fill::Outline, _) => 0.0,
        (_, true) => 0.2,
        (_, false) => 0.1,
    };
    Paint {
        fill: theme.background.mix(color, tint),
        stroke: if theme.dark { color.mix(theme.ink, 0.15) } else { color },
        text: color.mix(theme.ink, 0.75),
    }
}
