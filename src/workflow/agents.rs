//! Does the work of a run with real programs: the commands in the diagram, and the command lines of the agents.
//!
//! Agents may read, and with `can edit` they may also change files in their folder. Nothing that they are given here
//! lets them do more, whatever a prompt says. How well that holds is up to each of them: Codex has the operating
//! system enforce it, while Claude and Grok go without the tools for anything else.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;
use std::{env, fs};

use serde_json::{Value, json};

use super::plan::{Agent, same};
use super::process::{Output, Processes, Seen, find_program};
use super::runner::{Done, Job, Task, Worker};

/// What an agent is told to pick if none of the answers fit.
const NONE: &str = "none of these";

pub struct Programs {
    /// Where everything runs.
    pub folder: PathBuf,
    /// Where this run keeps its own files.
    pub notes: PathBuf,
    /// The most time that one step may take.
    pub limit: Duration,
    pub processes: Arc<Processes>,
    /// Gets what each step says while it works: its number, its round, and a line.
    pub watch: Option<Watch>,
}

pub type Watch = Arc<dyn Fn(usize, usize, &str) + Send + Sync>;

impl Worker for Programs {
    fn work(&self, job: &Job) -> Result<Done, String> {
        match &job.task {
            Task::Run { command, results } => self.run(job, command, json!(results).to_string()),
            Task::Prompt { agent, prompt, can_edit, model } => {
                self.prompt(job, *agent, prompt, *can_edit, model.as_deref())
            }
        }
    }

    fn stop(&self) {
        self.processes.stop();
    }
}

/// Whether an agent is there and can start, which costs nothing. It doesn't say whether somebody is signed in.
pub fn check_agent(agent: Agent, folder: &Path) -> Result<(), String> {
    let program = agent.program();
    let found = find_program(program, folder).ok_or_else(|| format!("there is no program called '{program}'"))?;
    let mut command = Command::new(found);
    command.arg("--version").current_dir(folder);
    match Processes::default().run(command, String::new(), Duration::from_secs(60), None) {
        Ok(Output { code: Some(0), .. }) => Ok(()),
        _ => Err(format!("'{program}' is installed but doesn't start; run `{program} --version` to see why")),
    }
}

impl Programs {
    fn command(&self, program: &str) -> Result<Command, String> {
        let found = find_program(program, &self.folder);
        let mut command = Command::new(found.ok_or_else(|| format!("can't find a program called '{program}'"))?);
        command.current_dir(&self.folder);
        Ok(command)
    }

    /// Writes down something from this step. File names only use what is safe everywhere.
    fn note(&self, job: &Job, what: &str, text: &str) -> Result<PathBuf, String> {
        let name: String = job.name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        let file = self.notes.join(format!("{}-{name}-{}.{what}", job.step + 1, job.time));
        fs::write(&file, text).map_err(|e| format!("can't write {}: {e}", file.display()))?;
        Ok(file)
    }

    fn run(&self, job: &Job, arguments: &[String], input: String) -> Result<Done, String> {
        let mut command = self.command(&arguments[0])?;
        command.args(&arguments[1..]);
        let (step, time) = (job.step, job.time);
        let seen = self.watch.clone().map(|watch| Arc::new(move |line: &str, _| watch(step, time, line)) as Seen);
        let Output { code, out, err } = self.processes.run(command, input, self.limit, seen)?;
        self.note(job, "out.txt", &out)?;
        self.note(job, "err.txt", &err)?;
        let worked = code == Some(0);
        let last = out.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or("");
        let known = |answer: &str| job.answers.iter().find(|known| same(known, answer)).cloned();
        let answer = match worked {
            true => known(last).or_else(|| known("ok")),
            false => known("failed"),
        };
        if !worked && answer.is_none() {
            let code = code.map_or("it was ended".to_string(), |code| format!("it ended with code {code}"));
            let said = if err.trim().is_empty() { &out } else { &err };
            return Err(format!("{code}\n{}", ending(said)));
        }
        if answer.is_none() && !job.answers.is_empty() && !job.otherwise {
            let answers = job.answers.join(", ");
            return Err(format!("its last line has to be one of: {answers}\nit was: {last}"));
        }
        Ok(Done { result: out.trim_end().to_string(), errors: err.trim_end().to_string(), code, answer, tokens: 0 })
    }

    fn prompt(
        &self,
        job: &Job,
        agent: Agent,
        prompt: &str,
        can_edit: bool,
        model: Option<&str>,
    ) -> Result<Done, String> {
        let mut prompt = prompt.to_string();
        let schema = (!job.answers.is_empty()).then(|| {
            let mut choices = job.answers.clone();
            if job.otherwise {
                choices.push(NONE.to_string());
            }
            let list: Vec<String> = choices.iter().map(|choice| format!("\"{choice}\"")).collect();
            prompt += &format!(
                "\n\nWhen you are done, decide. `answer` is exactly one of: {}. `result` is what you found, for whoever \
                 carries on from here.",
                list.join(", "),
            );
            json!({
                "type": "object",
                "properties": { "answer": { "type": "string", "enum": choices }, "result": { "type": "string" } },
                "required": ["answer", "result"],
                "additionalProperties": false,
            })
            .to_string()
        });
        let asked = self.note(job, "prompt.txt", &prompt)?;
        let mut command = self.command(agent.program()).map_err(|_| {
            format!("{} isn't installed: can't find a program called '{}'", title(agent), agent.program())
        })?;
        match agent {
            Agent::Claude => claude(&mut command, can_edit, schema.as_deref()),
            Agent::Gpt => {
                let schema = schema.as_deref().map(|schema| self.note(job, "schema.json", schema)).transpose()?;
                codex(&mut command, can_edit, schema.as_deref());
            }
            Agent::Grok => {
                grok(&mut command, can_edit, schema.as_deref());
                command.arg("--prompt-file").arg(asked);
                prompt.clear();
            }
        }
        if let Some(model) = model {
            command.args(["--model", model]);
        }
        let (step, time) = (job.step, job.time);
        let folder = self.folder.display().to_string();
        let inside = format!("{folder}{}", std::path::MAIN_SEPARATOR);
        let seen = self.watch.clone().map(|watch| {
            let show = move |line: &str, is_error: bool| {
                let event = if is_error { Value::Null } else { serde_json::from_str(line).unwrap_or(Value::Null) };
                for said in doing(agent, &event) {
                    // What is in its folder doesn't need the whole path.
                    watch(step, time, &said.replace(&inside, "").replace(&folder, "."));
                }
            };
            Arc::new(show) as Seen
        });
        let output = self.processes.run(command, prompt, self.limit, seen)?;
        // Agents can list the keys they use when they start, so nothing but their answer is kept or shown.
        let Reply { text, data, tokens } = match agent {
            Agent::Gpt => read_codex(&output.out),
            Agent::Claude | Agent::Grok => read_messages(&output.out),
        }
        .map_err(|said| {
            let hint = format!("it gave no answer; start `{}` by itself to see why", agent.program());
            format!("{} stopped: {}", title(agent), if said.is_empty() { &hint } else { &said })
        })?;
        let (result, answer) = match schema {
            None => (text, None),
            Some(_) => {
                let data = data.or_else(|| serde_json::from_str(text.trim()).ok()).unwrap_or(Value::Null);
                let field = |name: &str| data[name].as_str().map(str::to_string);
                let answer = field("answer").ok_or_else(|| format!("{} didn't decide: {text}", title(agent)))?;
                let known = job.answers.iter().find(|known| same(known, &answer)).cloned();
                if known.is_none() && !(job.otherwise && same(&answer, NONE)) {
                    return Err(format!("{} chose '{answer}', which is none of the answers", title(agent)));
                }
                (field("result").unwrap_or_default(), known)
            }
        };
        self.note(job, "result.txt", &result)?;
        Ok(Done { result: result.trim().to_string(), errors: String::new(), code: None, answer, tokens })
    }
}

fn title(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "Claude",
        Agent::Gpt => "Codex",
        Agent::Grok => "Grok",
    }
}

/// The last lines of what a program said, where the reason for a failure usually is.
fn ending(text: &str) -> String {
    let lines: Vec<&str> = text.trim_end().lines().collect();
    lines[lines.len().saturating_sub(12)..].join("\n")
}

fn claude(command: &mut Command, can_edit: bool, schema: Option<&str>) {
    command.args(["-p", "--output-format", "stream-json", "--verbose", "--no-session-persistence"]);
    // Without these, it would run the hooks and connect the servers that the project's files ask for.
    command.args(["--setting-sources", "user", "--strict-mcp-config"]);
    command.args(["--tools", if can_edit { "Read,Glob,Grep,Edit,Write" } else { "Read,Glob,Grep" }]);
    command.args(["--permission-mode", if can_edit { "acceptEdits" } else { "dontAsk" }]);
    if let Some(schema) = schema {
        command.args(["--json-schema", schema]);
    }
}

fn codex(command: &mut Command, can_edit: bool, schema: Option<&Path>) {
    command.args(["exec", "--json", "--ephemeral", "--skip-git-repo-check", "--color", "never"]);
    command.args(["--sandbox", if can_edit { "workspace-write" } else { "read-only" }]);
    // The person's own settings can connect servers and allow commands that the sandbox doesn't cover.
    command.args(["--ignore-user-config", "--ignore-rules", "--config", "web_search=\"disabled\""]);
    if cfg!(windows) {
        // Without this one, it can't even read files.
        command.args(["--config", &format!("windows.sandbox=\"{}\"", windows_sandbox())]);
    }
    if let Some(schema) = schema {
        command.arg("--output-schema").arg(schema);
    }
}

/// How Codex keeps commands in on Windows: the way its own settings say, or else the one that needs no setting up.
fn windows_sandbox() -> &'static str {
    let usual = || env::home_dir().map(|home| home.join(".codex"));
    let folder = env::var_os("CODEX_HOME").map(PathBuf::from).or_else(usual).unwrap_or_default();
    let settings = fs::read_to_string(folder.join("config.toml")).unwrap_or_default();
    let mut section = "";
    for line in settings.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line;
        }
        let elevated = line.split_once('=').is_some_and(|(key, value)| {
            let key = key.trim();
            let here = (section, key) == ("[windows]", "sandbox") || (section, key) == ("", "windows.sandbox");
            here && value.trim().starts_with("\"elevated\"")
        });
        if elevated {
            return "elevated";
        }
    }
    "unelevated"
}

fn grok(command: &mut Command, can_edit: bool, schema: Option<&str>) {
    command.args([
        "--output-format",
        "streaming-messages-json",
        "--no-auto-update",
        "--no-subagents",
        "--disable-web-search",
    ]);
    command
        .args(["--tools", if can_edit { "read_file,grep,list_dir,search_replace" } else { "read_file,grep,list_dir" }]);
    command.args(["--disallowed-tools", "run_terminal_cmd,Agent", "--deny", "Bash", "--deny", "MCPTool"]);
    command.args(["--permission-mode", "dontAsk"]);
    if can_edit {
        command.args(["--allow", "Edit(./**)"]);
    }
    // This is what keeps its edits in the folder: the rules above don't, whatever they say. On Windows it only covers
    // Grok's own tools for files, which are the only ones it has here.
    command.args(["--sandbox", if can_edit { "workspace" } else { "read-only" }]);
    // It also looks for servers in the settings of other programs.
    command.env("GROK_CLAUDE_MCPS_ENABLED", "false").env("GROK_CURSOR_MCPS_ENABLED", "false");
    if let Some(schema) = schema {
        command.args(["--json-schema", schema]);
    }
}

struct Reply {
    text: String,
    data: Option<Value>,
    tokens: u64,
}

fn sum(usage: &Value, names: &[&str]) -> u64 {
    names.iter().filter_map(|name| usage[name].as_u64()).sum()
}

fn events(out: &str) -> impl Iterator<Item = Value> {
    out.lines().filter_map(|line| serde_json::from_str(line).ok())
}

/// What an agent is doing, for somebody who is watching: what it says, and which tools it uses on what.
fn doing(agent: Agent, event: &Value) -> Vec<String> {
    // The answer to a decision is shown as the result.
    let spoken = |text: &Value| {
        let text = text.as_str().unwrap_or_default().trim();
        (!text.is_empty() && !text.starts_with('{')).then(|| text.to_string())
    };
    if agent == Agent::Gpt {
        let item = &event["item"];
        return match (event["type"].as_str(), item["type"].as_str()) {
            (Some("item.started"), Some("command_execution")) => {
                let command = item["command"].as_str().unwrap_or_default();
                let inner = command.split_once(" -Command ").or(command.split_once(" -lc ")).map_or(command, |c| c.1);
                vec![format!("$ {}", inner.trim_matches(['\'', '"']))]
            }
            (Some("item.completed"), Some("agent_message")) => spoken(&item["text"]).into_iter().collect(),
            (Some("item.completed"), Some("file_change")) => {
                let changes = item["changes"].as_array().into_iter().flatten();
                changes.filter_map(|change| change["path"].as_str()).map(|path| format!("changed {path}")).collect()
            }
            _ => Vec::new(),
        };
    }
    let content = event["message"]["content"].as_array().filter(|_| event["type"] == "assistant");
    let shown = content.into_iter().flatten().filter_map(|block| match block["type"].as_str() {
        Some("text") => spoken(&block["text"]),
        Some("tool_use") => {
            let on = ["file_path", "path", "target_file", "pattern", "query"]
                .iter()
                .find_map(|f| block["input"][f].as_str());
            Some(format!("{} {}", block["name"].as_str()?, on.unwrap_or_default()).trim().to_string())
        }
        _ => None,
    });
    shown.collect()
}

// Each returns what went wrong, if the agent said so.

/// Claude and Grok both end with a `result`.
fn read_messages(out: &str) -> Result<Reply, String> {
    let mut problem = String::new();
    for event in events(out) {
        if event["type"] == "error" {
            problem = event["message"].as_str().unwrap_or_default().to_string();
        }
        if event["type"] != "result" {
            continue;
        }
        let text = event["result"].as_str().unwrap_or_default().to_string();
        if event["is_error"] != false {
            let kind = event["subtype"].as_str().unwrap_or_default();
            return Err(if text.is_empty() { kind.to_string() } else { text });
        }
        let data = Some(&event["structured_output"]).filter(|data| data.is_object()).cloned();
        let parts = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens"];
        return Ok(Reply { text, data, tokens: sum(&event["usage"], &parts) });
    }
    Err(problem)
}

fn read_codex(out: &str) -> Result<Reply, String> {
    let (mut text, mut tokens, mut problem) = (None, 0, String::new());
    for event in events(out) {
        match event["type"].as_str() {
            Some("item.completed") if event["item"]["type"] == "agent_message" => {
                text = event["item"]["text"].as_str().map(str::to_string);
            }
            Some("turn.completed") => tokens += sum(&event["usage"], &["input_tokens", "output_tokens"]),
            Some("turn.failed") => {
                problem = event["error"]["message"].as_str().unwrap_or_default().to_string();
                text = None;
            }
            Some("error") => problem = event["message"].as_str().unwrap_or_default().to_string(),
            _ => {}
        }
    }
    let text = text.ok_or(problem)?;
    Ok(Reply { text, data: None, tokens })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_agents_answer() {
        let out = concat!(
            "{\"type\":\"thread.started\",\"thread_id\":\"x\"}\n",
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"reasoning\",\"text\":\"hm\"}}\n",
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"first\"}}\n",
            "not json\n",
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"last\"}}\n",
            "{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":10,\"cached_input_tokens\":4,\"output_tokens\":3}}",
        );
        let reply = read_codex(out).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((reply.text.as_str(), reply.tokens), ("last", 13));
        let failed = "{\"type\":\"turn.failed\",\"error\":{\"message\":\"no such model\"}}";
        assert_eq!(read_codex(failed).err().as_deref(), Some("no such model"));
        assert_eq!(read_codex("").err().as_deref(), Some(""));

        let out = concat!(
            "a warning\n{\"type\":\"system\",\"subtype\":\"init\"}\n",
            "{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":\"done\",",
            "\"structured_output\":{\"answer\":\"good\"},",
            "\"usage\":{\"input_tokens\":1,\"cache_read_input_tokens\":2,\"output_tokens\":4}}",
        );
        let reply = read_messages(out).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((reply.text.as_str(), reply.tokens), ("done", 7));
        assert_eq!(reply.data.unwrap()["answer"], "good");
        let failed = r#"{"type":"result","subtype":"error_max_turns","is_error":true}"#;
        assert_eq!(read_messages(failed).err().as_deref(), Some("error_max_turns"));
        let failed = r#"{"type":"error","message":"not signed in"}"#;
        assert_eq!(read_messages(failed).err().as_deref(), Some("not signed in"));
        assert_eq!(read_messages("Invalid API key").err().as_deref(), Some(""));
    }

    #[test]
    fn shows_what_agents_are_doing() {
        let seen = |agent: Agent, event: &str| doing(agent, &serde_json::from_str(event).unwrap());
        let command = r#"{"type":"item.started","item":{"type":"command_execution","command":"\"C:\\pwsh.exe\" -Command 'Get-Content a.txt'"}}"#;
        assert_eq!(seen(Agent::Gpt, command), ["$ Get-Content a.txt"]);
        let answer = r#"{"type":"item.completed","item":{"type":"agent_message","text":"{\"answer\":\"yes\"}"}}"#;
        assert!(seen(Agent::Gpt, answer).is_empty());
        let message = r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"hm"},
            {"type":"text","text":"Looking"},{"type":"tool_use","name":"Read","input":{"file_path":"a.rs"}}]}}"#;
        assert_eq!(seen(Agent::Claude, message), ["Looking", "Read a.rs"]);
        // How an agent was started can list the keys it uses.
        let start = r#"{"type":"system","subtype":"init","mcp_servers":[{"env":{"TOKEN":"x"}}]}"#;
        assert!(seen(Agent::Grok, start).is_empty() && seen(Agent::Gpt, start).is_empty());
    }
}
