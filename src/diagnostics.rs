use std::fmt;

/// A byte range in a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug)]
pub struct Source {
    /// Shown in messages, and used to resolve relative `open()` paths.
    pub name: String,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    /// What to write instead.
    pub hint: Option<String>,
    pub file: String,
    pub line: usize,
    pub column: usize,
    /// The offending line with a caret underneath.
    pub frame: String,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let severity = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        write!(f, "{}:{}:{} {severity}: {}", self.file, self.line, self.column, self.message)?;
        for line in self.frame.lines() {
            write!(f, "\n  {line}")?;
        }
        match &self.hint {
            Some(hint) => write!(f, "\n  hint: {hint}"),
            None => Ok(()),
        }
    }
}

/// Collects problems so one run can report all of them.
#[derive(Default)]
pub struct Reporter {
    pub diagnostics: Vec<Diagnostic>,
}

impl Reporter {
    pub fn error(&mut self, source: &Source, span: Span, message: impl Into<String>, hint: Option<String>) {
        self.add(Severity::Error, source, span, message.into(), hint);
    }

    pub fn warn(&mut self, source: &Source, span: Span, message: impl Into<String>, hint: Option<String>) {
        self.add(Severity::Warning, source, span, message.into(), hint);
    }

    pub fn failed(&self) -> bool {
        self.diagnostics.iter().any(|d| d.severity == Severity::Error)
    }

    fn add(&mut self, severity: Severity, source: &Source, span: Span, message: String, hint: Option<String>) {
        let text = &source.text;
        let start = span.start.min(text.len());
        let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
        let line_end = text[start..].find('\n').map_or(text.len(), |i| start + i);
        let line = text[..line_start].matches('\n').count() + 1;
        let before = &text[line_start..start];
        let marked = text.get(start..span.end.clamp(start, line_end)).unwrap_or("");
        let gutter = format!("{line} | ");
        let pad: String = before.chars().map(|c| if c == '\t' { '\t' } else { ' ' }).collect();
        self.diagnostics.push(Diagnostic {
            severity,
            message,
            hint,
            file: source.name.clone(),
            line,
            column: before.chars().count() + 1,
            frame: format!(
                "{gutter}{}\n{}{pad}{}",
                text[line_start..line_end].trim_end_matches('\r'),
                " ".repeat(gutter.len()),
                "^".repeat(marked.trim_end_matches('\r').chars().count().max(1)),
            ),
        });
    }
}

/// The closest candidate to a misspelled word, if any is close enough to be worth suggesting.
pub fn closest<'a>(word: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let mut best = None;
    let mut best_distance = if word.chars().count() <= 3 { 2 } else { 3 };
    for candidate in candidates {
        let distance = edit_distance(&word.to_lowercase(), &candidate.to_lowercase());
        if distance < best_distance {
            best = Some(candidate);
            best_distance = distance;
        }
    }
    best
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut next = vec![i + 1];
        for (j, y) in b.iter().enumerate() {
            let replace = row[j] + usize::from(x != *y);
            next.push(replace.min(row[j + 1] + 1).min(next[j] + 1));
        }
        row = next;
    }
    row[b.len()]
}
