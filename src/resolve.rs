use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use indexmap::{IndexMap, IndexSet};

use crate::diagnostics::{Reporter, Source, Span, closest};
use crate::icons::OTHER_NAMES;
use crate::looks::{Color, Look, MODIFIERS, basic_look};
use crate::parse::{Chain, Instructions, Literal, NodeExpr, Part, Ref, Statement, StatementKind, Text, Word, parse};
use crate::placing::{Arrangement, CONTAINERS, PLACING_WORDS, Placing, container_hint};
use crate::plugin::{Opener, Template};

/// What is directly inside a container, one list per line it was written on. `None` is an empty cell.
pub type Lines = Vec<Vec<Option<String>>>;

#[derive(Debug)]
pub struct Node {
    pub id: String,
    pub name: Option<String>,
    pub kind: String,
    pub label: String,
    pub details: Vec<String>,
    pub look: Look,
    pub group: Option<String>,
    pub span: Span,
    pub step: Option<Step>,
}

/// What `braki run` does when it gets to a node.
#[derive(Debug)]
pub struct Step {
    /// What it is given to do, or only its label if nothing else was said.
    pub text: Vec<Piece>,
    /// Whether the text is more than the label.
    pub has_text: bool,
    pub can_edit: bool,
    pub model: Option<String>,
    /// How often it may run, when arrows go around in a circle.
    pub times: Option<usize>,
}

/// Part of some text. What a step returns is only known once it has run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    /// The name of a step, and possibly what to take from its result: `tests` or `tests.code`.
    Result(String),
}

#[derive(Debug)]
pub struct Group {
    pub id: String,
    pub span: Span,
    pub label: String,
    pub look: Look,
    pub group: Option<String>,
    /// Rows, columns and grids only place things; they are not drawn.
    pub visible: bool,
    pub placing: Placing,
    pub lines: Lines,
}

#[derive(Debug)]
pub struct Edge {
    /// Where the link starts, including when it joins several pairs.
    pub start: usize,
    pub from: String,
    pub to: String,
    pub label: String,
    /// From `{decision:outcome}`.
    pub outcome: String,
    pub arrow_start: bool,
    pub arrow_end: bool,
    pub look: Look,
    /// The visible group whose braces this edge was written in.
    pub group: Option<String>,
}

#[derive(Debug)]
pub struct Diagram {
    pub title: String,
    pub layout: String,
    pub dark: Option<bool>,
    pub placing: Placing,
    pub lines: Lines,
    /// In source order.
    pub nodes: Vec<Node>,
    /// Inputs that only text uses, which aren't drawn.
    pub inputs: Vec<Node>,
    pub groups: Vec<Group>,
    pub edges: Vec<Edge>,
}

#[derive(Default)]
pub struct Vocabulary {
    pub shapes: IndexSet<String>,
    pub icons: IndexSet<String>,
    pub layouts: IndexSet<String>,
    pub colors: IndexMap<String, Color>,
    /// Braki sources whose types are always available.
    pub types: Vec<Rc<Source>>,
}

/// The built-in types are ordinary braki, so a diagram can restyle or replace any of them.
pub const BUILT_IN_TYPES: &str = include_str!("types.braki");

const RESERVED: [&str; 6] = ["diagram", "open", "use", "row", "column", "grid"];

#[derive(Clone)]
struct TypeDef {
    source: Rc<Source>,
    looks: Vec<Word>,
    template: Option<Rc<Template>>,
    imported: bool,
}

#[derive(Clone)]
struct TextDef {
    source: Rc<Source>,
    value: Text,
    imported: bool,
}

/// Looks, and the file they were written in.
type SourcedWords = (Rc<Source>, Vec<Word>);

/// Something written on a line by itself, so that it belongs to the container around it.
struct Cell {
    id: Option<String>,
    span: Span,
    /// Referred to, rather than created here.
    listed: bool,
}

/// One end of an arrow: the node, and the outcome it was mentioned with.
struct End {
    id: String,
    outcome: String,
}

struct Resolver<'a> {
    entry: Rc<Source>,
    reporter: &'a mut Reporter,
    vocabulary: &'a Vocabulary,
    open: &'a Opener<'a>,
    /// String vars defined by whoever is embedding this file, e.g. `label`.
    vars: &'a HashMap<String, String>,
    types: IndexMap<String, TypeDef>,
    restyles: HashMap<String, Vec<SourcedWords>>,
    texts: IndexMap<String, TextDef>,
    diagram_looks: Vec<SourcedWords>,
    names: IndexSet<String>,
    /// The names of steps, whose results text can use.
    steps: HashSet<String>,
    kits_loaded: HashSet<String>,
    /// Words and vars are read once per use; complain about each only once.
    reported: HashSet<(String, usize)>,
    /// Ids of everything that exists so far.
    made: HashSet<String>,
    /// The lines of each container; the diagram itself is `None`.
    lines: Vec<(Option<String>, Vec<Vec<Cell>>)>,
    pending_looks: Vec<(String, Look)>,
    joins: Vec<(String, String, Span)>,
    anonymous: usize,
    diagram: Diagram,
}

pub fn resolve(
    entry: Rc<Source>,
    reporter: &mut Reporter,
    vocabulary: &Vocabulary,
    open: &Opener,
    vars: &HashMap<String, String>,
) -> Diagram {
    let mut r = Resolver {
        entry: entry.clone(),
        reporter,
        vocabulary,
        open,
        vars,
        types: IndexMap::new(),
        restyles: HashMap::new(),
        texts: IndexMap::new(),
        diagram_looks: Vec::new(),
        names: IndexSet::new(),
        steps: HashSet::new(),
        kits_loaded: HashSet::from([entry.name.clone()]),
        reported: HashSet::new(),
        made: HashSet::new(),
        lines: Vec::new(),
        pending_looks: Vec::new(),
        joins: Vec::new(),
        anonymous: 0,
        diagram: Diagram {
            title: String::new(),
            layout: "flow".to_string(),
            dark: None,
            placing: Placing::default(),
            lines: Vec::new(),
            nodes: Vec::new(),
            inputs: Vec::new(),
            groups: Vec::new(),
            edges: Vec::new(),
        },
    };
    let built_in = Rc::new(Source { name: "built-in types".to_string(), text: BUILT_IN_TYPES.to_string() });
    for source in std::iter::once(&built_in).chain(&vocabulary.types) {
        let statements = parse(source, r.reporter);
        r.collect(&statements, source, true);
    }
    let statements = parse(&entry, r.reporter);
    r.collect(&statements, &entry, false);
    r.name_nodes(&statements);
    // Read every type once, so a mistake in an unused one is still reported.
    for name in r.types.keys().cloned().collect::<Vec<_>>() {
        r.type_look(&name, &[]);
    }
    r.read_diagram_looks();
    let lines = r.build(&statements, None);
    r.lines.push((None, lines));
    r.finish();
    r.diagram
}

impl Resolver<'_> {
    // --- Pass 1: definitions, so that everything can be used before it is defined. ---

    fn collect(&mut self, list: &[Statement], source: &Rc<Source>, imported: bool) {
        // Kits first, so the file's own definitions win wherever use() is written.
        for s in list {
            if let StatementKind::Use { path } = &s.kind {
                self.use_kit(path, s.span, source);
            }
        }
        for s in list {
            match &s.kind {
                StatementKind::Text { name, value } => {
                    if !imported && self.texts.get(name).is_some_and(|t| !t.imported) {
                        self.reporter.error(source, s.span, format!("text '{name}' is already defined"), None);
                    } else {
                        let def = TextDef { source: source.clone(), value: value.clone(), imported };
                        self.texts.insert(name.clone(), def);
                    }
                }
                StatementKind::Type { name, looks } => self.define_type(name, looks, None, s.span, source, imported),
                StatementKind::Open { name, path, looks } => {
                    self.define_type(name, looks, Some(path), s.span, source, imported)
                }
                StatementKind::Diagram { title, looks } => {
                    self.diagram_looks.push((source.clone(), looks.clone()));
                    if let (Some(title), false) = (title, imported) {
                        self.diagram.title = self.text(title, source, &[]);
                    }
                }
                StatementKind::Chain(_) if imported => self.reporter.warn(
                    source,
                    s.span,
                    "nodes in a file loaded with use() are ignored",
                    hint("use() shares types, text and looks; open() embeds a whole diagram"),
                ),
                StatementKind::Chain(chain) => {
                    for body in bodies(chain) {
                        self.collect(body, source, false);
                    }
                }
                StatementKind::Use { .. } | StatementKind::Restyle { .. } => {}
            }
        }
        for s in list {
            if let StatementKind::Restyle { name, looks } = &s.kind {
                if self.types.contains_key(name) {
                    self.restyles.entry(name.clone()).or_default().push((source.clone(), looks.clone()));
                } else {
                    let hint = self.type_hint(name);
                    self.reporter.error(source, s.span, format!("there is no type called '{name}'"), hint);
                }
            }
        }
    }

    fn define_type(
        &mut self,
        name: &str,
        looks: &[Word],
        path: Option<&Text>,
        span: Span,
        source: &Rc<Source>,
        imported: bool,
    ) {
        if RESERVED.contains(&name) {
            self.reporter.error(source, span, format!("'{name}' is a reserved word"), None);
        } else if !imported && self.types.get(name).is_some_and(|t| !t.imported) {
            self.reporter.error(source, span, format!("type '{name}' is already defined"), None);
        } else {
            let template = path.and_then(|path| self.try_open(path, source)).map(Rc::new);
            let def = TypeDef { source: source.clone(), looks: looks.to_vec(), template, imported };
            self.types.insert(name.to_string(), def);
            self.restyles.remove(name);
        }
    }

    fn use_kit(&mut self, path: &Text, span: Span, source: &Rc<Source>) {
        let kit = match self.try_open(path, source) {
            None => return,
            Some(Template::Braki(kit)) => Rc::new(kit),
            Some(_) => {
                let hint = hint("name = open(\"...\") makes a node type from other files");
                return self.reporter.error(source, span, "use() only works with .braki files", hint);
            }
        };
        if self.kits_loaded.insert(kit.name.clone()) {
            let statements = parse(&kit, self.reporter);
            self.collect(&statements, &kit, true);
        }
    }

    fn try_open(&mut self, path: &Text, source: &Rc<Source>) -> Option<Template> {
        let target = self.text(path, source, &[]);
        (self.open)(&target, source).map_err(|message| self.reporter.error(source, path.span, message, None)).ok()
    }

    // --- Pass 2: learn every name, so arrows can point forwards. ---

    fn name_nodes(&mut self, list: &[Statement]) {
        let entry = self.entry.clone();
        for s in list {
            let StatementKind::Chain(chain) = &s.kind else { continue };
            if let Some(name) = &chain.name {
                let first = &chain.stops[0];
                if first.len() > 1 {
                    let hint = hint("define each node on its own line");
                    self.reporter.error(&entry, s.span, format!("'{name}' can only name one node"), hint);
                } else if let NodeExpr::Empty(span) = &first[0] {
                    self.reporter.error(&entry, *span, "an empty cell can't have a name", None);
                } else if let NodeExpr::Ref(r) = &first[0] {
                    let message = format!("'{name}' would be a second name for {{{}}}", r.name);
                    self.reporter.error(&entry, r.span, message, Some(format!("use {{{}}} directly", r.name)));
                } else if !self.names.insert(name.clone()) {
                    self.reporter.error(&entry, s.span, format!("'{name}' is already defined"), None);
                } else if matches!(&first[0], NodeExpr::Literal(Literal { step: Some(_), .. })) {
                    self.steps.insert(name.clone());
                    if self.texts.contains_key(name) {
                        self.reporter.error(&entry, s.span, format!("'{name}' is also the name of some text"), None);
                    }
                }
            }
            for body in bodies(chain) {
                self.name_nodes(body);
            }
        }
    }

    fn read_diagram_looks(&mut self) {
        let layouts = &self.vocabulary.layouts;
        for (source, words) in std::mem::take(&mut self.diagram_looks) {
            let (words, problems) = self.diagram.placing.read(&words);
            for p in problems {
                self.reporter.error(&source, p.span, p.message, Some(p.hint));
            }
            for word in words {
                let w = word.value.as_str();
                match w {
                    "light" | "dark" => self.diagram.dark = Some(w == "dark"),
                    _ if layouts.contains(w) => self.diagram.layout = w.to_string(),
                    _ => {
                        let layouts = layouts.iter().map(String::as_str);
                        let known: Vec<&str> =
                            ["light", "dark"].into_iter().chain(PLACING_WORDS).chain(layouts).collect();
                        let hint = match closest(w, known.iter().copied()) {
                            Some(near) => format!("did you mean '{near}'?"),
                            None => format!("choose from: {}", known.join(", ")),
                        };
                        let message = format!("'{w}' is not something a diagram can be");
                        self.reporter.error(&source, word.span, message, Some(hint));
                    }
                }
            }
        }
    }

    // --- Pass 3: nodes, groups and edges, in source order. ---

    fn build(&mut self, list: &[Statement], group: Option<&str>) -> Vec<Vec<Cell>> {
        let mut lines = Vec::new();
        for s in list {
            if let StatementKind::Chain(chain) = &s.kind {
                lines.push(self.build_chain(chain, group));
            }
        }
        lines
    }

    /// Returns what the line adds to the container around it: the nodes it creates, and any listed alone.
    fn build_chain(&mut self, chain: &Chain, group: Option<&str>) -> Vec<Cell> {
        let entry = self.entry.clone();
        let alone = chain.links.is_empty();
        let mut cells = Vec::new();
        let mut stops = Vec::new();
        for (i, stop) in chain.stops.iter().enumerate() {
            let mut ends = Vec::new();
            for (j, expr) in stop.iter().enumerate() {
                match expr {
                    NodeExpr::Ref(r) => {
                        let id = self.refer(r, group.filter(|_| alone));
                        if alone && id.is_some() {
                            cells.push(Cell { id: id.clone(), span: r.span, listed: true });
                        }
                        let outcome = r.outcome.as_ref().map(|o| self.text(o, &entry, &[])).unwrap_or_default();
                        ends.extend(id.map(|id| End { id, outcome }));
                    }
                    NodeExpr::Literal(literal) => {
                        let name = chain.name.as_deref().filter(|_| i == 0 && j == 0);
                        let id = self.create(literal, name, group);
                        cells.push(Cell { id: Some(id.clone()), span: literal.span, listed: false });
                        ends.push(End { id, outcome: String::new() });
                    }
                    NodeExpr::Empty(span) => {
                        let in_grid = self.placing(group).arrangement == Arrangement::Grid;
                        if !in_grid || !alone {
                            let hint = hint("in a grid, each line is a row: {a}, ., {b}");
                            self.reporter.error(&entry, *span, "'.' is an empty cell, which only a grid has", hint);
                        }
                        cells.push(Cell { id: None, span: *span, listed: false });
                    }
                }
            }
            stops.push(ends);
        }

        let mut around = group;
        while let Some(g) = around.and_then(|id| self.diagram.groups.iter().find(|g| g.id == id && !g.visible)) {
            around = g.group.as_deref();
        }
        let around = around.map(str::to_string);
        for (link, pair) in chain.links.iter().zip(stops.windows(2)) {
            let mut look = self.type_look("edge", &[]);
            look.add(self.read_looks(&link.looks, &entry, true, &[]));
            look.dashed |= link.dashed;
            let label = link.label.as_ref().map(|l| self.text(l, &entry, &[])).unwrap_or_default();
            for a in &pair[0] {
                for b in &pair[1] {
                    // An edge always runs from its source, so left-pointing arrows are flipped here.
                    let (from, to) = if link.left && !link.right { (b, a) } else { (a, b) };
                    let directed = link.left != link.right;
                    let outcome = if from.outcome.is_empty() && !directed { &to.outcome } else { &from.outcome };
                    let edge = Edge {
                        start: link.start,
                        from: from.id.clone(),
                        to: to.id.clone(),
                        label: label.clone(),
                        outcome: outcome.clone(),
                        arrow_start: link.left && link.right,
                        arrow_end: link.left || link.right,
                        look: look.clone(),
                        group: around.clone(),
                    };
                    self.add_edge(edge);
                }
            }
        }
        self.warn_about_unused_outcomes(chain);
        cells
    }

    fn placing(&self, container: Option<&str>) -> &Placing {
        let group = container.and_then(|id| self.diagram.groups.iter().find(|g| g.id == id));
        group.map_or(&self.diagram.placing, |g| &g.placing)
    }

    /// `{a}>{b:yes}>{c}` and `{a}>{b:no}>{d}` both state `a>b`. In a flow that is one arrow;
    /// in a sequence, saying it twice means it happens twice.
    fn add_edge(&mut self, edge: Edge) {
        // Everything but the group, which only says where the arrow was written.
        fn drawn(e: &Edge) -> (&str, &str, &str, &str, bool, bool, &Look) {
            (&e.from, &e.to, &e.label, &e.outcome, e.arrow_start, e.arrow_end, &e.look)
        }
        if self.diagram.layout == "sequence" || self.diagram.edges.iter().all(|e| drawn(e) != drawn(&edge)) {
            self.diagram.edges.push(edge);
        }
    }

    /// `listed_in` is the group whose body this reference stands alone in, which makes it a member.
    fn refer(&mut self, r: &Ref, listed_in: Option<&str>) -> Option<String> {
        let entry = self.entry.clone();
        if !self.names.contains(&r.name) {
            let hint = if let Some(near) = closest(&r.name, self.names.iter().map(String::as_str)) {
                format!("did you mean {{{near}}}?")
            } else if self.texts.contains_key(&r.name) {
                format!("'{0}' is text; use it inside a label: [${{{0}}}]", r.name)
            } else {
                format!("define it: {} = [label]", r.name)
            };
            self.reporter.error(&entry, r.span, format!("there is no node called '{}'", r.name), Some(hint));
            return None;
        }
        if !r.looks.is_empty() {
            let look = self.read_looks(&r.looks, &entry, false, &[]);
            self.pending_looks.push((r.name.clone(), look));
        }
        if let Some(group) = listed_in {
            self.joins.push((r.name.clone(), group.to_string(), r.span));
        }
        Some(r.name.clone())
    }

    fn create(&mut self, literal: &Literal, name: Option<&str>, group: Option<&str>) -> String {
        let entry = self.entry.clone();
        let kind = literal.kind.as_deref().unwrap_or("node");
        // A repeated name was already reported; don't create a second node with its id.
        let id = match name {
            Some(name) if self.names.contains(name) && !self.made.contains(name) => name.to_string(),
            _ => {
                self.anonymous += 1;
                format!("#{}", self.anonymous)
            }
        };
        self.made.insert(id.clone());

        let visible = !CONTAINERS.contains(&kind);
        let mut placing = Placing::container(kind);
        let mut words = literal.looks.clone();
        if literal.body.is_some() {
            let problems;
            (words, problems) = placing.read(&words);
            for p in problems {
                self.reporter.error(&entry, p.span, p.message, Some(p.hint));
            }
        }
        if !visible {
            for word in words.drain(..) {
                let message = format!("a {kind} can't be '{}'", word.value);
                self.reporter.error(&entry, word.span, message, Some(container_hint(kind, &word.value)));
            }
        }

        let label = self.text(&literal.label, &entry, &[]);
        if visible && !self.types.contains_key(kind) || kind == "edge" {
            let hint = if usual_name(kind).is_none() && self.vocabulary.shapes.contains(kind) {
                Some(format!("'{kind}' is a shape; make it a type first: {kind} = ({kind})"))
            } else {
                self.type_hint(kind)
            };
            let start = literal.span.start;
            let span = Span { start, end: start + kind.len() };
            self.reporter.error(&entry, span, format!("there is no type called '{kind}'"), hint);
        }
        let step = literal.step.as_ref().map(|given| self.read_step(kind, literal, given, &mut words));
        let mut look = self.type_look(kind, &[]);
        look.add(self.read_looks(&words, &entry, false, &[]));
        let group = group.map(str::to_string);
        if let Some(body) = &literal.body {
            let lines = Vec::new();
            self.diagram.groups.push(Group {
                id: id.clone(),
                span: literal.span,
                label,
                look,
                group,
                visible,
                placing,
                lines,
            });
            let lines = self.build(body, Some(&id));
            self.lines.push((Some(id.clone()), lines));
        } else {
            let mut details: Vec<String> = literal.details.iter().map(|d| self.text(d, &entry, &[])).collect();
            let agent =
                [("claude", "Claude"), ("gpt", "GPT"), ("grok", "Grok")].into_iter().find(|(name, _)| *name == kind);
            details.extend(agent.filter(|_| step.is_some()).map(|(_, name)| name.to_string()));
            self.diagram.nodes.push(Node {
                id: id.clone(),
                name: name.map(str::to_string),
                kind: kind.to_string(),
                label,
                details,
                look,
                group,
                span: literal.span,
                step,
            });
        }
        id
    }

    /// Takes the words that are about running out of the looks.
    fn read_step(&mut self, kind: &str, literal: &Literal, given: &Instructions, words: &mut Vec<Word>) -> Step {
        let entry = self.entry.clone();
        let mut text = Vec::new();
        self.expand(given.0.as_ref().unwrap_or(&literal.label), &entry, &[], &mut text);
        let mut step = Step { text, has_text: given.0.is_some(), can_edit: false, model: None, times: None };
        let is_agent = matches!(kind, "prompt" | "claude" | "gpt" | "grok");
        let mut looks = Vec::new();
        let mut all = std::mem::take(words).into_iter().peekable();
        while let Some(word) = all.next() {
            let start = word.span.start;
            let problem = match word.value.as_str() {
                "can" | "model" if !is_agent => {
                    Some(("only a step for an agent can have this", "prompt, claude, gpt or grok"))
                }
                "can" => match all.next_if(|next| next.value == "edit") {
                    Some(_) => {
                        step.can_edit = true;
                        None
                    }
                    None => Some((
                        "'can' needs to say what",
                        "(can edit) lets an agent change files; it can always read them",
                    )),
                },
                "model" => match all.next() {
                    Some(name) if is_model(&name.value) => {
                        step.model = Some(name.value);
                        None
                    }
                    _ => Some(("'model' needs the name of one", "for example (model haiku)")),
                },
                "up" if all.peek().is_some_and(|next| next.value == "to") => {
                    all.next();
                    let times = all.next().and_then(|n| n.value.parse().ok()).filter(|n| (1..=100).contains(n));
                    step.times = times;
                    times
                        .is_none()
                        .then_some(("'up to' needs a number from 1 to 100", "(up to 5) lets a step run five times"))
                }
                _ => {
                    looks.push(word);
                    None
                }
            };
            if let Some((message, hint)) = problem {
                let span = Span { start, end: literal.span.end };
                self.reporter.error(&entry, span, message, Some(hint.to_string()));
                // The words after it only made sense together with it.
                break;
            }
        }
        *words = looks;
        step
    }

    fn warn_about_unused_outcomes(&mut self, chain: &Chain) {
        for (i, stop) in chain.stops.iter().enumerate() {
            let after = chain.links.get(i).is_some_and(|l| l.right || !l.left);
            let before = i > 0 && (chain.links[i - 1].left || !chain.links[i - 1].right);
            for expr in stop {
                if let NodeExpr::Ref(r) = expr
                    && r.outcome.is_some()
                    && !after
                    && !before
                {
                    self.reporter.warn(
                        &self.entry,
                        r.span,
                        "this outcome has no arrow leaving it, so it is not shown",
                        Some(format!("continue the chain: {{{}:...}}>{{next}}", r.name)),
                    );
                }
            }
        }
    }

    /// Work that needs every node to exist first, then checks on the finished diagram.
    fn finish(&mut self) {
        let entry = self.entry.clone();
        for (id, look) in std::mem::take(&mut self.pending_looks) {
            if let Some(node) = self.diagram.nodes.iter_mut().find(|n| n.id == id) {
                node.look.add(look);
            } else if let Some(group) = self.diagram.groups.iter_mut().find(|g| g.id == id) {
                group.look.add(look);
            }
        }
        for (id, container, span) in std::mem::take(&mut self.joins) {
            if self.is_within(&container, &id) {
                self.reporter.error(&entry, span, "a group cannot contain itself", None);
                continue;
            }
            let current = self.container_of(&id).map(str::to_string);
            // The innermost place it is listed in wins: a row inside a group can place what the group holds.
            if current.as_ref().is_none_or(|current| self.is_within(&container, current)) {
                if let Some(node) = self.diagram.nodes.iter_mut().find(|n| n.id == id) {
                    node.group = Some(container);
                } else if let Some(group) = self.diagram.groups.iter_mut().find(|g| g.id == id) {
                    group.group = Some(container);
                }
            } else if let Some(current) = current
                && !self.is_within(&current, &container)
            {
                let drawn = |id: &str| self.diagram.groups.iter().any(|g| g.id == id && g.visible);
                let (message, hint) = if drawn(&current) && drawn(&container) {
                    ("this is already in another group", "a node can only be in one group")
                } else if drawn(&current) {
                    ("this is inside a group, so it can't be placed from outside", "place the group itself instead")
                } else {
                    ("this already has a place", "a grid can line things up both ways")
                };
                self.reporter.error(&entry, span, message, Some(hint.to_string()));
            }
        }
        self.settle_lines();
        self.spread_edges();
        self.put_inputs_aside();

        let mut seen = HashSet::new();
        for node in &self.diagram.nodes {
            if node.name.is_none()
                && !seen.insert((&node.kind, &node.label, &node.details))
                && node.kind != "note"
                && !node.label.is_empty()
            {
                self.reporter.warn(
                    &entry,
                    node.span,
                    format!("this is a second, separate '{}' node", node.label),
                    hint("to reuse one node, name it once and refer to it as {name}"),
                );
            }
            let connected = self.diagram.edges.iter().any(|e| e.from == node.id || e.to == node.id);
            let lonely = !self.diagram.edges.is_empty() && !connected && node.group.is_none();
            if lonely && node.kind != "note" && node.kind != "text" {
                let name = node.name.as_ref().unwrap_or(&node.label);
                self.reporter.warn(&entry, node.span, format!("nothing is connected to '{name}'"), None);
            }
        }
    }

    /// An input is part of the drawing only if an arrow uses it, or if it has been given a place.
    fn put_inputs_aside(&mut self) {
        let Diagram { nodes, inputs, edges, lines, .. } = &mut self.diagram;
        let aside = |n: &mut Node| {
            n.kind == "input"
                && n.step.is_some()
                && n.group.is_none()
                && !edges.iter().any(|e| e.from == n.id || e.to == n.id)
        };
        if !edges.is_empty() {
            inputs.extend(nodes.extract_if(.., aside));
            lines.iter_mut().for_each(|line| line.retain(|id| !inputs.iter().any(|n| Some(&n.id) == id.as_ref())));
            lines.retain(|line| !line.is_empty());
        }
    }

    fn container_of(&self, id: &str) -> Option<&str> {
        let node = self.diagram.nodes.iter().find(|n| n.id == id).map(|n| &n.group);
        node.or_else(|| self.diagram.groups.iter().find(|g| g.id == id).map(|g| &g.group))?.as_deref()
    }

    /// Now that everything has its container, keeps in each line only what belongs there, once.
    fn settle_lines(&mut self) {
        let entry = self.entry.clone();
        for (container, lines) in std::mem::take(&mut self.lines) {
            let ordered = self.placing(container.as_deref()).arrangement != Arrangement::Flow;
            let listed: HashSet<String> =
                lines.iter().flatten().filter(|c| c.listed).filter_map(|c| c.id.clone()).collect();
            let mut placed = HashSet::new();
            let mut settled = Vec::new();
            for line in lines {
                let mut cells = Vec::new();
                for cell in line {
                    if let Some(id) = &cell.id {
                        // Listing something says where it goes; defining it nearby doesn't.
                        let elsewhere = self.container_of(id) != container.as_deref();
                        if elsewhere || (!cell.listed && listed.contains(id)) {
                            continue;
                        }
                        if !placed.insert(id.clone()) {
                            if ordered {
                                self.reporter.error(&entry, cell.span, format!("'{id}' is already placed here"), None);
                            }
                            continue;
                        }
                    }
                    cells.push(cell.id);
                }
                if !cells.is_empty() {
                    settled.push(cells);
                }
            }
            match container.and_then(|id| self.diagram.groups.iter_mut().find(|g| g.id == id)) {
                Some(group) => group.lines = settled,
                None => self.diagram.lines = settled,
            }
        }
    }

    /// Rows, columns and grids can't be seen, so an arrow to one goes to everything in it.
    fn spread_edges(&mut self) {
        for edge in std::mem::take(&mut self.diagram.edges) {
            let (from, to) = (self.drawn_in(&edge.from), self.drawn_in(&edge.to));
            let spread = from != [edge.from.as_str()] || to != [edge.to.as_str()];
            let pairs: Vec<(String, String)> =
                from.iter().flat_map(|a| to.iter().map(|b| (a.to_string(), b.to_string()))).collect();
            for (from, to) in pairs.into_iter().filter(|(from, to)| !spread || from != to) {
                self.add_edge(Edge {
                    from,
                    to,
                    label: edge.label.clone(),
                    outcome: edge.outcome.clone(),
                    look: edge.look.clone(),
                    group: edge.group.clone(),
                    ..edge
                });
            }
        }
    }

    fn drawn_in<'s>(&'s self, id: &'s str) -> Vec<&'s str> {
        match self.diagram.groups.iter().find(|g| g.id == id && !g.visible) {
            Some(group) => group.lines.iter().flatten().flatten().flat_map(|member| self.drawn_in(member)).collect(),
            None => vec![id],
        }
    }

    /// Whether a group is, or is somewhere inside, another one.
    fn is_within(&self, inner: &str, outer: &str) -> bool {
        let mut at = Some(inner);
        while let Some(id) = at {
            if id == outer {
                return true;
            }
            at = self.diagram.groups.iter().find(|g| g.id == id).and_then(|g| g.group.as_deref());
        }
        false
    }

    // --- Looks and text ---

    /// Definition first, then each `type(...)` restyle in order.
    fn type_look(&mut self, name: &str, resolving: &[&str]) -> Look {
        let Some(def) = self.types.get(name).cloned() else { return Look::default() };
        let resolving = [resolving, &[name]].concat();
        let on_edge = name == "edge";
        let mut look = Look { template: def.template, ..Look::default() };
        look.add(self.read_looks(&def.looks, &def.source, on_edge, &resolving));
        for (source, words) in self.restyles.get(name).cloned().unwrap_or_default() {
            look.add(self.read_looks(&words, &source, on_edge, &resolving));
        }
        look
    }

    /// Later words win.
    fn read_looks(&mut self, words: &[Word], source: &Rc<Source>, on_edge: bool, resolving: &[&str]) -> Look {
        let mut look = Look::default();
        for word in words {
            let w = word.value.as_str();
            if let Some(basic) = basic_look(w) {
                look.add(basic);
            } else if let Some(color) = self.vocabulary.colors.get(w) {
                look.color = Some(*color);
            } else if self.vocabulary.shapes.contains(w) && !on_edge {
                look.shape = Some(w.to_string());
            } else if self.vocabulary.icons.contains(w) && (resolving.contains(&w) || !self.types.contains_key(w)) {
                // A type with the same name is this icon with more looks, so that goes first elsewhere.
                look.icon = Some(w.to_string());
            } else if self.types.contains_key(w) {
                if resolving.contains(&w) {
                    let hint = Some(format!("to adjust a type, write {w}(...) without the ="));
                    self.reporter.error(source, word.span, format!("'{w}' is defined in terms of itself"), hint);
                } else {
                    look.add(self.type_look(w, resolving));
                }
            } else if self.reported.insert((source.name.clone(), word.span.start)) {
                let hint = self.look_hint(w);
                let message = if self.vocabulary.shapes.contains(w) {
                    format!("'{w}' is a shape, which an arrow can't have")
                } else {
                    format!("'{w}' is not a look")
                };
                self.reporter.error(source, word.span, message, hint);
            }
        }
        look
    }

    fn look_hint(&self, word: &str) -> Option<String> {
        let v = self.vocabulary;
        if v.shapes.contains(word) {
            return None;
        }
        if word == "light" || word == "dark" || v.layouts.contains(word) {
            return Some(format!("that belongs to the whole diagram: diagram({word})"));
        }
        if PLACING_WORDS.contains(&word) {
            return Some("position is up to what holds a node: row, column, grid, group or diagram".to_string());
        }
        let shapes = || v.shapes.iter().map(String::as_str);
        let colors = || v.colors.keys().map(String::as_str);
        let types = self.types.keys().map(String::as_str);
        let known = shapes().chain(colors()).chain(MODIFIERS.iter().copied()).chain(types);
        Some(match usual_name(word).or_else(|| closest(word, known)) {
            Some(near) => format!("did you mean '{near}'?"),
            None => format!(
                "colours: {} or #hex; shapes: {}; also: {}",
                colors().collect::<Vec<_>>().join(" "),
                shapes().collect::<Vec<_>>().join(" "),
                MODIFIERS.join(" "),
            ),
        })
    }

    fn text(&mut self, value: &Text, source: &Rc<Source>, resolving: &[&str]) -> String {
        let mut pieces = Vec::new();
        self.expand(value, source, resolving, &mut pieces);
        // A drawing can't know what a step will return, so it shows which step.
        let shown = pieces.into_iter().map(|piece| match piece {
            Piece::Text(text) | Piece::Result(text) => text,
        });
        shown.collect()
    }

    /// Fills in all text that is known, which leaves only the results of steps.
    fn expand(&mut self, value: &Text, source: &Rc<Source>, resolving: &[&str], out: &mut Vec<Piece>) {
        for part in &value.parts {
            let (name, span) = match part {
                Part::Literal(literal) => {
                    push_text(out, literal);
                    continue;
                }
                Part::Var { name, span } => (name.as_str(), *span),
            };
            let found = self.texts.get(name).cloned();
            let circular = resolving.contains(&name);
            if let (Some(def), false) = (&found, circular) {
                self.expand(&def.value, &def.source, &[resolving, &[name]].concat(), out);
            } else if let Some(given) = self.vars.get(name) {
                push_text(out, given);
            } else if self.steps.contains(name.split('.').next().unwrap_or(name)) {
                out.push(Piece::Result(name.to_string()));
            } else if self.reported.insert((source.name.clone(), span.start)) {
                if found.is_some() {
                    self.reporter.error(source, span, format!("'{name}' is defined in terms of itself"), None);
                } else {
                    let known = self.texts.keys().chain(&self.steps).map(String::as_str);
                    let hint = match closest(name, known) {
                        Some(near) => format!("did you mean ${{{near}}}?"),
                        None => format!("define it: {name} = \"...\""),
                    };
                    self.reporter.error(source, span, format!("there is no text called '{name}'"), Some(hint));
                }
            }
        }
    }

    fn type_hint(&self, name: &str) -> Option<String> {
        Some(match usual_name(name).or_else(|| closest(name, self.types.keys().map(String::as_str))) {
            Some(near) => format!("did you mean '{near}'?"),
            None => format!("define it: {name} = (blue round)"),
        })
    }
}

/// What a type is called here, if this is another common name for it.
fn usual_name(name: &str) -> Option<&'static str> {
    let name = name.to_lowercase().replace('-', "_");
    OTHER_NAMES.iter().find(|(other, _)| *other == name).map(|(_, usual)| *usual)
}

fn push_text(out: &mut Vec<Piece>, more: &str) {
    match out.last_mut() {
        Some(Piece::Text(text)) => text.push_str(more),
        _ => out.push(Piece::Text(more.to_string())),
    }
}

/// These are handed to other programs, so they can't look like an option or hold anything unusual.
fn is_model(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "-._/@".contains(c))
}

fn hint(text: &str) -> Option<String> {
    Some(text.to_string())
}

fn bodies(chain: &Chain) -> impl Iterator<Item = &Vec<Statement>> {
    chain.stops.iter().flatten().filter_map(|expr| match expr {
        NodeExpr::Literal(literal) => literal.body.as_ref(),
        NodeExpr::Ref(_) | NodeExpr::Empty(_) => None,
    })
}
