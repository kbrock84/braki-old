//! Decides what runs when. What running something means is up to a [`Worker`], and questions go to a [`Person`].

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::sync::mpsc;
use std::thread;
use std::time::Instant;

use serde_json::{Value, json};

use super::plan::{Action, Agent, Plan, same};
use crate::resolve::Piece;

/// Steps that run at the same time.
const TOGETHER: usize = 4;
/// The most that one result adds to a prompt or an argument. The whole of it stays in the run's folder.
const LONGEST: usize = 100_000;

pub struct Limits {
    /// A run stops before its next agent once it has used this many tokens.
    pub tokens: u64,
}

/// One thing to do, with everything filled in.
pub struct Job {
    pub step: usize,
    /// How often this step has run, counting this time.
    pub time: usize,
    pub name: String,
    pub task: Task,
    /// What it has to choose from, if arrows depend on it.
    pub answers: Vec<String>,
    /// Whether it may also choose none of them.
    pub otherwise: bool,
}

pub enum Task {
    /// The results so far are there for the program to read.
    Run {
        command: Vec<String>,
        results: BTreeMap<String, Value>,
    },
    Prompt {
        agent: Agent,
        prompt: String,
        can_edit: bool,
        model: Option<String>,
    },
}

/// What a step returned. Text can use the parts of it: `${step.out}`, `.err`, `.code`, `.answer`, or any field if the
/// result is JSON.
#[derive(Clone, Debug, Default)]
pub struct Done {
    pub result: String,
    /// What a command wrote to stderr.
    pub errors: String,
    /// What a command ended with.
    pub code: Option<i32>,
    /// `None` if it is none of the answers.
    pub answer: Option<String>,
    pub tokens: u64,
}

/// Does the work, several jobs at once.
pub trait Worker: Sync {
    fn work(&self, job: &Job) -> Result<Done, String>;
    /// Ends all work that is going on, because the run has failed.
    fn stop(&self);
}

/// A command that is about to run.
pub struct Request<'a> {
    pub name: &'a str,
    pub label: &'a str,
    /// As it is in the diagram.
    pub written: &'a [Vec<Piece>],
    /// With everything filled in.
    pub command: &'a [String],
}

pub trait Person {
    /// Whether a command may run.
    fn allow(&mut self, request: &Request) -> Result<bool, String>;
    /// Returns one of the answers.
    fn ask(&mut self, name: &str, question: &str, details: &str, answers: &[String]) -> Result<String, String>;
    fn see(&mut self, event: &Event);
}

pub enum Event<'a> {
    Started {
        step: usize,
        name: &'a str,
        label: &'a str,
        time: usize,
    },
    Finished {
        step: usize,
        name: &'a str,
        label: &'a str,
        time: usize,
        seconds: f64,
        done: &'a Done,
    },
    Failed {
        step: usize,
        name: &'a str,
        label: &'a str,
        message: &'a str,
    },
    /// The run goes on from here, along these arrows of the plan. Boxes and questions only have this one.
    Left {
        step: usize,
        name: &'a str,
        answer: Option<&'a str>,
        arrows: &'a [usize],
    },
}

impl Event<'_> {
    /// For other programs. Says only what is listed here, and nothing that an agent reports about itself.
    pub fn to_json(&self, plan: &Plan) -> Value {
        match self {
            Event::Started { name, label, time, .. } => {
                json!({ "event": "started", "step": name, "label": label, "time": time })
            }
            Event::Finished { name, label, time, seconds, done, .. } => json!({
                "event": "finished", "step": name, "label": label, "time": time, "seconds": seconds,
                "result": done.result, "errors": done.errors, "code": done.code, "answer": done.answer, "tokens": done.tokens,
            }),
            Event::Failed { name, label, message, .. } => {
                json!({ "event": "failed", "step": name, "label": label, "message": message })
            }
            Event::Left { name, answer, arrows, .. } => {
                let to: Vec<&str> = arrows.iter().map(|a| plan.steps[plan.arrows[*a].to].name.as_str()).collect();
                json!({ "event": "left", "step": name, "answer": answer, "to": to })
            }
        }
    }
}

struct State<'a> {
    plan: &'a Plan,
    /// What every input and step returned last.
    results: BTreeMap<String, Done>,
    /// Steps that an arrow has reached.
    waiting: Vec<usize>,
    running: HashSet<usize>,
    times: Vec<usize>,
    tokens: u64,
}

/// Runs a plan to its end. `inputs` has a value for each of its inputs.
pub fn run(
    plan: &Plan,
    inputs: BTreeMap<String, String>,
    limits: &Limits,
    worker: &dyn Worker,
    person: &mut dyn Person,
) -> Result<(), String> {
    let mut state = State {
        plan,
        results: inputs.into_iter().map(|(name, result)| (name, Done { result, ..Done::default() })).collect(),
        waiting: plan.starts(),
        running: HashSet::new(),
        times: vec![0; plan.steps.len()],
        tokens: 0,
    };
    thread::scope(|scope| {
        let (sender, receiver) = mpsc::channel::<(usize, f64, Result<Done, String>)>();
        loop {
            while let Some(i) = state.next() {
                let step = &plan.steps[i];
                let fail = |message: String, person: &mut dyn Person| {
                    person.see(&Event::Failed { step: i, name: &step.name, label: &step.label, message: &message });
                    worker.stop();
                    Err(format!("'{}' didn't work", step.label))
                };
                state.times[i] += 1;
                if state.times[i] > step.times {
                    let (times, more) = (step.times, step.times * 2);
                    let message = format!("it has already run {times} times; (up to {more}) would allow more");
                    return fail(message, person);
                }
                let task = match &step.action {
                    Action::Pass | Action::Input { .. } => {
                        state.leave(i, None, person);
                        continue;
                    }
                    Action::Ask { details } => {
                        match state.fill(details).and_then(|details| ask(&state, i, &details, person)) {
                            Ok(Some(answer)) => {
                                let (result, chosen) = (answer.clone(), Some(answer.clone()));
                                let done = Done { result, answer: chosen, ..Done::default() };
                                state.results.insert(step.name.clone(), done);
                                state.leave(i, Some(&answer), person);
                            }
                            // Somebody said no, and nothing in the diagram says what to do then.
                            Ok(None) => {
                                worker.stop();
                                return Err(format!("stopped at '{}'", step.label));
                            }
                            Err(message) => return fail(message, person),
                        }
                        continue;
                    }
                    Action::Run { command: written } => {
                        let command = match state.arguments(written) {
                            Ok(command) => command,
                            Err(message) => return fail(message, person),
                        };
                        let request = Request { name: &step.name, label: &step.label, written, command: &command };
                        match person.allow(&request) {
                            Ok(true) => {}
                            Ok(false) => {
                                worker.stop();
                                return Err(format!("stopped at '{}'", step.label));
                            }
                            Err(message) => return fail(message, person),
                        }
                        let results = state.results.iter().map(|(name, done)| (name.clone(), as_data(&done.result)));
                        Task::Run { command, results: results.collect() }
                    }
                    Action::Prompt { agent, prompt, can_edit, model } => {
                        if state.tokens >= limits.tokens {
                            let message = format!("the run has used {} tokens; --tokens allows more", state.tokens);
                            return fail(message, person);
                        }
                        let prompt = match state.fill(prompt) {
                            Ok(prompt) => prompt,
                            Err(message) => return fail(message, person),
                        };
                        Task::Prompt { agent: *agent, prompt, can_edit: *can_edit, model: model.clone() }
                    }
                };
                person.see(&Event::Started { step: i, name: &step.name, label: &step.label, time: state.times[i] });
                state.running.insert(i);
                let job = Job {
                    step: i,
                    time: state.times[i],
                    name: step.name.clone(),
                    task,
                    answers: step.answers.clone(),
                    // With a single answer, there has to be another way out.
                    otherwise: step.otherwise || step.answers.len() == 1,
                };
                let sender = sender.clone();
                scope.spawn(move || {
                    let start = Instant::now();
                    let done = worker.work(&job);
                    let _ = sender.send((job.step, start.elapsed().as_secs_f64(), done));
                });
            }
            if state.running.is_empty() {
                return Ok(());
            }
            let Ok((i, seconds, done)) = receiver.recv() else { return Ok(()) };
            let step = &plan.steps[i];
            state.running.remove(&i);
            match done {
                Ok(done) => {
                    let (name, label, time) = (&step.name, &step.label, state.times[i]);
                    person.see(&Event::Finished { step: i, name, label, time, seconds, done: &done });
                    state.tokens += done.tokens;
                    state.leave(i, done.answer.as_deref(), person);
                    state.results.insert(step.name.clone(), done);
                }
                Err(message) => {
                    person.see(&Event::Failed { step: i, name: &step.name, label: &step.label, message: &message });
                    worker.stop();
                    return Err(format!("'{}' didn't work", step.label));
                }
            }
        }
    })
}

/// Returns `None` if the answer is to go no further.
fn ask(state: &State, i: usize, details: &str, person: &mut dyn Person) -> Result<Option<String>, String> {
    let step = &state.plan.steps[i];
    let decides = !step.answers.is_empty();
    let mut answers = if decides { step.answers.clone() } else { vec!["yes".to_string(), "no".to_string()] };
    if step.answers.len() == 1 || (decides && step.otherwise) {
        let other = if step.answers.iter().any(|a| same(a, "no")) { "something else" } else { "no" };
        answers.push(other.to_string());
    }
    let answer = person.ask(&step.name, &step.label, details, &answers)?;
    let known = answers.iter().find(|known| same(known, &answer));
    let answer = known.ok_or_else(|| format!("'{answer}' is not one of: {}", answers.join(", ")))?.clone();
    Ok(if !decides && answer == "no" { None } else { Some(answer) })
}

impl State<'_> {
    /// A step that can start now: one that nothing still going on could lead to. That way, a step after several
    /// others waits for all that are coming, but not for a way that wasn't taken.
    fn next(&mut self) -> Option<usize> {
        if self.running.len() >= TOGETHER {
            return None;
        }
        let ready = |i: usize| {
            let active = self.running.iter().chain(&self.waiting);
            !self.running.contains(&i) && !active.filter(|t| **t != i).any(|t| self.plan.after(*t).contains(&i))
        };
        let found = self.waiting.iter().position(|i| ready(*i));
        // Steps that wait for each other, in a circle, go in the order they were reached.
        let found = found.or(if self.running.is_empty() && !self.waiting.is_empty() { Some(0) } else { None });
        found.map(|at| self.waiting.remove(at))
    }

    /// Follows the arrows that go with an answer, or those without one if there are none.
    fn leave(&mut self, i: usize, answer: Option<&str>, person: &mut dyn Person) {
        let to = |answer: &str| -> Vec<usize> {
            let arrows = self.plan.arrows.iter().enumerate();
            arrows.filter(|(_, a)| a.from == i && same(&a.answer, answer)).map(|(number, _)| number).collect()
        };
        let mut next = answer.map(to).unwrap_or_default();
        if next.is_empty() {
            next = to("");
        }
        person.see(&Event::Left { step: i, name: &self.plan.steps[i].name, answer, arrows: &next });
        for to in next.into_iter().map(|arrow| self.plan.arrows[arrow].to) {
            if !self.waiting.contains(&to) {
                self.waiting.push(to);
            }
        }
    }

    /// Finds `step` or `step.part`. A step that hasn't run yet has an empty result, as in the first round of a loop.
    fn value(&self, wanted: &str) -> Result<Cow<'_, str>, String> {
        let (name, path) = wanted.split_once('.').unwrap_or((wanted, ""));
        let Some(done) = self.results.get(name) else { return Ok(Cow::Borrowed("")) };
        let value: Cow<str> = match path {
            "" | "out" => Cow::Borrowed(&done.result),
            "err" => Cow::Borrowed(&done.errors),
            "answer" => Cow::Borrowed(done.answer.as_deref().unwrap_or("")),
            "code" if done.code.is_some() => done.code.map(|code| code.to_string()).unwrap_or_default().into(),
            _ => {
                let data: Value = serde_json::from_str(&done.result)
                    .map_err(|_| format!("${{{wanted}}} needs '{name}' to return JSON, and it didn't"))?;
                let pointer = format!("/{}", path.replace('.', "/"));
                match data.pointer(&pointer) {
                    Some(Value::String(text)) => text.clone().into(),
                    Some(Value::Null) => Cow::Borrowed(""),
                    Some(other) => other.to_string().into(),
                    None => return Err(format!("'{name}' returned no '{path}'{}", fields(&data))),
                }
            }
        };
        Ok(match value.char_indices().nth(LONGEST) {
            Some((end, _)) => Cow::Owned(value[..end].to_string()),
            None => value,
        })
    }

    fn fill(&self, text: &[Piece]) -> Result<String, String> {
        let filled = text.iter().map(|piece| match piece {
            Piece::Text(text) => Ok(Cow::Borrowed(text.as_str())),
            Piece::Result(name) => self.value(name),
        });
        filled.collect()
    }

    fn arguments(&self, command: &[Vec<Piece>]) -> Result<Vec<String>, String> {
        let argument = |pieces: &Vec<Piece>| {
            let filled = self.fill(pieces)?;
            match pieces.first() {
                // `git checkout ${branch}` must not turn into `git checkout --some-option`.
                Some(Piece::Result(name)) if filled.starts_with('-') => {
                    Err(format!("${{{name}}} starts with '-', so the program would take it for an option"))
                }
                _ if filled.contains('\0') => Err("a result has a character that can't be in an argument".to_string()),
                _ => Ok(filled),
            }
        };
        command.iter().map(argument).collect()
    }
}

/// Objects and lists as they are, and anything else as text: a ticket called 0123 isn't a number.
fn as_data(result: &str) -> Value {
    let data = serde_json::from_str(result).ok().filter(|data: &Value| data.is_object() || data.is_array());
    data.unwrap_or_else(|| Value::String(result.to_string()))
}

fn fields(data: &Value) -> String {
    match data {
        Value::Object(fields) => format!("; it has: {}", fields.keys().cloned().collect::<Vec<_>>().join(", ")),
        Value::Array(items) => format!("; it is a list of {}", items.len()),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;
    use crate::{Options, plan};

    /// Does what the instructions of each step say: `good; not yet` is one answer for each round, `slow` takes a
    /// while, and `fail` doesn't work.
    #[derive(Default)]
    struct Pretend {
        log: Mutex<Vec<String>>,
        stopped: Mutex<bool>,
    }

    impl Worker for Pretend {
        fn work(&self, job: &Job) -> Result<Done, String> {
            let text = match &job.task {
                Task::Prompt { prompt, .. } => prompt.clone(),
                Task::Run { command, .. } => command.join(" "),
            };
            if text.contains("slow") {
                thread::sleep(Duration::from_millis(60));
            }
            self.log.lock().unwrap().push(format!("{}: {text}", job.name));
            if text.contains("fail") {
                return Err("it broke".to_string());
            }
            let round = text.split("; ").nth(job.time - 1).unwrap_or(&text).to_string();
            let answer = job.answers.iter().find(|answer| same(answer, &round)).cloned();
            Ok(Done { result: round, answer, tokens: 100, ..Done::default() })
        }

        fn stop(&self) {
            *self.stopped.lock().unwrap() = true;
        }
    }

    struct Says<'a>(&'a str, Vec<String>);

    impl Person for Says<'_> {
        fn allow(&mut self, request: &Request) -> Result<bool, String> {
            self.1.push(request.command.join(" "));
            Ok(self.0 != "never")
        }

        fn ask(&mut self, _: &str, question: &str, details: &str, answers: &[String]) -> Result<String, String> {
            self.1.push(format!("{question} {details} {}", answers.join("/")));
            Ok(self.0.to_string())
        }

        fn see(&mut self, event: &Event) {
            if let Event::Failed { message, .. } = event {
                self.1.push(message.to_string());
            }
        }
    }

    fn read(source: &str) -> Result<Plan, String> {
        let planned = plan(source, &Options::default(), Agent::Claude);
        let said: Vec<String> = planned.diagnostics.iter().map(|d| d.message.clone()).collect();
        planned.plan.ok_or_else(|| said.join("\n"))
    }

    /// Returns how it ended, what ran, and what the person saw.
    fn go(source: &str, says: &str, tokens: u64) -> (Result<(), String>, Vec<String>, Vec<String>) {
        let plan = read(source).unwrap_or_else(|e| panic!("{e}\n{source}"));
        let (worker, mut person) = (Pretend::default(), Says(says, Vec::new()));
        let inputs = plan.inputs().into_iter().map(|i| (plan.steps[i].name.clone(), "T-1".to_string())).collect();
        let result = run(&plan, inputs, &Limits { tokens }, &worker, &mut person);
        assert_eq!(*worker.stopped.lock().unwrap(), result.is_err(), "{source}");
        (result, worker.log.into_inner().unwrap(), person.1)
    }

    fn ran(source: &str) -> Vec<String> {
        let (result, log, _) = go(source, "yes", 1_000_000);
        result.unwrap_or_else(|e| panic!("{e}\n{source}"));
        log
    }

    #[test]
    fn steps_run_in_order_and_hand_on_results() {
        let source = "
            ticket = input(\"Which?\")
            a = claude(\"A\", \"look at ${ticket}\")
            b = gpt(\"B\", \"then ${a}!\")
            {a} > [only a box] > {b}";
        assert_eq!(ran(source), ["a: look at T-1", "b: then look at T-1!"]);
    }

    #[test]
    fn a_step_waits_for_everything_that_is_coming() {
        let log = ran("
            a = prompt(\"a\")
            b = prompt(\"b slow\")
            c = prompt(\"c\")
            d = prompt(\"d: ${b} and ${c}\")
            {a} > {b}, {c} > {d}");
        assert_eq!((log.len(), log[3].as_str()), (4, "d: d: b slow and c"));
        // But not for a way that wasn't taken.
        let log = ran("
            a = prompt(\"a\", \"left\")
            b = prompt(\"b\")
            c = prompt(\"c\")
            d = prompt(\"d\")
            {a:left} > {b} > {d}
            {a:right} > {c} > {d}");
        assert_eq!(log, ["a: left", "b: b", "d: d"]);
    }

    #[test]
    fn decisions_loop_until_they_change() {
        let source = |words: &str| {
            format!(
                "
                fix    = prompt(\"fix\", \"fix. last time: ${{review}}\")({words})
                review = prompt(\"review\", \"Not Yet; not yet; good\")({words})
                {{fix}} > {{review}}
                {{review:not yet}} > {{fix}}
                {{review:good}} > run(\"ship\", \"ship it\")"
            )
        };
        let log = ran(&source("up to 3"));
        assert_eq!(log.iter().filter(|line| line.starts_with("fix")).count(), 3);
        assert_eq!((log[0].as_str(), log[2].as_str()), ("fix: fix. last time: ", "fix: fix. last time: Not Yet"));
        assert!(log[6].ends_with("ship it"), "{log:?}");
        let (result, log, saw) = go(&source("up to 2"), "yes", 1_000_000);
        assert!(result.is_err() && log.len() == 4 && saw[0].contains("already run 2 times"), "{saw:?}");
    }

    #[test]
    fn an_arrow_without_an_answer_is_for_everything_else() {
        let source = |answer: &str| {
            format!("a = prompt(\"a\", \"{answer}\")\n{{a:bad}} > prompt(\"fix\")\n{{a}} > prompt(\"go on\")")
        };
        assert!(ran(&source("bad"))[1].ends_with("fix"));
        assert!(ran(&source("fine"))[1].ends_with("go on"));
        assert_eq!(ran("a = prompt(\"a\", \"fine\")\n{a:bad} > prompt(\"fix\")").len(), 1);
    }

    #[test]
    fn it_stops_when_something_is_wrong() {
        let source = "a = prompt(\"a\", \"fail\")\n{a} > prompt(\"b\")";
        let (result, log, saw) = go(source, "yes", 1_000_000);
        assert!(result.is_err() && log.len() == 1 && saw == ["it broke"], "{saw:?}");

        let (result, log, saw) = go("run(\"x\", \"rm -rf here\") > prompt(\"b\")", "never", 1_000_000);
        assert!(result.unwrap_err().contains("stopped at 'x'") && log.is_empty() && saw == ["rm -rf here"]);

        let (result, log, saw) = go("prompt(\"a\") > prompt(\"b\") > prompt(\"c\")", "yes", 200);
        assert!(result.is_err() && log.len() == 2 && saw[0].contains("200 tokens"), "{saw:?}");
    }

    #[test]
    fn people_decide_too() {
        let source = "a = prompt(\"a\", \"news\")\n{a} > ask(\"Ship?\", \"It says ${a}\") > prompt(\"b\")";
        let (result, log, saw) = go(source, "YES", 1_000_000);
        assert!(result.is_ok() && log.len() == 2 && saw == ["Ship? It says news yes/no"], "{saw:?}");
        let (result, log, _) = go(source, "no", 1_000_000);
        assert!(result.is_err() && log.len() == 1);
        let source = "q = ask(\"Which?\")\n{q:left} > prompt(\"l\")\n{q:right} > prompt(\"r\")";
        assert!(go(source, "right", 1_000_000).1[0].ends_with(": r"));
        assert!(go(source, "up", 1_000_000).0.is_err());
    }

    #[test]
    fn results_have_parts() {
        let source = |use_: &str| {
            format!(
                "j = prompt(\"j\", \"{{\\\"a\\\": {{\\\"b\\\": [1, \\\"two\\\"]}}}}\")\n{{j}} > run(\"x\", \"echo ${{{use_}}}\")"
            )
        };
        assert!(ran(&source("j.a.b.1"))[1].ends_with(": echo two"));
        assert!(ran(&source("j.a.b"))[1].ends_with(": echo [1,\"two\"]"));
        let (result, _, saw) = go(&source("j.nope"), "yes", 1_000_000);
        assert!(result.is_err() && saw[0].contains("it has: a"), "{saw:?}");
        // What another step returned can't turn into an option.
        let source = "a = prompt(\"a\", \"--force\")\n{a} > run(\"x\", \"git push ${a}\")";
        let (result, log, saw) = go(source, "yes", 1_000_000);
        assert!(result.is_err() && log.len() == 1 && saw[0].contains("for an option"), "{saw:?}");
    }

    #[test]
    fn mistakes_show_before_anything_runs() {
        for (source, expected) in [
            ("[a] > [b]", "there is nothing to run here"),
            ("a = run(\"x\")\n[a] > [b]", "this is only a box that says 'a'"),
            ("a = run(\"x\")\n{a:yes} > if[ok?]\nd = if[sure?]\n{a} > {d}\n{d:no} > [b]", "nothing decides this"),
            ("a = run(\"x\")\nb = prompt(\"use ${a}\")\n{b} > {a}", "which never runs before it"),
            ("a = run(\"x\")\nb = run(\"y\")", "nothing says when to run this"),
            ("a = run(\"x\")\n{a} <> [b]", "points both ways"),
            ("a = run(\"x\")\ng = group[G] { [b] }\n{a} > {g}", "whole group"),
            ("diagram(sequence)\nrun(\"x\") > [b]", "a sequence"),
            ("a = prompt(\"x\")\n{a} > run(\"x\", \"bash -c ${a}\")", "as code"),
            ("a = run(\"x\")(can edit)", "only a step for an agent"),
            ("a = prompt(\"x\")(can fly)", "'can' needs to say what"),
            ("a = prompt(\"x\")(model --yolo)", "'model' needs the name"),
            ("a = prompt(\"x\")(up to 0)", "'up to' needs a number"),
            ("a = prmpt(\"x\", \"y\")", "no step called 'prmpt'"),
            ("a = prompt(\"x\", \"y\", \"z\")", "expected ')'"),
            ("a = prompt(x)", "'a' needs a value"),
            ("a = prompt(\"x ${nope}\")", "no text called 'nope'"),
            ("a = prompt(\"Label\", \" \")", "nothing to do"),
            ("a = input(\"x\", \"${a}\")\nrun(\"${a}\")", "asked for before anything runs"),
        ] {
            let found = read(source).err().unwrap_or_default();
            assert!(found.contains(expected), "{source}\ngave: {found}");
        }
    }
}
