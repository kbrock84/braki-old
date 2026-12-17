//! Talks to somebody in a terminal.

use std::io::{self, BufRead, Write};

use braki::workflow::Event;

use super::desk::{Permission, Question, Talk};
use super::tokens;
use super::words::clean;

pub struct Terminal<R> {
    /// Missing if nobody is there to answer.
    pub input: Option<R>,
}

impl<R: BufRead> Terminal<R> {
    fn line(&mut self, prompt: &str) -> Result<String, String> {
        let input = self.input.as_mut().ok_or("nobody is here to answer")?;
        eprint!("{prompt} ");
        let _ = io::stderr().flush();
        let mut line = String::new();
        match input.read_line(&mut line) {
            Ok(0) => Err("there was no answer".to_string()),
            Ok(_) => Ok(line.trim().to_string()),
            Err(e) => Err(format!("can't read the answer: {e}")),
        }
    }
}

impl<R: BufRead> Talk for Terminal<R> {
    fn is_there(&self) -> bool {
        self.input.is_some()
    }

    fn permission(&mut self, question: &Question) -> Result<Permission, String> {
        if !question.about.is_empty() {
            eprintln!("\n{}", question.about);
        }
        for line in question.command.lines() {
            eprintln!("      {line}");
        }
        let always = question.always.replace('\n', "\n     ");
        eprintln!("{}\n  y  yes, this once\n  n  no, and stop\n  a  always: {always}", question.question);
        loop {
            match self.line("  y/n/a?")?.to_lowercase().as_str() {
                "y" | "yes" => return Ok(Permission::Yes),
                "n" | "no" => return Ok(Permission::No),
                "a" | "always" => return Ok(Permission::Always),
                _ => eprintln!("  type y, n or a"),
            }
        }
    }

    fn value(&mut self, _step: usize, label: &str, default: Option<&str>) -> Result<String, String> {
        let prompt = match default {
            Some(default) => format!("{} [{}]", clean(label), clean(default)),
            None => clean(label),
        };
        loop {
            let value = self.line(&prompt)?;
            match (value.is_empty(), default) {
                (false, _) => return Ok(value),
                (true, Some(default)) => return Ok(default.to_string()),
                (true, None) => {}
            }
        }
    }

    fn choose(&mut self, _step: usize, question: &str, details: &str, answers: &[String]) -> Result<String, String> {
        eprintln!("\n{}", clean(question));
        for line in clean(details).lines() {
            eprintln!("      {line}");
        }
        for (i, answer) in answers.iter().enumerate() {
            eprintln!("  {}. {}", i + 1, clean(answer));
        }
        loop {
            let said = self.line("  which?")?.to_lowercase();
            let numbered = said.parse().ok().and_then(|n: usize| answers.get(n.checked_sub(1)?));
            let starts = || {
                let mut found = answers.iter().filter(|a| !said.is_empty() && a.to_lowercase().starts_with(&said));
                found.next().filter(|_| found.next().is_none())
            };
            let exact = answers.iter().find(|a| a.to_lowercase() == said);
            match exact.or(numbered).or_else(starts) {
                Some(answer) => return Ok(answer.clone()),
                None => eprintln!("  type a number from 1 to {}", answers.len()),
            }
        }
    }

    fn see(&mut self, event: &Event) {
        log(event);
    }
}

/// Says what happens, whether or not anybody can answer.
pub fn log(event: &Event) {
    match event {
        Event::Started { label, time, .. } => {
            let again = if *time > 1 { format!(" (round {time})") } else { String::new() };
            eprintln!("\n> {}{again}", clean(label));
        }
        Event::Finished { label, seconds, done, .. } => {
            let chose = done.answer.as_ref().map(|answer| format!(": {}", clean(answer))).unwrap_or_default();
            eprintln!("+ {}{chose}  ({seconds:.1}s{})", clean(label), tokens(done.tokens));
            let text = clean(&done.result);
            let lines: Vec<&str> = text.lines().collect();
            for line in lines.iter().take(12) {
                eprintln!("      {line}");
            }
            if lines.len() > 12 {
                eprintln!("      ... and {} more lines", lines.len() - 12);
            }
        }
        Event::Failed { label, message, .. } => {
            eprintln!("x {}", clean(label));
            for line in clean(message).lines() {
                eprintln!("      {line}");
            }
        }
        Event::Left { .. } => {}
    }
}
