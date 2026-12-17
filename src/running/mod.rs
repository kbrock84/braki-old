//! `braki run`: shows what a diagram would do, asks whether it may, and then shows it happening, either in the
//! terminal or on a page.

mod approvals;
mod desk;
pub mod editor;
mod live;
mod server;
mod terminal;
mod words;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::{ExitCode, exit};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{env, fs};

use braki::workflow::{Action, Agent, Copy, Limits, Plan, Processes, Programs, Step, Worker};
use braki::workflow::{check_agent, find_program, run};

use approvals::Approvals;
use desk::{Desk, Talk};
pub use live::Pictures;
use live::{Live, Watched};
use terminal::Terminal;
use words::{clean, shown_command, shown_path, shown_text};

/// What the command line says about a run.
pub struct Settings {
    pub show_only: bool,
    pub yes: bool,
    pub here: bool,
    pub json: bool,
    /// Whether to show it on a page, and take answers from there.
    pub live: bool,
    /// Whether to open that page.
    pub open: bool,
    /// Commands that may run without asking, as they are in the diagram.
    pub allow: Vec<String>,
    /// Values for inputs, and answers to questions.
    pub set: BTreeMap<String, String>,
    pub minutes: f64,
    pub tokens: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            show_only: false,
            yes: false,
            here: false,
            json: false,
            live: false,
            open: true,
            allow: Vec::new(),
            set: BTreeMap::new(),
            minutes: 30.0,
            tokens: 5_000_000,
        }
    }
}

/// The agent for `prompt` steps, if nobody chose one: the first that works here.
pub fn usual_agent(folder: &Path) -> Agent {
    Agent::ALL.into_iter().find(|agent| check_agent(*agent, folder).is_ok()).unwrap_or(Agent::Claude)
}

/// `pictures` is for the page, if there is one.
pub fn start(
    plan: &Plan,
    file: &Path,
    folder: &Path,
    settings: Settings,
    pictures: Option<Pictures>,
) -> Result<ExitCode, String> {
    let description = describe(plan, folder, &settings);
    eprintln!("{description}");
    if settings.show_only {
        return Ok(ExitCode::SUCCESS);
    }
    check(plan, folder, &settings)?;
    let home = home()?;
    if settings.here && plan.can_edit() && home.starts_with(folder) {
        return Err("agents could change what you agreed to from here; run this in a folder of its own".to_string());
    }

    let stdin = io::stdin();
    let mut terminal = Terminal { input: stdin.is_terminal().then(|| stdin.lock()) };
    let mut live = pictures.map(|pictures| Live::open(plan, folder, &settings, pictures, &home)).transpose()?;
    let hub = live.as_ref().map(|live| live.hub.clone());
    let talk: &mut dyn Talk = match &mut live {
        Some(live) => live,
        None => &mut terminal,
    };
    let mut desk = Desk {
        plan,
        approvals: Approvals { place: home.join("approved"), original: folder.to_path_buf() },
        folder: folder.to_path_buf(),
        json: settings.json,
        allow: &settings.allow,
        set: &settings.set,
        tokens: 0,
        talk,
    };
    let ended = go(&mut desk, hub, file, &home, &settings, &description);
    let (worked, said) = match &ended {
        Ok((worked, said)) => (*worked, said),
        Err(message) => (false, message),
    };
    desk.talk.end(worked, &clean(said));
    let (worked, said) = ended?;
    eprintln!("\n{}", clean(&said));
    Ok(if worked { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// Returns whether it worked, and what to say about that.
fn go(
    desk: &mut Desk,
    hub: Option<Arc<server::Hub>>,
    file: &Path,
    home: &Path,
    settings: &Settings,
    description: &str,
) -> Result<(bool, String), String> {
    let (plan, folder) = (desk.plan, desk.folder.clone());
    if !settings.yes && !desk.agree(settings.here, description)? {
        return Ok((false, "not started".to_string()));
    }
    let mut inputs = BTreeMap::new();
    for i in plan.inputs() {
        if let Action::Input { default } = &plan.steps[i].action {
            let value = desk.input(i, default.as_deref())?;
            if let Some(hub) = &hub {
                live::show_input(hub, i, &value);
            }
            inputs.insert(plan.steps[i].name.clone(), value);
        }
    }

    let (name, notes) = new_folder(&home.join("runs"), file)?;
    let copy = match plan.can_edit() && !settings.here {
        true => Some(Copy::create(&folder, &notes.join("copy"), &name).map_err(|e| {
            format!("agents that can edit get their own copy of the repository, but {e}\npass --here to let them change the files in this folder")
        })?),
        false => None,
    };
    if let Some(copy) = &copy {
        desk.folder = copy.folder.clone();
        eprintln!("working in a copy: {}", shown_path(&copy.folder));
        if copy.misses_changes {
            eprintln!("it starts from your last commit, so it doesn't have your uncommitted changes");
        }
    }

    let processes = Arc::new(Processes::default());
    let stop: Arc<dyn Fn() + Send + Sync> = {
        let (processes, hub) = (processes.clone(), hub.clone());
        let kept = copy.as_ref().map(|copy| format!("\nthe copy is still in {}", shown_path(&copy.root)));
        let said = format!("stopped{}", kept.unwrap_or_default());
        Arc::new(move || {
            processes.stop();
            eprintln!("\n{said}");
            if let Some(hub) = &hub {
                hub.end(false, &said);
            }
            exit(130);
        })
    };
    if let Some(hub) = &hub {
        hub.can_stop(stop.clone());
    }
    ctrlc::set_handler(move || stop()).map_err(|e| format!("can't listen for Ctrl+C: {e}"))?;

    let limit = Duration::from_secs_f64(settings.minutes * 60.0);
    let watch = hub.as_ref().map(live::watch);
    let programs = Programs { folder: desk.folder.clone(), notes: notes.clone(), limit, processes, watch };
    let watched = hub.map(|hub| Watched { programs: &programs, hub });
    let worker: &dyn Worker = match &watched {
        Some(watched) => watched,
        None => &programs,
    };
    let result = run(plan, inputs, &Limits { tokens: settings.tokens }, worker, desk);

    let worked = result.is_ok();
    let mut said = format!("{}{}", result.err().unwrap_or("done".to_string()), tokens(desk.tokens));
    if let Some(copy) = copy.filter(Copy::finish) {
        let _ = write!(said, "\nchanges are on the branch {}, in {}", copy.branch, shown_path(&copy.root));
    }
    let _ = write!(said, "\neverything the steps said is in {}", shown_path(&notes));
    Ok((worked, said))
}

pub fn tokens(count: u64) -> String {
    if count == 0 { String::new() } else { format!(", {count} tokens") }
}

// --- What a plan would do ---

/// One step, with nothing left out or shortened: somebody is about to agree to it. All of it is safe to show.
pub struct Shown {
    pub step: usize,
    pub label: String,
    pub what: String,
    pub text: String,
    /// Where it goes next, and when.
    pub next: Vec<String>,
}

fn show(plan: &Plan, settings: &Settings) -> Vec<Shown> {
    let (used, inputs) = (plan.used(), plan.inputs());
    let in_order = inputs.iter().chain(used.iter().filter(|i| !inputs.contains(i))).copied();
    let shown = in_order.filter_map(|i| {
        let step = &plan.steps[i];
        let (what, text) = match &step.action {
            Action::Pass => return None,
            Action::Input { default } => {
                let usual = default.as_ref().map(|default| format!("usually: {default}"));
                ("asks you for a value".to_string(), usual.unwrap_or_default())
            }
            Action::Ask { details } => ("asks you".to_string(), shown_text(details)),
            Action::Run { command } => ("runs a command".to_string(), shown_command(command)),
            Action::Prompt { agent, prompt, can_edit, model } => {
                let model = model.as_ref().map(|model| format!(" ({model})")).unwrap_or_default();
                let may = match (can_edit, settings.here) {
                    (false, _) => "can read files",
                    (true, false) => "CAN CHANGE FILES, in a copy of the repository",
                    (true, true) => "CAN CHANGE FILES in this folder",
                };
                (format!("{}{model}, {may}", agent.name()), shown_text(prompt))
            }
        };
        let next = plan.arrows.iter().filter(|a| a.from == i);
        let next = next.map(|arrow| {
            let when = if arrow.answer.is_empty() { String::new() } else { format!("{}: ", clean(&arrow.answer)) };
            format!("{when}{}", clean(&plan.steps[arrow.to].label))
        });
        Some(Shown { step: i, label: clean(&step.label), what, text: clean(&text), next: next.collect() })
    });
    shown.collect()
}

/// What holds for all of it.
fn terms(plan: &Plan, settings: &Settings) -> Vec<String> {
    let used = plan.used();
    let mut limits = format!("Limits: {} minutes a step, {} tokens", settings.minutes, settings.tokens);
    let loops = used.iter().filter(|i| plan.after(**i).contains(i)).map(|i| plan.steps[*i].times).max();
    if let Some(times) = loops {
        let _ = write!(limits, ", {times} rounds");
    }
    let mut terms = vec![limits];
    if used.iter().any(|i| matches!(plan.steps[*i].action, Action::Run { .. })) {
        terms.push("Commands can do anything you can. You'll be asked about each one first.".to_string());
    }
    terms
}

fn title(plan: &Plan) -> String {
    if plan.title.is_empty() { "This diagram".to_string() } else { clean(&plan.title) }
}

fn describe(plan: &Plan, folder: &Path, settings: &Settings) -> String {
    let mut out = format!("{} would run in {}\n\n", title(plan), shown_path(folder));
    for Shown { label, what, text, next, .. } in show(plan, settings) {
        let _ = writeln!(out, "  {label}: {what}");
        for line in text.lines() {
            let _ = writeln!(out, "      {line}");
        }
        for next in next {
            let _ = writeln!(out, "    > {next}");
        }
    }
    for term in terms(plan, settings) {
        let _ = write!(out, "\n  {term}");
    }
    out + "\n"
}

/// Finds everything that is missing while nothing has happened yet.
fn check(plan: &Plan, folder: &Path, settings: &Settings) -> Result<(), String> {
    let used: Vec<_> = plan.used().into_iter().map(|i| &plan.steps[i]).collect();
    let mut missing = Vec::new();
    for agent in Agent::ALL {
        let needs = |step: &&&Step| matches!(step.action, Action::Prompt { agent: needed, .. } if needed == agent);
        let Some(step) = used.iter().find(needs) else { continue };
        if let Err(why) = check_agent(agent, folder) {
            missing.push(format!("'{}' needs {}, and {why}", clean(&step.label), agent.name()));
        }
    }
    for step in &used {
        if let Action::Run { command } = &step.action {
            let program = shown_text(&command[0]);
            // An earlier step may still make one that is in this folder.
            if !program.contains(['/', '\\']) && find_program(&program, folder).is_none() {
                let label = clean(&step.label);
                let program = clean(&program);
                let hint = "a command that only exists inside a shell, such as echo, has to go in a script";
                missing.push(format!("'{label}' needs a program called '{program}', which isn't installed\n{hint}"));
            }
        }
    }
    let edits = |step: &&&Step| matches!(step.action, Action::Prompt { can_edit: true, .. });
    if let (Some(step), false) = (used.iter().find(edits), settings.here)
        && let Err(why) = Copy::check(folder)
    {
        let label = clean(&step.label);
        missing.push(format!(
            "'{label}' can change files, so it gets its own copy of the repository, but {why}\n\
             pass --here to let it change the files in this folder instead"
        ));
    }
    if !missing.is_empty() {
        let list: Vec<String> = missing.iter().map(|one| format!("- {}", one.replace('\n', "\n  "))).collect();
        return Err(format!("this can't run yet, so nothing was started\n{}", list.join("\n")));
    }
    let known =
        |name: &String| plan.steps.iter().any(|step| step.name == *name && !matches!(step.action, Action::Pass));
    match settings.set.keys().find(|name| !known(name)) {
        Some(name) => Err(format!("--set {name}: there is no input or question with that name")),
        None => Ok(()),
    }
}

// --- Folders ---

/// Where braki keeps what was agreed to, and what runs leave behind.
fn home() -> Result<PathBuf, String> {
    let chosen = env::var_os("BRAKI_HOME").map(PathBuf::from).filter(|path| path.is_absolute());
    let usual = || env::home_dir().map(|home| home.join(".braki"));
    chosen.or_else(usual).ok_or_else(|| "can't find your home folder".to_string())
}

/// Only for this person: prompts and results can hold anything.
pub fn make_folder(path: &Path) -> Result<(), String> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path).map_err(|e| format!("can't make {}: {e}", path.display()))
}

fn new_folder(runs: &Path, file: &Path) -> Result<(String, PathBuf), String> {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let safe: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let safe = match safe.trim_matches('-') {
        "" => "run",
        safe => safe,
    };
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    make_folder(runs)?;
    for attempt in 1..1000 {
        let again = if attempt > 1 { format!("-{attempt}") } else { String::new() };
        let name = format!("{safe}-{}{again}", date(seconds));
        let folder = runs.join(&name);
        if !folder.exists() {
            make_folder(&folder)?;
            return Ok((name, folder));
        }
    }
    Err("can't find a free name for this run".to_string())
}

/// For example 20261216-084600, in UTC.
fn date(seconds: u64) -> String {
    let (mut days, time) = (seconds / 86_400, seconds % 86_400);
    let leap = |year: u64| year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let mut year = 1970;
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    let lengths = [31, 28 + u64::from(leap(year)), 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut month = 0;
    while days >= lengths[month] {
        days -= lengths[month];
        month += 1;
    }
    let (hour, minute, second) = (time / 3600, time / 60 % 60, time % 60);
    format!("{year}{:02}{:02}-{hour:02}{minute:02}{second:02}", month + 1, days + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(date(0), "19700101-000000");
        assert_eq!(date(951_782_399), "20000228-235959");
        assert_eq!(date(951_782_400), "20000229-000000");
        assert_eq!(date(1_797_410_760), "20261216-084600");
    }
}
