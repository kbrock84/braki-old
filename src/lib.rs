//! Diagrams from brackets: turns braki source into SVG or HTML.
//!
//! ```
//! let result = braki::render("[a] -hello> [b]", &braki::Options::default());
//! assert!(result.output.unwrap().starts_with("<svg"));
//! ```

mod arrange;
mod components;
mod diagnostics;
#[cfg(any(target_arch = "wasm32", test))]
mod editor;
mod files;
mod icons;
mod layers;
mod layout;
mod looks;
mod nearby;
mod parse;
mod placing;
mod plugin;
mod ranks;
mod render;
mod resolve;
mod route;
mod sequence;
mod shapes;
#[cfg(test)]
mod tests;
mod text;
pub mod workflow;

use std::collections::HashMap;
use std::rc::Rc;

use indexmap::IndexMap;

use diagnostics::{Reporter, Span};
use icons::BUILT_IN_ICONS;
use looks::{COLORS, DARK, LIGHT, Theme};
use render::{Drawing, RenderContext, draw};
use resolve::{Diagram, Vocabulary, resolve};

pub use diagnostics::{Diagnostic, Severity, Source};
pub use files::FileOpener;
pub use layout::{Layout, LayoutEdge, LayoutGroup, LayoutInput, LayoutNode, PlacedEdge, Placement, Rect};
pub use looks::{Color, Paint};
pub use placing::{Align, Arrangement, Direction, Placing};
pub use plugin::{Language, Markup, Opener, Plugin, RenderMarkup, Template, TemplateProps};
pub use resolve::Lines;
pub use shapes::{IconPlace, Point, Shape, point};

/// The language guide, written for people and LLMs alike.
pub const GUIDE: &str = include_str!("../docs/guide.md");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    #[default]
    Svg,
    Html,
}

pub struct Options<'a> {
    pub format: Format,
    /// Shown in messages, and the base for relative paths in `open()` and `use()`.
    pub name: String,
    /// How `open()` and `use()` find files; [`FileOpener`] reads them from disk.
    pub open: Box<Opener<'a>>,
    pub plugins: Vec<Plugin>,
    /// Whether to draw on a dark background, if the diagram doesn't choose itself.
    pub dark: bool,
    /// Whether to number nodes and arrows, as `data-step` and `data-edge`, so that a page can find them.
    pub marks: bool,
}

impl Default for Options<'_> {
    fn default() -> Self {
        Options {
            format: Format::Svg,
            name: "diagram.braki".to_string(),
            open: Box::new(|_, _| Err("open() and use() are not available here".to_string())),
            plugins: Vec::new(),
            dark: false,
            marks: false,
        }
    }
}

pub struct Rendered {
    /// A complete document; missing if there were errors.
    pub output: Option<String>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Turns braki source into a complete SVG or HTML document.
pub fn render(source: &str, options: &Options) -> Rendered {
    let engine = Engine::new(options);
    let mut reporter = Reporter::default();
    let entry = Rc::new(Source { name: options.name.clone(), text: source.to_string() });
    let theme = if options.dark { DARK } else { LIGHT };
    let drawing = engine.draw(entry, &mut reporter, theme, &mut Vec::new(), &HashMap::new());
    let output = drawing.filter(|_| !reporter.failed()).map(|drawing| match options.format {
        Format::Svg => drawing.to_svg(),
        Format::Html => drawing.to_html(),
    });
    Rendered { output, diagnostics: reporter.diagnostics }
}

/// What running a diagram would do.
pub struct Planned {
    /// Missing if there were errors.
    pub plan: Option<workflow::Plan>,
    /// Whether any of its nodes are steps, so that running it makes sense at all.
    pub has_steps: bool,
    pub diagnostics: Vec<Diagnostic>,
}

/// Works out how to run a diagram, without running anything. `prompt` steps go to the given agent.
pub fn plan(source: &str, options: &Options, default: workflow::Agent) -> Planned {
    let engine = Engine::new(options);
    let mut reporter = Reporter::default();
    let entry = Rc::new(Source { name: options.name.clone(), text: source.to_string() });
    let diagram = resolve(entry.clone(), &mut reporter, &engine.vocabulary, engine.open, &HashMap::new());
    let has_steps = diagram.nodes.iter().chain(&diagram.inputs).any(|n| n.step.is_some());
    let plan = (!reporter.failed()).then(|| workflow::plan(&diagram, &entry, &mut reporter, default));
    Planned { plan: plan.filter(|_| !reporter.failed()), has_steps, diagnostics: reporter.diagnostics }
}

struct Engine<'a> {
    shapes: IndexMap<String, Shape>,
    icons: IndexMap<String, String>,
    layouts: IndexMap<String, Layout>,
    vocabulary: Vocabulary,
    open: &'a Opener<'a>,
    marks: bool,
}

impl<'a> Engine<'a> {
    fn new(options: &'a Options<'a>) -> Engine<'a> {
        let named = |name: &&str| name.to_string();
        let mut shapes: IndexMap<String, Shape> =
            shapes::built_in_shapes().iter().map(|(name, shape)| (named(name), *shape)).collect();
        let mut icons: IndexMap<String, String> =
            BUILT_IN_ICONS.iter().map(|(name, path)| (named(name), path.to_string())).collect();
        let mut layouts: IndexMap<String, Layout> =
            layout::BUILT_IN_LAYOUTS.iter().map(|(name, layout)| (named(name), *layout)).collect();
        let mut colors: IndexMap<String, Color> = COLORS.iter().map(|(name, color)| (named(name), *color)).collect();
        let mut types = Vec::new();
        for (i, plugin) in options.plugins.iter().enumerate() {
            shapes.extend(plugin.shapes.iter().cloned());
            icons.extend(plugin.icons.iter().cloned());
            layouts.extend(plugin.layouts.iter().cloned());
            colors.extend(plugin.colors.iter().cloned());
            types.push(Rc::new(Source { name: format!("plugin {} types", i + 1), text: plugin.types.clone() }));
        }
        let vocabulary = Vocabulary {
            shapes: shapes.keys().cloned().collect(),
            icons: icons.keys().cloned().collect(),
            layouts: layouts.keys().cloned().collect(),
            colors,
            types,
        };
        Engine { shapes, icons, layouts, vocabulary, open: &*options.open, marks: options.marks }
    }

    /// `outer` lists the files this one is embedded in, outermost first.
    fn draw(
        &self,
        source: Rc<Source>,
        reporter: &mut Reporter,
        inherited: Theme,
        outer: &mut Vec<String>,
        vars: &HashMap<String, String>,
    ) -> Option<Drawing> {
        let diagram = resolve(source.clone(), reporter, &self.vocabulary, self.open, vars);
        if reporter.failed() {
            return None;
        }
        let theme = match diagram.dark {
            Some(true) => DARK,
            Some(false) => LIGHT,
            None => inherited,
        };
        outer.push(source.name.clone());
        let nested = self.draw_nested(&diagram, &source, reporter, theme, outer);
        outer.pop();
        let context = RenderContext {
            shapes: &self.shapes,
            icons: &self.icons,
            layouts: &self.layouts,
            theme,
            nested: nested?,
            // Only in the outermost one, or the numbers would be there twice.
            marks: self.marks && outer.is_empty(),
        };
        match draw(&diagram, &context) {
            Ok(drawing) => Some(drawing),
            Err(message) => {
                reporter.error(&source, Span { start: 0, end: 1 }, message, None);
                None
            }
        }
    }

    /// Draws every node that is a diagram of its own.
    fn draw_nested(
        &self,
        diagram: &Diagram,
        source: &Source,
        reporter: &mut Reporter,
        theme: Theme,
        files: &mut Vec<String>,
    ) -> Option<HashMap<String, Drawing>> {
        let mut nested = HashMap::new();
        for node in &diagram.nodes {
            let Some(Template::Braki(inner)) = node.look.template.as_deref() else { continue };
            if files.contains(&inner.name) {
                let message = format!("{} ends up containing itself", inner.name);
                reporter.error(source, Span { start: 0, end: 1 }, message, None);
                return None;
            }
            let vars = HashMap::from([
                ("label".to_string(), node.label.clone()),
                ("details".to_string(), node.details.join("\n")),
            ]);
            nested.insert(node.id.clone(), self.draw(Rc::new(inner.clone()), reporter, theme, files, &vars)?);
        }
        Some(nested)
    }
}
