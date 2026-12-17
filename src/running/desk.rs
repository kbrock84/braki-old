//! Where a run's questions end up. Some have been answered before; the others go to somebody, wherever they are.

use std::collections::BTreeMap;
use std::path::PathBuf;

use braki::workflow::{Event, Person, Piece, Plan, Request, read_command};

use super::approvals::Approvals;
use super::words::{clean, quoted, shown_command};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Permission {
    Yes,
    No,
    Always,
}

/// Whether something may happen. All of its texts are safe to show.
pub struct Question {
    pub step: Option<usize>,
    /// What it is about, if that isn't on the screen already.
    pub about: String,
    pub command: String,
    pub question: &'static str,
    /// What "always" would cover.
    pub always: String,
}

/// A way to talk to somebody.
pub trait Talk {
    /// Whether anybody is there to answer.
    fn is_there(&self) -> bool;
    fn permission(&mut self, question: &Question) -> Result<Permission, String>;
    /// Asks for a value. It can only be empty if the default is.
    fn value(&mut self, step: usize, label: &str, default: Option<&str>) -> Result<String, String>;
    /// Returns one of the answers.
    fn choose(&mut self, step: usize, question: &str, details: &str, answers: &[String]) -> Result<String, String>;
    fn see(&mut self, event: &Event);
    /// The run is over, or never started. This says how it went, and where things are.
    fn end(&mut self, _worked: bool, _said: &str) {}
}

pub struct Desk<'a> {
    pub plan: &'a Plan,
    pub approvals: Approvals,
    /// Where commands run.
    pub folder: PathBuf,
    pub json: bool,
    /// Commands that may run without asking.
    pub allow: &'a [String],
    /// Values for inputs, and answers to questions.
    pub set: &'a BTreeMap<String, String>,
    pub tokens: u64,
    pub talk: &'a mut dyn Talk,
}

impl Desk<'_> {
    /// `alone` is what to say if nobody is there.
    fn somebody(&self, alone: &str) -> Result<(), String> {
        if self.talk.is_there() { Ok(()) } else { Err(alone.to_string()) }
    }

    /// Whether the whole plan may run.
    pub fn agree(&mut self, here: bool, description: &str) -> Result<bool, String> {
        let key = self.approvals.key("plan", &[format!("{:?}", self.plan).as_bytes(), &[u8::from(here)]]);
        if self.approvals.has(&key) {
            return Ok(true);
        }
        self.somebody("nobody is here to agree to this plan; run it in a terminal, or pass --yes if you have read it")?;
        let always = "this exact plan, in this folder".to_string();
        let (about, command) = (String::new(), String::new());
        match self.talk.permission(&Question { step: None, about, command, question: "Start?", always })? {
            Permission::Yes => Ok(true),
            Permission::No => Ok(false),
            Permission::Always => self.approvals.add(&key, description).map(|()| true),
        }
    }

    pub fn input(&mut self, step: usize, default: Option<&str>) -> Result<String, String> {
        let (name, label) = (&self.plan.steps[step].name, &self.plan.steps[step].label);
        match (self.set.get(name), default) {
            (Some(value), _) => Ok(value.clone()),
            (None, Some(default)) if !self.talk.is_there() => Ok(default.to_string()),
            _ => {
                self.somebody(&format!("nobody is here to answer; pass --set {name}=..."))?;
                self.talk.value(step, label, default)
            }
        }
    }

    fn step(&self, name: &str) -> usize {
        self.plan.steps.iter().position(|step| step.name == name).unwrap_or(0)
    }
}

impl Person for Desk<'_> {
    fn allow(&mut self, request: &Request) -> Result<bool, String> {
        let written = shown_command(request.written);
        if self.allow.iter().any(|allowed| read_command(allowed).as_deref() == Some(request.written)) {
            return Ok(true);
        }
        let key = self.approvals.command_key(request.written, &self.folder);
        if self.approvals.has(&key) {
            return Ok(true);
        }
        self.somebody(&format!("nobody is here to allow this; pass --allow \"{}\"", clean(&written)))?;
        let always = if request.written.iter().flatten().any(|piece| matches!(piece, Piece::Result(_))) {
            format!("{}\nin this folder, whatever the values are", clean(&written))
        } else {
            "this command, in this folder".to_string()
        };
        let permission = self.talk.permission(&Question {
            step: Some(self.step(request.name)),
            about: format!("{} wants to run:", clean(request.label)),
            command: clean(&quoted(request.command.iter().cloned())),
            question: "Can I run this?",
            always,
        })?;
        // It may have been changed while the question was open.
        if self.approvals.command_key(request.written, &self.folder) != key {
            return Err("its script was changed while you were asked about it".to_string());
        }
        match permission {
            Permission::Yes => Ok(true),
            Permission::No => Ok(false),
            Permission::Always => self.approvals.add(&key, &written).map(|()| true),
        }
    }

    fn ask(&mut self, name: &str, question: &str, details: &str, answers: &[String]) -> Result<String, String> {
        if let Some(answer) = self.set.get(name) {
            return Ok(answer.clone());
        }
        self.somebody(&match name.starts_with('#') {
            true => "nobody is here to answer; give this step a name, then pass --set name=answer".to_string(),
            false => format!("nobody is here to answer; pass --set {name}=\"{}\"", clean(&answers[0])),
        })?;
        self.talk.choose(self.step(name), question, details, answers)
    }

    fn see(&mut self, event: &Event) {
        if self.json {
            println!("{}", event.to_json(self.plan));
        }
        if let Event::Finished { done, .. } = event {
            self.tokens += done.tokens;
        }
        self.talk.see(event);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::{env, fs};

    use braki::Options;
    use braki::workflow::Agent;

    use super::super::terminal::Terminal;
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("braki-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// Somebody at a terminal, who types this.
    fn typing<T>(text: &str, place: &Path, set: &BTreeMap<String, String>, then: impl Fn(&mut Desk) -> T) -> T {
        let plan = braki::plan("fix = run(\"Fix\", \"x\")", &Options::default(), Agent::Claude).plan.unwrap();
        let approvals = Approvals { place: place.join("approved"), original: place.to_path_buf() };
        let (folder, talk) = (place.to_path_buf(), &mut Terminal { input: Some(text.as_bytes()) });
        then(&mut Desk { plan: &plan, approvals, folder, json: false, allow: &[], set, tokens: 0, talk })
    }

    fn words(command: &str) -> Vec<Vec<Piece>> {
        let piece = |word: &str| match word.strip_prefix('$') {
            Some(name) => vec![Piece::Result(name.to_string())],
            None => vec![Piece::Text(word.to_string())],
        };
        command.split(' ').map(piece).collect()
    }

    #[test]
    fn always_covers_the_same_script_only() {
        let (place, set) = (scratch("always"), BTreeMap::new());
        fs::write(place.join("fix.js"), "one").unwrap();
        let allow = |typed: &str, written: &str| {
            let (written, command) = (words(written), ["x".to_string()]);
            let request = Request { name: "fix", label: "Fix", written: &written, command: &command };
            typing(typed, &place, &set, |desk| desk.allow(&request))
        };
        assert_eq!(allow("y\n", "node fix.js $a"), Ok(true));
        assert_eq!(allow("n\n", "node fix.js $a"), Ok(false), "yes is only for once");
        assert_eq!(allow("what?\n\nALWAYS\n", "node fix.js $a"), Ok(true));
        assert_eq!(allow("", "node fix.js $a"), Ok(true), "always needs no answer");
        assert!(allow("", "node fix.js $b").is_err());
        assert!(allow("", "node fix.js $a --force").is_err());
        assert!(allow("", "node fix.js a").is_err());
        fs::write(place.join("fix.js"), "two").unwrap();
        assert!(allow("", "node fix.js $a").is_err(), "the script has changed");
        fs::write(place.join("fix.js"), "one").unwrap();
        assert_eq!(allow("", "node fix.js $a"), Ok(true));
        let _ = fs::remove_dir_all(&place);
    }

    #[test]
    fn questions_take_numbers_and_words() {
        let (place, set) = (scratch("ask"), BTreeMap::from([("given".to_string(), "x".to_string())]));
        let answers = ["good".to_string(), "not yet".to_string(), "no".to_string()];
        let ask = |typed: &str, name: &str| typing(typed, &place, &set, |desk| desk.ask(name, "Well?", "", &answers));
        assert_eq!(ask("2\n", "a").unwrap(), "not yet");
        assert_eq!(ask("NOT YET\n", "a").unwrap(), "not yet");
        assert_eq!(ask("g\n", "a").unwrap(), "good");
        assert_eq!(ask("no\n", "a").unwrap(), "no");
        assert_eq!(ask("0\n9\n\nmaybe\n1\n", "a").unwrap(), "good");
        assert!(ask("", "a").is_err());
        assert_eq!(ask("", "given").unwrap(), "x");
        let _ = fs::remove_dir_all(&place);
    }
}
