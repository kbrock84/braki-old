use crate::diagnostics::Source;
use crate::layout::Layout;
use crate::looks::{Color, Paint};
use crate::shapes::Shape;

/// What a custom node template is given.
pub struct TemplateProps<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    pub label: &'a str,
    pub details: &'a [String],
    /// Theme-aware colours from the node's looks.
    pub paint: Paint,
}

/// What `open()` produces.
pub enum Template {
    Markup(Markup),
    /// Another diagram, drawn inside the node.
    Braki(Source),
}

/// Compared by identity: two templates are the same only if they came from the same `open()`.
impl PartialEq for Template {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl std::fmt::Debug for Template {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Template")
    }
}

pub struct Markup {
    pub language: Language,
    pub size: Option<(f64, f64)>,
    /// Whether the markup places the label itself. If not, it goes underneath.
    pub shows_label: bool,
    /// The result is inserted as is, so templates must escape what they are given.
    pub render: RenderMarkup,
}

pub type RenderMarkup = Box<dyn Fn(&TemplateProps) -> Result<String, String>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Html,
    Svg,
}

/// How `open()` and `use()` find files: turns a path written in a source into a
/// template, or explains why it can't.
pub type Opener<'a> = dyn Fn(&str, &Source) -> Result<Template, String> + 'a;

/// Everything braki can be taught from Rust.
#[derive(Clone, Default)]
pub struct Plugin {
    pub shapes: Vec<(String, Shape)>,
    /// SVG path data for line drawings on a 24 by 24 grid. Each can be used as a look.
    pub icons: Vec<(String, String)>,
    pub layouts: Vec<(String, Layout)>,
    /// Extra colour words.
    pub colors: Vec<(String, Color)>,
    /// Types written in braki itself, e.g. `lambda = (hexagon orange)`.
    pub types: String,
}
