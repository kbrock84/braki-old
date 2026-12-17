//! Talks to somebody on a page in their browser, where the diagram shows what is going on.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Instant;
use std::{env, fs, process};

use braki::workflow::{Action, Done, Event, Job, Plan, Programs, Watch, Worker};
use serde_json::{Value, json};

use super::desk::{Permission, Question, Talk};
use super::server::{Hub, serve, shorten_result};
use super::words::{clean, shown_path};
use super::{Settings, make_folder, show, terminal, terms, title};

/// The diagram as SVG, with its nodes and arrows numbered.
pub struct Pictures {
    pub light: String,
    pub dark: String,
}

pub struct Live {
    pub hub: Arc<Hub>,
    /// Which arrow of the diagram each arrow of the plan is.
    edges: Vec<usize>,
    /// Opens the page, and has the key in it.
    link: Option<PathBuf>,
}

impl Live {
    pub fn open(
        plan: &Plan,
        folder: &Path,
        settings: &Settings,
        pictures: Pictures,
        home: &Path,
    ) -> Result<Live, String> {
        let hub = Arc::new(Hub::default());
        let shown = show(plan, settings).into_iter().map(|shown| {
            let action = &plan.steps[shown.step].action;
            let edits = matches!(action, Action::Prompt { can_edit: true, .. });
            json!({
                "step": shown.step, "label": shown.label, "what": shown.what, "text": shown.text,
                "edits": edits, "next": shown.next,
            })
        });
        hub.send(&json!({
            "type": "plan", "title": title(plan), "folder": shown_path(folder), "terms": terms(plan, settings),
            "steps": shown.collect::<Vec<_>>(), "light": pictures.light, "dark": pictures.dark,
        }));
        let address = serve(hub.clone())?;
        eprintln!("answer on the page: {address}");
        let mut live = Live { hub, edges: plan.arrows.iter().map(|arrow| arrow.edge).collect(), link: None };
        if settings.open {
            live.link = show_page(&address, home)?;
        }
        Ok(live)
    }

    fn ask(&self, question: Value, allowed: Option<Vec<String>>) -> Result<String, String> {
        eprintln!("\nwaiting for an answer on the page");
        self.hub.ask(question, allowed)
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        if let Some(link) = &self.link {
            let _ = fs::remove_file(link);
        }
    }
}

impl Talk for Live {
    fn is_there(&self) -> bool {
        true
    }

    fn permission(&mut self, question: &Question) -> Result<Permission, String> {
        let allowed = ["yes", "no", "always"].map(str::to_string).to_vec();
        let shown = json!({
            "kind": "permission", "step": question.step, "about": question.about, "command": question.command,
            "question": question.question, "always": question.always,
        });
        Ok(match self.ask(shown, Some(allowed))?.as_str() {
            "yes" => Permission::Yes,
            "always" => Permission::Always,
            _ => Permission::No,
        })
    }

    fn value(&mut self, step: usize, label: &str, default: Option<&str>) -> Result<String, String> {
        let shown = json!({ "kind": "value", "step": step, "question": clean(label), "default": default });
        loop {
            let value = self.ask(shown.clone(), None)?.trim().to_string();
            match (value.is_empty(), default) {
                (false, _) => return Ok(value),
                (true, Some(default)) => return Ok(default.to_string()),
                (true, None) => {}
            }
        }
    }

    fn choose(&mut self, step: usize, question: &str, details: &str, answers: &[String]) -> Result<String, String> {
        let shown = json!({
            "kind": "choice", "step": step, "question": clean(question), "details": clean(details),
            "answers": answers.iter().map(|answer| json!({ "value": answer, "label": clean(answer) })).collect::<Vec<_>>(),
        });
        self.ask(shown, Some(answers.to_vec()))
    }

    fn see(&mut self, event: &Event) {
        terminal::log(event);
        match event {
            Event::Started { step, time, .. } => {
                self.hub.send(&json!({ "type": "started", "step": step, "time": time }));
            }
            // The worker has already said so.
            Event::Finished { .. } => {}
            Event::Failed { step, message, .. } => fail(&self.hub, *step, message),
            Event::Left { step, answer, arrows, .. } => {
                let answer = answer.map(clean);
                let edges: Vec<usize> = arrows.iter().map(|arrow| self.edges[*arrow]).collect();
                self.hub.send(&json!({ "type": "left", "step": step, "answer": answer, "arrows": edges }));
            }
        }
    }

    fn end(&mut self, worked: bool, said: &str) {
        self.hub.end(worked, said);
    }
}

fn fail(hub: &Hub, step: usize, message: &str) {
    hub.send(&json!({ "type": "failed", "step": step, "message": shorten_result(&clean(message)) }));
}

/// Shows what an input is, wherever that came from.
pub fn show_input(hub: &Hub, step: usize, value: &str) {
    hub.send(&json!({ "type": "input", "step": step, "value": shorten_result(&clean(value)) }));
}

pub fn watch(hub: &Arc<Hub>) -> Watch {
    let hub = hub.clone();
    Arc::new(move |step, time, line| hub.line(step, time, &clean(line)))
}

/// Tells the page what comes back right away, even while the run waits for an answer about something else.
pub struct Watched<'a> {
    pub programs: &'a Programs,
    pub hub: Arc<Hub>,
}

impl Worker for Watched<'_> {
    fn work(&self, job: &Job) -> Result<Done, String> {
        let start = Instant::now();
        let done = self.programs.work(job);
        match &done {
            Ok(done) => self.hub.send(&json!({
                "type": "finished", "step": job.step, "time": job.time, "seconds": start.elapsed().as_secs_f64(),
                "result": shorten_result(&clean(&done.result)), "errors": shorten_result(&clean(&done.errors)),
                "code": done.code, "answer": done.answer.as_deref().map(clean), "tokens": done.tokens,
            })),
            Err(message) => fail(&self.hub, job.step, message),
        }
        done
    }

    fn stop(&self) {
        self.programs.stop();
    }
}

/// Opens the browser. If that doesn't work, the address is still in the terminal.
///
/// Other people on a shared computer can often see how programs were started, and with the key they could answer. So
/// on those, the browser gets a file that only its owner can read, which leads to the page.
pub(super) fn show_page(address: &str, home: &Path) -> Result<Option<PathBuf>, String> {
    let (mut command, link) = if cfg!(windows) {
        let system = env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
        let mut command = Command::new(Path::new(&system).join("System32").join("rundll32.exe"));
        command.arg("url.dll,FileProtocolHandler").arg(address);
        (command, None)
    } else {
        // The folder is closed to everybody else.
        let folder = home.join("pages");
        make_folder(&folder)?;
        let link = folder.join(format!("{}.html", process::id()));
        let page =
            format!("<!doctype html><meta charset=\"utf-8\"><meta http-equiv=\"refresh\" content=\"0;url={address}\">");
        fs::write(&link, page).map_err(|e| format!("can't write {}: {e}", link.display()))?;
        let mut command = Command::new(if cfg!(target_os = "macos") { "/usr/bin/open" } else { "xdg-open" });
        command.arg(&link);
        (command, Some(link))
    };
    let _ = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    Ok(link)
}
