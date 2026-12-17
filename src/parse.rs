use crate::diagnostics::{Reporter, Source, Span, closest};
use crate::placing::CONTAINERS;

/// Text that may contain `${name}` references to string vars.
#[derive(Clone, Debug)]
pub struct Text {
    pub span: Span,
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug)]
pub enum Part {
    Literal(String),
    Var { name: String, span: Span },
}

/// One word inside `(...)`, e.g. `red`, `dashed`, `220x90`.
#[derive(Clone, Debug)]
pub struct Word {
    pub value: String,
    pub span: Span,
}

/// `{name}` or `{name:outcome}`
#[derive(Debug)]
pub struct Ref {
    pub span: Span,
    pub name: String,
    pub outcome: Option<Text>,
    pub looks: Vec<Word>,
}

/// `[label]`, `type[label]`, `[label | detail | detail]`, `group[label]{ statements }`, `row{ statements }` or
/// `step("label", "instructions")`
#[derive(Debug)]
pub struct Literal {
    pub span: Span,
    pub kind: Option<String>,
    pub label: Text,
    pub details: Vec<Text>,
    pub looks: Vec<Word>,
    pub body: Option<Vec<Statement>>,
    /// For a step: what it is given to do, if that was said, or an empty list of one if not.
    pub step: Option<Instructions>,
}

/// What a step is given, which may be nothing but its label.
#[derive(Clone, Debug)]
pub struct Instructions(pub Option<Text>);

#[derive(Debug)]
pub enum NodeExpr {
    Ref(Ref),
    Literal(Literal),
    /// `.`, an empty cell in a grid.
    Empty(Span),
}

#[derive(Debug)]
pub struct Link {
    pub start: usize,
    pub left: bool,
    pub right: bool,
    pub dashed: bool,
    pub label: Option<Text>,
    pub looks: Vec<Word>,
}

#[derive(Debug)]
pub struct Chain {
    pub name: Option<String>,
    /// Each stop is one or more nodes: `{a}, {b}`.
    pub stops: Vec<Vec<NodeExpr>>,
    /// One fewer than the stops.
    pub links: Vec<Link>,
}

#[derive(Debug)]
pub struct Statement {
    pub span: Span,
    pub kind: StatementKind,
}

#[derive(Debug)]
pub enum StatementKind {
    Text { name: String, value: Text },
    Type { name: String, looks: Vec<Word> },
    Open { name: String, path: Text, looks: Vec<Word> },
    Use { path: Text },
    Restyle { name: String, looks: Vec<Word> },
    Diagram { title: Option<Text>, looks: Vec<Word> },
    Chain(Chain),
}

struct Problem {
    span: Span,
    message: String,
    hint: Option<String>,
}

type Parsed<T> = Result<T, Problem>;

fn problem<T>(span: Span, message: impl Into<String>, hint: impl Into<String>) -> Parsed<T> {
    let hint = hint.into();
    Err(Problem { span, message: message.into(), hint: (!hint.is_empty()).then_some(hint) })
}

/// What `braki run` can do. Each is written like a function: `run("Test it", "cargo test")`.
pub const STEPS: [&str; 7] = ["input", "prompt", "claude", "gpt", "grok", "run", "ask"];

/// Far deeper than any readable diagram, but shallow enough never to exhaust the stack.
const MAX_DEPTH: usize = 50;

/// Scannerless, because what a character means depends on which bracket it is in:
/// `//` is a comment between statements but plain text inside `[https://...]`.
///
/// Everything the grammar looks for is ASCII, so scanning bytes is safe: no
/// byte of a longer UTF-8 character can be mistaken for a bracket.
pub fn parse(source: &Source, reporter: &mut Reporter) -> Vec<Statement> {
    Parser { source, src: &source.text, p: 0, depth: 0, reporter }.block(None)
}

struct Parser<'a> {
    source: &'a Source,
    src: &'a str,
    p: usize,
    depth: usize,
    reporter: &'a mut Reporter,
}

impl Parser<'_> {
    /// Statements up to the end of the file, or up to the `}` that closes a group.
    fn block(&mut self, opened: Option<Span>) -> Vec<Statement> {
        let mut statements = Vec::new();
        let mut clean = true;
        loop {
            self.skip_blank();
            if opened.is_some() && self.peek() == Some(b'}') {
                self.p += 1;
                return statements;
            }
            if self.peek().is_none() {
                // After another mistake, a missing } is most likely just its echo.
                if let (Some(span), true) = (opened, clean) {
                    self.reporter.error(self.source, span, "this '{' is never closed", None);
                }
                return statements;
            }
            let start = self.p;
            match self.whole_statement(opened.is_some()) {
                Ok(statement) => statements.push(statement),
                Err(problem) => {
                    clean = false;
                    self.reporter.error(self.source, problem.span, problem.message, problem.hint);
                    // Resume on the line after the problem so later mistakes are reported too.
                    let from = start.max(problem.span.start).min(self.src.len());
                    self.p = self.find(b'\n', from).unwrap_or(self.src.len());
                }
            }
        }
    }

    fn whole_statement(&mut self, in_group: bool) -> Parsed<Statement> {
        let start = self.p;
        let kind = self.statement()?;
        let span = self.since(start);
        self.skip_spaces();
        match self.peek() {
            None | Some(b'\n') => {}
            Some(b'}') if in_group => {}
            _ if self.src[self.p..].starts_with("//") => {}
            Some(next) => {
                let hint = match next {
                    b'[' | b'{' => "join nodes with an arrow {a}>{b}, or list them {a}, {b}",
                    b':' => "styling uses plain words in parentheses: db(blue dashed)",
                    _ => "",
                };
                return problem(self.here(), format!("unexpected '{}'", self.char_here()), hint);
            }
        }
        Ok(Statement { span, kind })
    }

    fn statement(&mut self) -> Parsed<StatementKind> {
        let start = self.p;
        let Some(name) = self.ident() else {
            return Ok(StatementKind::Chain(self.chain(None)?));
        };
        let name_span = self.since(start);
        self.skip_spaces();
        match self.peek() {
            Some(b'[' | b'(' | b'{') if CONTAINERS.contains(&name.as_str()) => {
                self.p = start;
                Ok(StatementKind::Chain(self.chain(None)?))
            }
            Some(b'[' | b'(') if name == "diagram" => {
                let title = match self.peek() {
                    Some(b'[') => Some(self.bracket_text()?.swap_remove(0)),
                    _ => None,
                };
                Ok(StatementKind::Diagram { title, looks: self.optional_looks()? })
            }
            Some(b'=') => {
                self.p += 1;
                self.skip_spaces();
                self.assignment(name)
            }
            Some(b'(') if name == "use" => Ok(StatementKind::Use { path: self.path_argument("use")? }),
            Some(b'(') if !self.call_starts_at(self.p) => Ok(StatementKind::Restyle { name, looks: self.looks()? }),
            Some(b'[' | b'(') => {
                self.p = start;
                Ok(StatementKind::Chain(self.chain(None)?))
            }
            _ => problem(
                name_span,
                format!("'{name}' on its own doesn't mean anything here"),
                format!("{{{name}}} refers to a node, {name}[...] creates one, {name} = ... names one"),
            ),
        }
    }

    fn assignment(&mut self, name: String) -> Parsed<StatementKind> {
        match self.peek() {
            Some(b'"') => return Ok(StatementKind::Text { name, value: self.quoted()? }),
            Some(b'(') => return Ok(StatementKind::Type { name, looks: self.looks()? }),
            _ => {}
        }
        if self.src[self.p..].starts_with("open") {
            let before = self.p;
            self.p += "open".len();
            self.skip_spaces();
            if self.peek() == Some(b'(') {
                let path = self.path_argument("open")?;
                return Ok(StatementKind::Open { name, path, looks: self.optional_looks()? });
            }
            self.p = before;
        }
        if !self.node_starts_at(self.p) {
            return problem(
                self.here(),
                format!("'{name}' needs a value"),
                format!("a node {name} = [label], text {name} = \"words\", or a type {name} = (blue round)"),
            );
        }
        Ok(StatementKind::Chain(self.chain(Some(name))?))
    }

    /// `("./some/path")`
    fn path_argument(&mut self, callee: &str) -> Parsed<Text> {
        self.p += 1;
        self.skip_spaces();
        if self.peek() != Some(b'"') {
            return problem(
                self.here(),
                format!("{callee}() needs a quoted path"),
                format!("{callee}(\"./file.braki\")"),
            );
        }
        let path = self.quoted()?;
        self.skip_spaces();
        if self.peek() != Some(b')') {
            return problem(self.here(), "expected ')' after the path", "");
        }
        self.p += 1;
        Ok(path)
    }

    fn chain(&mut self, name: Option<String>) -> Parsed<Chain> {
        let mut stops = vec![self.stop()?];
        let mut links = Vec::new();
        while self.seek_arrow() {
            links.push(self.link()?);
            self.skip_spaces();
            stops.push(self.stop()?);
        }
        Ok(Chain { name, stops, links })
    }

    /// Moves to the next arrow, which may be at the start of a later line: such
    /// a line carries on from the one before it.
    fn seek_arrow(&mut self) -> bool {
        self.skip_spaces();
        let mut i = self.p;
        loop {
            i = self.after_gap(i);
            match self.byte(i) {
                Some(b'<' | b'>' | b'-' | b'~') => {
                    self.p = i;
                    return true;
                }
                Some(b'\n') => i += 1,
                Some(b'\r') if self.byte(i + 1) == Some(b'\n') => i += 2,
                Some(b'/') if self.byte(i + 1) == Some(b'/') => match self.find(b'\n', i) {
                    Some(newline) => i = newline,
                    None => return false,
                },
                _ => return false,
            }
        }
    }

    /// One or more nodes: `{a}, {b}, db[c]`
    fn stop(&mut self) -> Parsed<Vec<NodeExpr>> {
        let mut nodes = vec![self.node()?];
        loop {
            let before = self.p;
            self.skip_spaces();
            if self.peek() != Some(b',') {
                self.p = before;
                return Ok(nodes);
            }
            self.p += 1;
            self.skip_blank();
            nodes.push(self.node()?);
        }
    }

    fn node(&mut self) -> Parsed<NodeExpr> {
        let start = self.p;
        if self.peek() == Some(b'{') {
            return Ok(NodeExpr::Ref(self.reference()?));
        }
        if self.peek() == Some(b'.') {
            self.p += 1;
            return Ok(NodeExpr::Empty(self.since(start)));
        }
        let kind = self.ident();
        if let Some(name) = kind.as_deref().filter(|name| CONTAINERS.contains(name)) {
            if self.byte(self.after_gap(self.p)) == Some(b'[') {
                let hint = format!("group[Label]({name}) {{ ... }} has both");
                return problem(self.since(start), format!("a {name} isn't drawn, so it has no label"), hint);
            }
            let label = Text { span: self.since(start), parts: Vec::new() };
            let looks = self.optional_looks()?;
            let body = Some(self.group_body(start, name)?);
            let (span, details) = (self.since(start), Vec::new());
            return Ok(NodeExpr::Literal(Literal { span, kind, label, details, looks, body, step: None }));
        }
        if let Some(name) = kind.as_deref()
            && self.call_starts_at(self.after_gap(self.p))
        {
            let name = name.to_string();
            return Ok(NodeExpr::Literal(self.step(start, &name)?));
        }
        if self.peek() == Some(b'[') {
            let mut details = self.bracket_text()?;
            let label = details.remove(0);
            let looks = self.optional_looks()?;
            let body = match kind.as_deref() {
                Some("group") => Some(self.group_body(start, "group")?),
                _ => None,
            };
            let span = self.since(start);
            return Ok(NodeExpr::Literal(Literal { span, kind, label, details, looks, body, step: None }));
        }
        if let Some(kind) = kind {
            return problem(
                self.since(start),
                format!("'{kind}' is not a node"),
                format!("use {{{kind}}} to refer to one, or {kind}[...] to create one"),
            );
        }
        let after_arrowhead = start > 0 && self.byte(start - 1) == Some(b'>');
        problem(
            self.here(),
            "expected a node here",
            if after_arrowhead {
                "labels go before the arrowhead: {a}-label>{b}"
            } else {
                "nodes look like [label], type[label] or {name}"
            },
        )
    }

    /// `("label", "instructions")(words)`, after the name of the step.
    fn step(&mut self, start: usize, name: &str) -> Parsed<Literal> {
        let example = format!("{name}(\"Label\", \"what to do\")");
        if !STEPS.contains(&name) {
            let hint = match closest(name, STEPS.into_iter().chain(["open"])) {
                Some("open") => {
                    "open(\"./file\") has to be given a name first: card = open(\"./card.html\")".to_string()
                }
                Some(near) => format!("did you mean '{near}'?"),
                None => format!("there are: {}", STEPS.join(", ")),
            };
            return problem(self.since(start), format!("there is no step called '{name}'"), hint);
        }
        self.skip_spaces();
        self.p += 1;
        self.skip_blank();
        let mut texts = Vec::new();
        loop {
            if self.peek() != Some(b'"') {
                return problem(self.here(), format!("{name}() takes text in quotes"), example);
            }
            let mut text = self.quoted()?;
            for part in &mut text.parts {
                if let Part::Literal(literal) = part {
                    *literal = unindent(literal);
                }
            }
            texts.push(text);
            self.skip_blank();
            let more = self.peek() == Some(b',');
            if more {
                self.p += 1;
                self.skip_blank();
            }
            if self.peek() == Some(b')') {
                self.p += 1;
                break;
            }
            if !more || texts.len() == 2 {
                return problem(self.here(), format!("expected ')' to end {name}(...)"), example);
            }
        }
        let instructions = texts.get(1).cloned();
        let (label, kind, looks) = (texts.swap_remove(0), Some(name.to_string()), self.optional_looks()?);
        let (span, step) = (self.since(start), Some(Instructions(instructions)));
        Ok(Literal { span, kind, label, details: Vec::new(), looks, body: None, step })
    }

    /// Whether this is the `("` of a step, rather than a list of looks.
    fn call_starts_at(&self, i: usize) -> bool {
        self.byte(i) == Some(b'(') && self.src[i + 1..].trim_start().starts_with('"')
    }

    fn group_body(&mut self, start: usize, kind: &str) -> Parsed<Vec<Statement>> {
        let span = self.since(start);
        self.skip_spaces();
        if self.peek() != Some(b'{') {
            let opening = if kind == "group" { "group[Backend]" } else { kind };
            return problem(span, format!("a {kind} needs contents"), format!("{opening} {{ {{api}}, {{worker}} }}"));
        }
        if self.depth == MAX_DEPTH {
            return problem(span, "groups are nested too deeply", "");
        }
        self.p += 1;
        self.depth += 1;
        let body = self.block(Some(Span { start: self.p - 1, end: self.p }));
        self.depth -= 1;
        Ok(body)
    }

    fn reference(&mut self) -> Parsed<Ref> {
        let start = self.p;
        self.p += 1;
        self.skip_spaces();
        let name = self.ident();
        let newline = self.find(b'\n', self.p).unwrap_or(usize::MAX);
        let Some(close) = self.find(b'}', self.p).filter(|close| *close < newline) else {
            return problem(self.since(start), "this '{' is never closed", "");
        };
        let span = Span { start, end: close + 1 };
        const NAMES: &str = "names use letters, digits and _";
        let Some(name) = name else {
            return problem(span, "expected a name inside {...}", NAMES);
        };
        self.skip_spaces();
        let mut outcome = None;
        if self.peek() == Some(b':') {
            outcome = Some(self.text_between(self.p + 1, close)?);
        } else if self.p != close {
            return problem(span, format!("'{}' is not a valid name", self.src[start + 1..close].trim()), NAMES);
        }
        self.p = close + 1;
        let looks = self.optional_looks()?;
        Ok(Ref { span: self.since(start), name, outcome, looks })
    }

    /// ```text
    /// >  <  <>            bare arrows
    /// -label>  <label-    labelled, pointing right or left
    /// <label>             both ways
    /// -  -label-          plain line
    /// ```
    /// and `~` in place of `-` for a dashed line. Doubled shafts (`-->`, `<-label-`)
    /// are fine. Any of them can be followed by `(looks)`.
    fn link(&mut self) -> Parsed<Link> {
        let start = self.p;
        if self.peek() == Some(b'>') {
            self.p += 1;
            return self.finish_link(start, false, true, false, None);
        }
        let left = self.peek() == Some(b'<');
        if left {
            self.p += 1;
            if self.target_starts_at(self.p) {
                return self.finish_link(start, true, false, false, None);
            }
        }
        let mut dashed = false;
        while let Some(shaft @ (b'-' | b'~')) = self.peek() {
            dashed |= shaft == b'~';
            self.p += 1;
        }
        if self.peek() == Some(b'>') {
            self.p += 1;
            return self.finish_link(start, left, true, dashed, None);
        }
        if self.target_starts_at(self.p) {
            return self.finish_link(start, left, false, dashed, None);
        }

        self.skip_spaces();
        let quoted = match self.peek() {
            Some(b'"') => Some(self.quoted()?),
            _ => None,
        };
        let from = self.p;
        let mut i = from;
        loop {
            let c = match self.byte(i) {
                None | Some(b'\n') => {
                    return problem(
                        Span { start, end: i },
                        "this arrow never reaches a node",
                        "finish it with > as in {a}-label>{b}, or - as in {a}<label-{b}",
                    );
                }
                Some(c) => c,
            };
            if c == b'>' || (matches!(c, b'-' | b'~') && self.target_starts_at(i + 1)) {
                let mut end = i;
                while end > from && matches!(self.byte(end - 1), Some(b'-' | b'~')) {
                    end -= 1;
                }
                dashed |= self.src[end..=i].contains('~');
                self.p = i + 1;
                let label = match quoted {
                    Some(_) if !self.src[from..end].trim().is_empty() => {
                        return problem(Span { start: from, end }, "unexpected text after the quoted label", "");
                    }
                    Some(label) => label,
                    None => self.text_between(from, end)?,
                };
                return self.finish_link(start, left, c == b'>', dashed, Some(label));
            }
            if c == b'$' && self.byte(i + 1) == Some(b'{') {
                i = self.find(b'}', i).unwrap_or(i);
            } else if matches!(c, b'[' | b']' | b'{' | b'}') {
                let c = char::from(c);
                return problem(
                    Span { start, end: i + 1 },
                    format!("found '{c}' before the arrow was finished"),
                    format!("finish the arrow with > or -, or quote the label if it contains brackets: -\"a {c} b\">"),
                );
            }
            i += 1;
        }
    }

    fn finish_link(
        &mut self,
        start: usize,
        left: bool,
        right: bool,
        dashed: bool,
        label: Option<Text>,
    ) -> Parsed<Link> {
        Ok(Link {
            start,
            left,
            right,
            dashed,
            label: label.filter(|l| !l.parts.is_empty()),
            looks: self.optional_looks()?,
        })
    }

    /// `[ ... ]`, split into sections at each `|`. A section is raw text, or a
    /// `"quoted string"` when it needs to hold brackets or bars of its own.
    /// There is always at least one section.
    fn bracket_text(&mut self) -> Parsed<Vec<Text>> {
        let start = self.p;
        let mut sections = Vec::new();
        let mut from = start + 1;
        let mut quote = None;
        let mut depth = 1;
        let mut i = from;
        while let Some(c) = self.byte(i) {
            match c {
                b'"' if self.src[from..i].trim().is_empty() => {
                    if let Some(end) = self.quoted_section_end(i) {
                        quote = Some(i);
                        i = end;
                        continue;
                    }
                }
                b'\\' => i += 1,
                b'[' => depth += 1,
                b']' => depth -= 1,
                _ => {}
            }
            if depth == 0 || (c == b'|' && depth == 1) {
                sections.push(match quote.take() {
                    Some(at) => {
                        self.p = at;
                        self.quoted()?
                    }
                    None => self.text_between(from, i)?,
                });
                from = i + 1;
            }
            if depth == 0 {
                self.p = i + 1;
                return Ok(sections);
            }
            i += 1;
        }
        problem(Span { start, end: start + 1 }, "this '[' is never closed", "write \\[ for a literal bracket")
    }

    /// Where a quoted string ends, if it is all there is up to the next `|` or `]`.
    fn quoted_section_end(&self, start: usize) -> Option<usize> {
        let end = self.closing_quote(start)? + 1;
        self.src[end..].trim_start().starts_with(['|', ']']).then_some(end)
    }

    fn closing_quote(&self, start: usize) -> Option<usize> {
        let mut i = start + 1;
        while let Some(c) = self.byte(i) {
            match c {
                b'\\' => i += 1,
                b'"' => return Some(i),
                _ => {}
            }
            i += 1;
        }
        None
    }

    fn quoted(&mut self) -> Parsed<Text> {
        let start = self.p;
        let Some(end) = self.closing_quote(start) else {
            return problem(Span { start, end: start + 1 }, "this string is never closed", "");
        };
        self.p = end + 1;
        self.text_parts(start + 1, end)
    }

    /// Raw text: outer whitespace and per-line indentation are layout of the source, not content.
    fn text_between(&self, start: usize, end: usize) -> Parsed<Text> {
        let raw = &self.src[start..end];
        let start = start + (raw.len() - raw.trim_start().len());
        let mut text = self.text_parts(start, start + raw.trim().len())?;
        for part in &mut text.parts {
            if let Part::Literal(literal) = part {
                *literal = unindent(literal);
            }
        }
        Ok(text)
    }

    fn text_parts(&self, start: usize, end: usize) -> Parsed<Text> {
        let mut parts = Vec::new();
        let mut literal = String::new();
        let mut i = start;
        while let Some(c) = self.src[i..end].chars().next() {
            let rest = &self.src[i + c.len_utf8()..end];
            i += c.len_utf8();
            if let ('\\', Some(next)) = (c, rest.chars().next()) {
                i += next.len_utf8();
                match next {
                    'n' => literal.push('\n'),
                    '\\' | '"' | '[' | ']' | '{' | '}' | '$' | '|' => literal.push(next),
                    _ => literal.extend(['\\', next]),
                }
            } else if c == '$' && rest.starts_with('{') {
                let close = rest.find('}');
                let name = close.map_or("", |close| rest[1..close].trim());
                if !name.split('.').enumerate().all(|(n, word)| is_ident(word) || (n > 0 && is_number(word))) {
                    return problem(
                        Span { start: i - 1, end: i + 1 },
                        "${...} must hold the name of some text, or of a step",
                        "write \\${ for literal text",
                    );
                }
                if !literal.is_empty() {
                    parts.push(Part::Literal(std::mem::take(&mut literal)));
                }
                let end = i + close.unwrap_or(0) + 1;
                parts.push(Part::Var { name: name.to_string(), span: Span { start: i - 1, end } });
                i = end;
            } else {
                literal.push(c);
            }
        }
        if !literal.is_empty() {
            parts.push(Part::Literal(literal));
        }
        Ok(Text { span: Span { start, end }, parts })
    }

    fn optional_looks(&mut self) -> Parsed<Vec<Word>> {
        let before = self.p;
        self.skip_spaces();
        if self.peek() == Some(b'(') {
            return self.looks();
        }
        self.p = before;
        Ok(Vec::new())
    }

    fn looks(&mut self) -> Parsed<Vec<Word>> {
        let start = self.p;
        let Some(close) = self.find(b')', start) else {
            return problem(Span { start, end: start + 1 }, "this '(' is never closed", "");
        };
        let mut words = Vec::new();
        let mut i = start + 1;
        loop {
            let rest = &self.src[i..close];
            let word = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
            if word.is_empty() {
                break;
            }
            i += rest.len() - word.len();
            let is_web = word.starts_with("http:") || word.starts_with("https:");
            let length = word.find(|c: char| c.is_whitespace() || (c == ',' && !is_web)).unwrap_or(word.len());
            let value = &word[..length];
            let span = Span { start: i, end: i + length };
            if !is_web && !value.starts_with("mailto:") && value.contains([':', ';', '=', '(', '{', '[']) {
                return problem(
                    span,
                    format!("looks are plain words, not '{value}'"),
                    "for example (red dashed) or (pill blue 220x90)",
                );
            }
            words.push(Word { value: value.to_string(), span });
            i += length;
        }
        self.p = close + 1;
        Ok(words)
    }

    /// A node, possibly after spaces: `{`, `[`, `type[`, `row {` or `step("`.
    fn node_starts_at(&self, i: usize) -> bool {
        let i = self.after_gap(i);
        match self.byte(i) {
            Some(b'{' | b'[') => true,
            _ => self.ident_end(i).is_some_and(|end| match self.byte(end) {
                Some(b'[') => true,
                _ if self.call_starts_at(self.after_gap(end)) => true,
                _ if CONTAINERS.contains(&&self.src[i..end]) => {
                    matches!(self.byte(self.after_gap(end)), Some(b'{' | b'('))
                }
                _ => false,
            }),
        }
    }

    /// What may follow an arrow: optional `(looks)`, then a node.
    fn target_starts_at(&self, i: usize) -> bool {
        let i = self.after_gap(i);
        if self.byte(i) != Some(b'(') {
            return self.node_starts_at(i);
        }
        match self.src[i + 1..].find(['(', ')', '\n']) {
            Some(length) if self.byte(i + 1 + length) == Some(b')') => self.node_starts_at(i + length + 2),
            _ => false,
        }
    }

    fn ident(&mut self) -> Option<String> {
        let end = self.ident_end(self.p)?;
        let name = self.src[self.p..end].to_string();
        self.p = end;
        Some(name)
    }

    fn ident_end(&self, start: usize) -> Option<usize> {
        let bytes = self.src.as_bytes().get(start..)?;
        let length = bytes.iter().take_while(|b| b.is_ascii_alphanumeric() || **b == b'_').count();
        (length > 0 && !bytes[0].is_ascii_digit()).then_some(start + length)
    }

    fn after_gap(&self, mut i: usize) -> usize {
        while let Some(b' ' | b'\t') = self.byte(i) {
            i += 1;
        }
        i
    }

    fn skip_spaces(&mut self) {
        while let Some(b' ' | b'\t' | b'\r') = self.peek() {
            self.p += 1;
        }
    }

    fn skip_blank(&mut self) {
        loop {
            let rest = &self.src[self.p..];
            let text = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
            self.p += rest.len() - text.len();
            if !text.starts_with("//") {
                return;
            }
            self.p = self.find(b'\n', self.p).unwrap_or(self.src.len());
        }
    }

    fn peek(&self) -> Option<u8> {
        self.byte(self.p)
    }

    fn byte(&self, i: usize) -> Option<u8> {
        self.src.as_bytes().get(i).copied()
    }

    fn find(&self, byte: u8, from: usize) -> Option<usize> {
        self.src.as_bytes()[from..].iter().position(|b| *b == byte).map(|i| from + i)
    }

    fn char_here(&self) -> char {
        self.src[self.p..].chars().next().unwrap_or(' ')
    }

    fn here(&self) -> Span {
        Span { start: self.p, end: self.p + self.char_here().len_utf8() }
    }

    fn since(&self, start: usize) -> Span {
        Span { start, end: self.p }
    }
}

fn is_ident(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_number(word: &str) -> bool {
    !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit())
}

fn unindent(text: &str) -> String {
    let mut lines = text.split('\n');
    let mut out = lines.next().unwrap_or("").to_string();
    for line in lines {
        out.truncate(out.trim_end_matches([' ', '\t', '\r']).len());
        out.push('\n');
        out.push_str(line.trim_start_matches([' ', '\t']));
    }
    out
}
