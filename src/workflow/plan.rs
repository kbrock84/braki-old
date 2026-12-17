//! Turns a diagram into steps that can run, and finds what would go wrong before anything does.

use std::collections::{HashMap, HashSet};

use crate::diagnostics::{Reporter, Source};
use crate::parse::STEPS;
use crate::resolve::{Diagram, Node, Piece};

/// How often a step may run, unless it says otherwise.
const TIMES: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agent {
    Claude,
    Gpt,
    Grok,
}

impl Agent {
    pub const ALL: [Agent; 3] = [Agent::Claude, Agent::Gpt, Agent::Grok];

    pub fn name(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Gpt => "gpt",
            Agent::Grok => "grok",
        }
    }

    /// The program that runs it.
    pub fn program(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Gpt => "codex",
            Agent::Grok => "grok",
        }
    }
}

#[derive(Debug)]
pub struct Plan {
    pub title: String,
    /// Numbered like the diagram's nodes, as in `data-step`, followed by inputs that aren't drawn.
    pub steps: Vec<Step>,
    pub arrows: Vec<Arrow>,
}

#[derive(Debug)]
pub struct Step {
    /// What text uses to refer to its result. Steps without a name have an id that can't be typed.
    pub name: String,
    pub label: String,
    pub action: Action,
    pub times: usize,
    /// What it can decide, from the arrows that leave it: `{step:answer}`.
    pub answers: Vec<String>,
    /// Whether an arrow without an answer leaves it too, for everything else.
    pub otherwise: bool,
}

#[derive(Debug)]
pub enum Action {
    /// Only part of the drawing.
    Pass,
    Input {
        default: Option<String>,
    },
    Ask {
        details: Vec<Piece>,
    },
    /// A program and its arguments.
    Run {
        command: Vec<Vec<Piece>>,
    },
    Prompt {
        agent: Agent,
        prompt: Vec<Piece>,
        can_edit: bool,
        model: Option<String>,
    },
}

#[derive(Debug)]
pub struct Arrow {
    pub from: usize,
    pub to: usize,
    pub answer: String,
    /// Which of the diagram's arrows it is, as in `data-edge`.
    pub edge: usize,
}

impl Plan {
    /// Every step that can run after this one, which includes itself only if arrows lead back to it.
    pub fn after(&self, step: usize) -> HashSet<usize> {
        let mut found = HashSet::new();
        let mut next = vec![step];
        while let Some(at) = next.pop() {
            for arrow in self.arrows.iter().filter(|a| a.from == at) {
                if found.insert(arrow.to) {
                    next.push(arrow.to);
                }
            }
        }
        found
    }

    /// Where a run begins: at steps that nothing else leads to. In a circle that nothing leads into, that is the step
    /// whose arrow was written first. Steps that no arrow touches stay out of it, unless there are no arrows at all.
    pub fn starts(&self) -> Vec<usize> {
        if self.arrows.is_empty() {
            let is_input = |i: &usize| matches!(self.steps[*i].action, Action::Input { .. });
            return (0..self.steps.len()).filter(|i| !is_input(i)).collect();
        }
        let after: Vec<HashSet<usize>> = (0..self.steps.len()).map(|i| self.after(i)).collect();
        let mut starts: Vec<usize> = Vec::new();
        for i in self.arrows.iter().map(|a| a.from) {
            let leads_back = |j: usize| j == i || after[i].contains(&j) || !after[j].contains(&i);
            let covered = starts.iter().any(|start| *start == i || after[*start].contains(&i));
            if !covered && (0..after.len()).all(leads_back) {
                starts.push(i);
            }
        }
        starts.sort_unstable();
        starts
    }

    /// The steps that a run can get to, in the order they were written.
    pub fn used(&self) -> Vec<usize> {
        let starts = self.starts();
        let mut used: HashSet<usize> = starts.iter().flat_map(|i| self.after(*i)).collect();
        used.extend(starts);
        (0..self.steps.len()).filter(|i| used.contains(i)).collect()
    }

    /// The inputs that a run needs, whether they are in the drawing or only in some text. Scripts can read all of them.
    pub fn inputs(&self) -> Vec<usize> {
        let used = self.used();
        let wanted: HashSet<&str> = used.iter().flat_map(|i| self.steps[*i].action.mentions()).collect();
        let is_input = |i: &usize| matches!(self.steps[*i].action, Action::Input { .. });
        let has_scripts = used.iter().any(|i| matches!(self.steps[*i].action, Action::Run { .. }));
        let needed = |i: &usize| has_scripts || used.contains(i) || wanted.contains(self.steps[*i].name.as_str());
        (0..self.steps.len()).filter(is_input).filter(needed).collect()
    }

    pub fn can_edit(&self) -> bool {
        self.used().iter().any(|i| matches!(self.steps[*i].action, Action::Prompt { can_edit: true, .. }))
    }
}

impl Action {
    /// The names of the steps whose results this uses.
    pub fn mentions(&self) -> Vec<&str> {
        let pieces: Vec<&Piece> = match self {
            Action::Pass | Action::Input { .. } => Vec::new(),
            Action::Ask { details: text } | Action::Prompt { prompt: text, .. } => text.iter().collect(),
            Action::Run { command } => command.iter().flatten().collect(),
        };
        let names = pieces.into_iter().filter_map(|piece| match piece {
            Piece::Result(name) => name.split('.').next(),
            Piece::Text(_) => None,
        });
        names.collect()
    }
}

/// `prompt` goes to the given agent. Reports everything that stands in the way of running the diagram.
pub fn plan(diagram: &Diagram, source: &Source, reporter: &mut Reporter, default: Agent) -> Plan {
    let nodes: Vec<&Node> = diagram.nodes.iter().chain(&diagram.inputs).collect();
    let number: HashMap<&str, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let mut plan = Plan { title: diagram.title.clone(), steps: Vec::new(), arrows: Vec::new() };
    let names: HashSet<&str> = nodes.iter().filter(|n| n.step.is_some()).filter_map(|n| n.name.as_deref()).collect();

    for node in &nodes {
        let action = action(node, default).unwrap_or_else(|(message, hint)| {
            reporter.error(source, node.span, message, Some(hint));
            Action::Pass
        });
        if node.step.is_none() && names.contains(node.label.trim()) {
            let label = node.label.trim();
            let message = format!("this is only a box that says '{label}', so it would do nothing");
            reporter.error(source, node.span, message, Some(format!("{{{label}}} is the step")));
        } else if node.step.is_none() && STEPS.contains(&node.kind.as_str()) {
            let hint = format!("to run it, write {}(\"...\")", node.kind);
            reporter.warn(source, node.span, "this only draws a box, so it would do nothing", Some(hint));
        }
        let times = node.step.as_ref().and_then(|step| step.times).unwrap_or(TIMES);
        let label = node.label.split_whitespace().collect::<Vec<_>>().join(" ");
        let (name, answers) = (node.id.clone(), Vec::new());
        plan.steps.push(Step { name, label, action, times, answers, otherwise: false });
    }

    if diagram.layout == "sequence" {
        let hint = Some("leave out 'sequence' to make it a flow".to_string());
        reporter.error(source, nodes[0].span, "a sequence shows messages, so it can't be run", hint);
        return plan;
    }
    for (number_of_edge, edge) in diagram.edges.iter().enumerate().filter(|(_, e)| e.arrow_end) {
        let (from, to) = (number.get(edge.from.as_str()), number.get(edge.to.as_str()));
        let (Some(from), Some(to)) = (from, to) else {
            let span = nodes[*from.or(to).unwrap_or(&0)].span;
            let hint = Some("point it at a step in the group instead".to_string());
            reporter.error(source, span, "an arrow to or from a whole group can't be followed", hint);
            continue;
        };
        if edge.arrow_start {
            let hint = Some("use one arrow for each way".to_string());
            reporter.error(source, nodes[*from].span, "an arrow that points both ways can't be followed", hint);
            continue;
        }
        let answer = edge.outcome.split_whitespace().collect::<Vec<_>>().join(" ");
        let step = &mut plan.steps[*from];
        if answer.is_empty() {
            step.otherwise = true;
        } else if !step.answers.iter().any(|known| same(known, &answer)) {
            step.answers.push(answer.clone());
        }
        plan.arrows.push(Arrow { from: *from, to: *to, answer, edge: number_of_edge });
    }

    for (i, (node, step)) in nodes.iter().zip(&plan.steps).enumerate() {
        if !step.answers.is_empty() && matches!(step.action, Action::Pass | Action::Input { .. }) {
            let hint = "make it a step: ask(\"...\") for a person, or prompt(\"...\") for an agent";
            reporter.error(source, node.span, "nothing decides this", Some(hint.to_string()));
        }
        let labels = || diagram.edges.iter().filter(|e| e.arrow_end && e.from == node.id && e.outcome.is_empty());
        let labelled: Vec<_> = labels().filter(|e| !e.label.is_empty()).collect();
        if step.answers.is_empty() && labelled.len() > 1 && node.step.is_some() {
            let label = labelled[0].label.replace('\n', " ");
            let hint = format!("labels don't decide anything; to choose one, write {{{}:{label}}}", step.name);
            reporter.warn(source, node.span, "all of the arrows from here will be followed", Some(hint));
        }
        for name in step.action.mentions() {
            let mentioned = number[name];
            let is_input = matches!(plan.steps[mentioned].action, Action::Input { .. });
            if !is_input && !plan.after(mentioned).contains(&i) {
                let hint = "arrows have to lead from there to here".to_string();
                reporter.error(
                    source,
                    node.span,
                    format!("this uses ${{{name}}}, which never runs before it"),
                    Some(hint),
                );
            }
        }
    }

    let acts = |i: &usize| !matches!(plan.steps[*i].action, Action::Pass | Action::Input { .. });
    if reporter.failed() {
        return plan;
    }
    if !(0..nodes.len()).any(|i| acts(&i)) {
        let span = nodes.first().map_or(crate::diagnostics::Span { start: 0, end: 1 }, |n| n.span);
        let hint = format!("steps look like test = run(\"Test it\", \"cargo test\"); there are: {}", STEPS.join(", "));
        reporter.error(source, span, "there is nothing to run here", Some(hint));
    } else if plan.arrows.is_empty() && plan.starts().len() > 1 {
        let hint = Some("say what goes first: {a} > {b}".to_string());
        reporter.error(source, nodes[plan.starts()[1]].span, "nothing says when to run this", hint);
    } else {
        let used = plan.used();
        for i in (0..nodes.len()).filter(|i| acts(i) && !used.contains(i)) {
            let touched = plan.arrows.iter().any(|a| a.from == i || a.to == i);
            // Otherwise there already is a warning that nothing is connected to it.
            if touched || nodes[i].group.is_some() {
                reporter.warn(source, nodes[i].span, "no arrow leads here from the start, so this never runs", None);
            }
        }
    }
    plan
}

pub fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

fn action(node: &Node, default: Agent) -> Result<Action, (String, String)> {
    let Some(step) = &node.step else { return Ok(Action::Pass) };
    let text = &step.text;
    let blank = text.iter().all(|piece| matches!(piece, Piece::Text(text) if text.trim().is_empty()));
    let agent = match node.kind.as_str() {
        "input" => {
            let default = text.iter().map(|piece| match piece {
                Piece::Text(text) => Ok(text.as_str()),
                Piece::Result(_) => {
                    Err(("an input is asked for before anything runs".to_string(), "give it plain text".to_string()))
                }
            });
            let default = default.collect::<Result<String, _>>()?;
            return Ok(Action::Input { default: step.has_text.then_some(default) });
        }
        "ask" => return Ok(Action::Ask { details: if step.has_text { text.clone() } else { Vec::new() } }),
        "run" => return Ok(Action::Run { command: command(text)? }),
        "claude" => Agent::Claude,
        "gpt" => Agent::Gpt,
        "grok" => Agent::Grok,
        _ => default,
    };
    if blank {
        return Err(("this has nothing to do".to_string(), format!("{}(\"Label\", \"what to do\")", node.kind)));
    }
    Ok(Action::Prompt { agent, prompt: text.clone(), can_edit: step.can_edit, model: step.model.clone() })
}

/// Reads a command the way it is read in a diagram, to find out whether two are the same.
pub fn read_command(text: &str) -> Option<Vec<Vec<Piece>>> {
    let mut pieces = Vec::new();
    let mut rest = text;
    while let Some((before, from)) = rest.split_once("${") {
        let (name, after) = from.split_once('}')?;
        pieces.extend([Piece::Text(before.to_string()), Piece::Result(name.trim().to_string())]);
        rest = after;
    }
    pieces.push(Piece::Text(rest.to_string()));
    command(&pieces).ok()
}

/// Splits a command into a program and its arguments, the way a shell would, but without anything else that a shell
/// does. What a step returned always stays within one argument.
fn command(text: &[Piece]) -> Result<Vec<Vec<Piece>>, (String, String)> {
    let mut arguments: Vec<Vec<Piece>> = Vec::new();
    let mut current: Option<Vec<Piece>> = None;
    let mut quote: Option<char> = None;
    let mut quoted = false;
    let mut words = Vec::new(); // those without quotes, where a shell's own signs would be
    let mut end = |current: &mut Option<Vec<Piece>>, quoted: &mut bool| {
        if let Some(argument) = current.take() {
            if let ([Piece::Text(word)], false) = (argument.as_slice(), *quoted) {
                words.push(word.clone());
            }
            arguments.push(argument);
        }
        *quoted = false;
    };
    for piece in text {
        let Piece::Text(text) = piece else {
            current.get_or_insert_default().push(piece.clone());
            continue;
        };
        for c in text.chars() {
            match quote {
                Some(open) if c == open => quote = None,
                None if c == '"' || c == '\'' => {
                    quote = Some(c);
                    quoted = true;
                    current.get_or_insert_default();
                }
                None if c.is_whitespace() => end(&mut current, &mut quoted),
                _ => match current.get_or_insert_default() {
                    argument if matches!(argument.last(), Some(Piece::Text(_))) => {
                        if let Some(Piece::Text(text)) = argument.last_mut() {
                            text.push(c);
                        }
                    }
                    argument => argument.push(Piece::Text(c.to_string())),
                },
            }
        }
    }
    end(&mut current, &mut quoted);

    if quote.is_some() {
        return Err((
            "this command has a quote that is never closed".into(),
            "run(\"Label\", \"git commit -m 'done'\")".into(),
        ));
    }
    match arguments.first().map(Vec::as_slice) {
        Some([Piece::Text(program)]) if !program.trim().is_empty() => {}
        None | Some([]) => {
            return Err(("this has no command to run".into(), "run(\"Test it\", \"cargo test\")".into()));
        }
        _ => {
            let hint = "write the program's name; what another step returned can only be an argument";
            return Err(("a step can't choose which program runs".into(), hint.into()));
        }
    }
    let sign = |w: &&String| {
        ["|", "||", "&", "&&", ";", "<", ">", ">>", "2>", "2>&1"].contains(&w.as_str()) || w.ends_with(';')
    };
    if let Some(sign) = words.iter().find(sign) {
        let message = format!("'{sign}' needs a shell, and commands don't run in one");
        return Err((message, "put it in a script and run that, or use one step for each command".into()));
    }
    if let Some(program) = runs_text_as_code(&arguments) {
        let hint = "name a script file, and give it the result as an argument after that";
        return Err((format!("{program} would run what another step returned as code"), hint.into()));
    }
    Ok(arguments)
}

/// Whether PowerShell gets a script file. Only then are the arguments after it nothing but arguments.
fn runs_a_file(arguments: &[Vec<Piece>]) -> bool {
    let mut words = arguments.iter().map(|argument| match argument.as_slice() {
        [Piece::Text(word)] => word.to_lowercase(),
        _ => String::new(),
    });
    while let Some(word) = words.next() {
        match word.as_str() {
            "-file" => return words.next().is_some_and(|file| !file.is_empty()),
            "-noprofile" | "-noninteractive" | "-nologo" => {}
            "-executionpolicy" => drop(words.next()),
            _ => return false,
        }
    }
    false
}

/// Finds a result in the code for `bash -c`, `python -c` and the like, where anything it says would be carried out.
fn runs_text_as_code(arguments: &[Vec<Piece>]) -> Option<String> {
    let is_result = |argument: &Vec<Piece>| argument.iter().any(|piece| matches!(piece, Piece::Result(_)));
    for (i, argument) in arguments.iter().enumerate() {
        let [Piece::Text(program)] = argument.as_slice() else { continue };
        let name = program.rsplit(['/', '\\']).next().unwrap_or(program).to_lowercase();
        let name = name.strip_suffix(".exe").unwrap_or(&name);
        let rest = &arguments[i + 1..];
        let power = ["powershell", "pwsh"].contains(&name);
        let joins_everything = ["cmd", "ssh", "eval"].contains(&name) || power && !runs_a_file(rest);
        let interpreter = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        let takes_code = [
            "sh", "bash", "zsh", "dash", "ksh", "fish", "node", "deno", "bun", "python", "py", "perl", "ruby", "php",
            "lua",
        ];
        let is_code = |argument: &Vec<Piece>| match argument.first() {
            Some(Piece::Text(flag)) => {
                let long = ["--eval", "--print", "--command", "--run"].iter().any(|long| flag.starts_with(long));
                // Short ones can be joined, as in -lc.
                long || (!flag.starts_with("--")
                    && flag.strip_prefix('-').is_some_and(|short| short.contains(['c', 'e', 'p', 'r', 'E'])))
                    || flag == "eval"
            }
            _ => false,
        };
        let after_flag =
            || (0..rest.len()).any(|j| is_result(&rest[j]) && (is_code(&rest[j]) || j > 0 && is_code(&rest[j - 1])));
        // The first argument that isn't an option is the script itself.
        let is_flag = |a: &&Vec<Piece>| matches!(a.first(), Some(Piece::Text(text)) if text.starts_with('-'));
        let chooses_script = || rest.iter().find(|a| !is_flag(a)).is_some_and(is_result);
        let runs_code = takes_code.contains(&interpreter) && (after_flag() || chooses_script());
        if (joins_everything && rest.iter().any(is_result)) || runs_code {
            return Some(name.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(text: &str) -> Result<Vec<String>, String> {
        // `@` stands for what another step returned.
        let mut pieces = Vec::new();
        for (i, part) in text.split('@').enumerate() {
            if i > 0 {
                pieces.push(Piece::Result("x".to_string()));
            }
            pieces.push(Piece::Text(part.to_string()));
        }
        let shown = |argument: Vec<Piece>| {
            let shown = argument.into_iter().map(|piece| match piece {
                Piece::Text(text) => text,
                Piece::Result(_) => "@".to_string(),
            });
            shown.collect::<String>()
        };
        command(&pieces).map(|c| c.into_iter().map(shown).collect()).map_err(|(message, _)| message)
    }

    #[test]
    fn splits_commands() {
        for (text, expected) in [
            ("cargo test", vec!["cargo", "test"]),
            ("  git  commit -m 'all done' ", vec!["git", "commit", "-m", "all done"]),
            (r#"echo "" a"b c"d"#, vec!["echo", "", "ab cd"]),
            (r"C:\tools\x.exe .\a", vec![r"C:\tools\x.exe", r".\a"]),
            ("node fix.js @", vec!["node", "fix.js", "@"]),
            ("git commit -m 'Fix: @'", vec!["git", "commit", "-m", "Fix: @"]),
            ("grep '|' 'a > b'", vec!["grep", "|", "a > b"]),
            ("bash ./deploy.sh @", vec!["bash", "./deploy.sh", "@"]),
            ("pwsh -NoProfile -File x.ps1 @", vec!["pwsh", "-NoProfile", "-File", "x.ps1", "@"]),
            ("bash -c 'echo $1' x @", vec!["bash", "-c", "echo $1", "x", "@"]),
        ] {
            assert_eq!(split(text).unwrap(), expected, "{text}");
        }
    }

    #[test]
    fn refuses_to_run_results_as_code() {
        for text in [
            "@",
            "@ test",
            "./@",
            "bash -c @",
            "bash -c 'echo @'",
            "bash -lc @",
            "/bin/sh -c 'git log @'",
            "env X=1 bash -c 'echo @'",
            "python3 -c 'print(@)'",
            "python3.12 -c @",
            "node -e @",
            "node --eval=@",
            "node -p @",
            "node @",
            "bash ./@",
            "python3 -u scripts/@.py",
            "cmd /c echo @",
            r"C:\Windows\System32\cmd.exe /c x @",
            "powershell x.ps1 @",
            "pwsh -NoProfile x -File y.ps1 @",
            "pwsh -File @",
            "pwsh -Command @",
            "ssh host ls @",
            "perl -E @",
            "deno eval @",
            "cargo test | tee x",
            "a && b",
            "a; b",
            "echo 'never closed",
            "",
            "   ",
        ] {
            assert!(split(text).is_err(), "{text} gave {:?}", split(text));
        }
    }
}
