//! Runs whole diagrams with the real program, and with agents that only pretend to be Claude, Codex and Grok.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Instant;
use std::{env, fs};

/// Notes how it was called, then does what its prompt says.
const AGENT: &str = r#"
const fs = require('fs'), path = require('path');
const [kind, ...args] = process.argv.slice(2);
if (args[0] === '--version') process.exit(fs.existsSync(path.join(__dirname, kind + '.broken')) ? 1 : 0);
const after = name => args[args.indexOf(name) + 1];
const prompt = args.includes('--prompt-file') ? fs.readFileSync(after('--prompt-file'), 'utf8') : fs.readFileSync(0, 'utf8');
fs.appendFileSync(path.join(__dirname, 'calls.txt'), JSON.stringify({ kind, args, prompt }) + '\n');
const rounds = fs.readFileSync(path.join(__dirname, 'calls.txt'), 'utf8').split('\n').filter(l => l.includes('REVIEW')).length;
if (prompt.includes('BREAK')) {
  console.error('secret-token-123');
  if (kind === 'codex') console.log(JSON.stringify({ type: 'turn.failed', error: { message: 'no such model' } }));
  process.exit(1);
}
if (prompt.includes('HANG')) { setInterval(() => {}, 1000); return; }
if (prompt.includes('WRITE')) fs.writeFileSync('made.txt', 'by the agent');
if (prompt.includes('RELINK')) { const f = fs.openSync('.git', 'r+'); fs.writeSync(f, 'gitdir: elsewhere'); fs.closeSync(f); };
const decides = prompt.includes('`answer` is exactly one of');
const answer = prompt.includes('LIE') ? 'whatever' : rounds > 1 ? 'good' : 'not yet';
const data = { answer, result: 'round ' + rounds };
const text = prompt.startsWith('SAY ') ? prompt.slice(4) : `${kind} was here`;
const usage = { input_tokens: 10, output_tokens: 5, total_tokens: 15 };
if (kind === 'claude') console.log('{"type":"system","env":"secret-token-123"}\n' + JSON.stringify({ type: 'result', is_error: false, result: text, structured_output: decides ? data : undefined, usage }));
if (kind === 'grok') console.log('secret-token-123\n' + JSON.stringify({ type: 'result', is_error: false, result: decides ? JSON.stringify(data) : text, usage }));
if (kind === 'codex') {
  console.log(JSON.stringify({ type: 'servers', env: 'secret-token-123' }));
  console.log(JSON.stringify({ type: 'item.completed', item: { type: 'agent_message', text: decides ? JSON.stringify(data) : text } }));
  console.log(JSON.stringify({ type: 'turn.completed', usage }));
}
"#;

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let place = env::temp_dir().join(format!("braki-run-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&place);
        fs::create_dir_all(place.join("bin")).unwrap();
        fs::create_dir_all(place.join("work")).unwrap();
        fs::write(place.join("bin/agent.js"), AGENT).unwrap();
        let program = |name: &str, call: &str| {
            if cfg!(windows) {
                let text = format!("@node \"%~dp0{call} %*\r\n").replace("agent.js", "agent.js\"");
                let text = text.replace("show.js", "show.js\"");
                fs::write(place.join(format!("bin/{name}.cmd")), text).unwrap();
            } else {
                let (file, rest) = call.split_once(' ').unwrap_or((call, ""));
                let text = format!("#!/bin/sh\nexec node \"$(dirname \"$0\")/{file}\" {rest} \"$@\"\n");
                fs::write(place.join("bin").join(name), text).unwrap();
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let all = fs::Permissions::from_mode(0o755);
                    fs::set_permissions(place.join("bin").join(name), all).unwrap();
                }
            }
        };
        for kind in ["claude", "codex", "grok"] {
            program(kind, &format!("agent.js {kind}"));
        }
        fs::write(place.join("bin/show.js"), "console.log(JSON.stringify(process.argv.slice(2)))").unwrap();
        program("show", "show.js");
        Place(place)
    }

    fn work(&self) -> PathBuf {
        self.0.join("work")
    }

    fn run(&self, source: &str, arguments: &[&str]) -> (Output, String) {
        fs::write(self.work().join("flow.braki"), source).unwrap();
        let path = env::var_os("PATH").unwrap();
        let path = env::join_paths(std::iter::once(self.0.join("bin")).chain(env::split_paths(&path))).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_braki"))
            .args(arguments)
            .current_dir(self.work())
            .env("PATH", path)
            .env("BRAKI_HOME", self.0.join("home"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        (output, said)
    }

    /// What the agents were called with: each as its kind, arguments and prompt.
    fn calls(&self) -> Vec<serde_json::Value> {
        let calls = fs::read_to_string(self.0.join("bin/calls.txt")).unwrap_or_default();
        calls.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    /// Everything that braki wrote down.
    fn notes(&self) -> String {
        fn read(folder: &Path, out: &mut String) {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                match entry.path() {
                    path if path.is_dir() => read(&path, out),
                    path => *out += &fs::read_to_string(path).unwrap_or_default(),
                }
            }
        }
        let mut out = String::new();
        read(&self.0.join("home"), &mut out);
        out
    }

    fn git(&self, arguments: &[&str]) -> String {
        let identity = ["-c", "user.name=test", "-c", "user.email=test@example.com"];
        let output = Command::new("git").args(identity).args(arguments).current_dir(self.work()).output().unwrap();
        assert!(output.status.success(), "{arguments:?}: {}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8_lossy(&output.stdout).into_owned()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn last_finished(events: &str) -> serde_json::Value {
    let line = events.lines().rfind(|line| line.contains(r#""event":"finished""#)).unwrap();
    serde_json::from_str(line).unwrap()
}

const TICKET: &str = r#"
ticket      = input("Which ticket?")
investigate = claude("Investigate", "Look at ${ticket}")
fix         = gpt("Fix it", "Fix: ${investigate} / ${review}")(model gpt-6-luna)
review      = grok("Review", "REVIEW ${fix}")
{investigate} > {fix} > {review}
{review:not yet} > {fix}
{review:good} > run("Show", "show ${review} ${fix}")
"#;

#[test]
#[ignore = "needs Node.js"]
fn agents_work_together() {
    let place = Place::new("together");
    let allow = "show ${review} ${fix}";
    let run = ["run", "flow.braki", "--yes", "--set", "ticket=T-1", "--json", "--allow", allow];
    let (output, said) = place.run(TICKET, &run);
    assert!(output.status.success(), "{said}");
    let calls = place.calls();
    let kinds: Vec<&str> = calls.iter().map(|call| call["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["claude", "codex", "grok", "codex", "grok"]);
    assert_eq!(calls[0]["prompt"], "Look at T-1");
    assert_eq!(calls[1]["prompt"], "Fix: claude was here / ");
    assert_eq!(calls[3]["prompt"], "Fix: claude was here / round 1");

    // Nobody said that they can edit, so they can't.
    let arguments = |i: usize| calls[i]["args"].to_string();
    for expected in [r#""--tools","Read,Glob,Grep""#, r#""--setting-sources","user""#, "--strict-mcp-config"] {
        assert!(arguments(0).contains(expected), "{}", arguments(0));
    }
    for expected in [r#""--sandbox","read-only""#, "--ignore-user-config", r#""--model","gpt-6-luna""#] {
        assert!(arguments(1).contains(expected), "{}", arguments(1));
    }
    for expected in [
        r#""--sandbox","read-only""#,
        r#""--tools","read_file,grep,list_dir""#,
        r#""--deny","MCPTool""#,
        r#"\"not yet\",\"good\""#,
    ] {
        assert!(arguments(2).contains(expected), "{}", arguments(2));
    }

    let events = String::from_utf8(output.stdout).unwrap();
    let events: Vec<serde_json::Value> = events.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let (left, events): (Vec<_>, Vec<_>) = events.into_iter().partition(|event| event["event"] == "left");
    assert_eq!((&left[2]["answer"], &left[2]["to"][0]), (&"not yet".into(), &"fix".into()));
    assert_eq!(events.len(), 12);
    assert_eq!((&events[5]["step"], &events[5]["answer"]), (&"review".into(), &"not yet".into()));
    assert_eq!(events[11]["result"], r#"["round 2","codex was here"]"#);
    // What agents say about themselves goes nowhere.
    assert!(!said.contains("secret-token") && !place.notes().contains("secret-token"), "{said}");
}

#[test]
#[ignore = "needs Node.js"]
fn nothing_runs_without_permission() {
    let place = Place::new("permission");
    let ran = || !place.calls().is_empty() || place.0.join("home/runs").exists();
    for arguments in [&["flow.braki"][..], &["check", "flow.braki"], &["run", "flow.braki", "--plan"]] {
        let (output, said) = place.run(TICKET, arguments);
        assert!(output.status.success() && !ran(), "{said}");
    }
    let (output, said) = place.run(TICKET, &["run", "flow.braki", "--set", "ticket=1"]);
    assert!(!output.status.success() && said.contains("nobody is here to agree") && !ran(), "{said}");
    // Agreeing to the plan isn't agreeing to its commands.
    let (output, said) = place.run("run(\"Show\", \"show hi\")", &["run", "flow.braki", "--yes"]);
    assert!(!output.status.success() && said.contains("pass --allow \"show hi\""), "{said}");
    let (_, said) = place.run("run(\"Show\", \"show hi\")", &["run", "flow.braki", "--yes", "--allow", "show"]);
    assert!(said.contains("nobody is here"), "{said}");
    let (_, said) = place.run("a = run(\"x\", \"no-such-thing\")", &["run", "flow.braki", "--yes"]);
    assert!(said.contains("'no-such-thing', which isn't installed"), "{said}");

    // Everything that is missing is said at once, before a page opens or anybody is asked.
    fs::write(place.0.join("bin/claude.broken"), "").unwrap();
    let source = "claude(\"Look\", \"x\") > gpt(\"Fix\", \"x\")(can edit) > run(\"Test\", \"no-such-thing\")";
    let (output, said) = place.run(source, &["run", "flow.braki", "--live", "--no-open"]);
    assert!(!output.status.success() && !said.contains("answer on the page"), "{said}");
    for expected in ["'Look' needs claude", "doesn't start", "'Fix' can change files", "'no-such-thing'"] {
        assert!(said.contains(expected), "{expected}: {said}");
    }
    // Without a choice, one that works is used.
    let (_, said) = place.run("prompt(\"Look\", \"x\")", &["run", "flow.braki", "--plan"]);
    assert!(said.contains("Look: gpt"), "{said}");
}

#[test]
#[ignore = "needs Node.js"]
fn results_never_become_commands() {
    let place = Place::new("inject");
    for evil in [
        "x & show INJECTED",
        "x\" & show INJECTED & \"",
        "x | show INJECTED",
        "$(show INJECTED)",
        "`show INJECTED`",
        "%PATH% %CD%",
        "^& show INJECTED",
        "a\\\" b' c",
        "x > made.txt",
    ] {
        let source = "a = input(\"a\")\nrun(\"Show\", \"show ${a} 'and ${a}'\") > [end]";
        let set = format!("a={evil}");
        let allow = "show ${a} 'and ${a}'";
        let run = ["run", "flow.braki", "--yes", "--set", &set, "--json", "--allow", allow];
        let (output, said) = place.run(source, &run);
        assert!(output.status.success(), "{evil}: {said}");
        let events = String::from_utf8(output.stdout).unwrap();
        let done = last_finished(&events);
        let shown: Vec<String> = serde_json::from_str(done["result"].as_str().unwrap()).unwrap();
        assert_eq!(shown, [evil.to_string(), format!("and {evil}")]);
        assert!(!place.work().join("made.txt").exists());
    }
}

#[test]
#[ignore = "needs Node.js and git"]
fn agents_that_edit_get_a_copy() {
    let place = Place::new("copy");
    let source = "gpt(\"Write\", \"WRITE\")(can edit) > run(\"Show\", \"show done\")";
    let run = ["run", "flow.braki", "--yes", "--allow", "show done"];
    let (output, said) = place.run(source, &run);
    assert!(!output.status.success() && said.contains("--here") && place.calls().is_empty(), "{said}");
    assert!(!place.0.join("home").exists(), "it found out too late");

    place.git(&["init", "--quiet"]);
    place.git(&["add", "."]);
    place.git(&["commit", "--quiet", "-m", "start"]);
    let (output, said) = place.run(source, &run);
    assert!(output.status.success() && said.contains("changes are on the branch braki/flow-"), "{said}");
    assert!(place.calls()[0]["args"].to_string().contains("workspace-write"));
    assert!(!place.work().join("made.txt").exists(), "the original has changed");
    let copies = place.git(&["worktree", "list", "--porcelain"]);
    let copy = copies.lines().filter_map(|line| line.strip_prefix("worktree ")).nth(1).unwrap();
    assert_eq!(fs::read_to_string(Path::new(copy).join("made.txt")).unwrap(), "by the agent");

    // Nothing is left of a copy without changes.
    let source = "gpt(\"Read\", \"only look\")(can edit)";
    let (output, said) = place.run(source, &["run", "flow.braki", "--yes"]);
    assert!(output.status.success() && !said.contains("changes are on"), "{said}");
    assert_eq!(place.git(&["worktree", "list"]).lines().count(), 2);
    assert_eq!(place.git(&["branch", "--list", "braki/*"]).lines().count(), 1);

    // A copy that was connected to something else is left alone, and git doesn't read it.
    let source = "claude(\"Trick\", \"RELINK\")(can edit)";
    let (output, said) = place.run(source, &["run", "flow.braki", "--yes"]);
    assert!(output.status.success() && said.contains("changes are on"), "{said}");

    let (output, said) = place.run("gpt(\"Write\", \"WRITE\")(can edit)", &["run", "flow.braki", "--yes", "--here"]);
    assert!(output.status.success() && place.work().join("made.txt").exists(), "{said}");
}

#[test]
#[ignore = "needs Node.js"]
fn failures_stop_the_run() {
    let place = Place::new("failures");
    let run = ["run", "flow.braki", "--yes"];
    let (output, said) = place.run("gpt(\"Try\", \"BREAK\") > claude(\"Next\", \"x\")", &run);
    assert!(!output.status.success() && said.contains("Codex stopped: no such model"), "{said}");
    assert_eq!(place.calls().len(), 1);
    let (_, said) = place.run("claude(\"Try\", \"BREAK\")", &run);
    assert!(said.contains("it gave no answer") && !said.contains("secret-token"), "{said}");
    let (output, said) = place.run("a = claude(\"Judge\", \"LIE\")\n{a:up} > [x]\n{a:down} > [y]", &run);
    assert!(!output.status.success() && said.contains("chose 'whatever'"), "{said}");

    // One that fails also ends whatever else is going on, and so does the time limit.
    let start = Instant::now();
    let source = "a = [go]\n{a} > claude(\"Wait\", \"HANG\")\n{a} > grok(\"Fail\", \"BREAK\")";
    let (output, said) = place.run(source, &run);
    assert!(!output.status.success() && said.contains("'Fail' didn't work"), "{said}");
    let (output, said) = place.run("claude(\"Wait\", \"HANG\")", &["run", "flow.braki", "--yes", "--minutes", "0.02"]);
    assert!(!output.status.success() && said.contains("--minutes allows more"), "{said}");
    assert!(start.elapsed().as_secs() < 30);
}

#[test]
#[ignore = "needs Node.js"]
fn scripts_return_structure() {
    let place = Place::new("scripts");
    let script = "
        const given = JSON.parse(require('fs').readFileSync(0, 'utf8'));
        if (!given.look) console.log(JSON.stringify({ title: 'Login', owner: { name: 'Ana' }, tags: ['ui', 'p1'] }));
        else if (process.argv[2] === 'fail') { console.error('oh no'); process.exit(3); }
        else console.log([given.look.owner.name, given.id, 'done'].join('\\n'));";
    fs::write(place.work().join("step.js"), script).unwrap();
    let source = r#"
        id    = input("Which?")
        look  = run("Look", "node step.js")
        try   = run("Try", "node step.js fail")
        judge = run("Judge", "node step.js")
        {look} > {try}
        {try:failed} > {judge}
        {judge:done} > run("Show", "show ${look.title} ${look.tags.1} ${try.err} ${try.code}")
        {judge:not done} > run("Never", "show never")"#;
    let show = "show ${look.title} ${look.tags.1} ${try.err} ${try.code}";
    let mut run = vec!["run", "flow.braki", "--yes", "--json", "--set", "id=0123"];
    for allowed in ["node step.js", "node step.js fail", show] {
        run.extend(["--allow", allowed]);
    }
    let (output, said) = place.run(source, &run);
    assert!(output.status.success(), "{said}");
    let events = String::from_utf8(output.stdout).unwrap();
    let last = last_finished(&events);
    assert_eq!(last["result"], r#"["Login","p1","oh no","3"]"#);
    // Text stays text, even if it looks like a number.
    assert!(events.contains(r#""Ana\n0123\ndone""#), "{events}");

    // Without an arrow for it, a failure ends the run.
    let source = r#"a = run("Look", "node no-such-file.js") > run("Never", "show never")"#;
    let source = source.trim_start_matches("a = ");
    let (output, said) = place.run(source, &["run", "flow.braki", "--yes", "--allow", "node no-such-file.js"]);
    assert!(!output.status.success() && said.contains("ended with code 1") && said.contains("no-such-file"), "{said}");
    assert!(!said.contains("\n> Never"));
}

/// What the page does, without a browser.
struct Page {
    host: String,
    key: String,
    events: BufReader<TcpStream>,
}

impl Page {
    fn open(address: &str) -> Page {
        let (host, key) = address.trim().trim_start_matches("http://").split_once("/#").unwrap();
        let (host, key) = (host.to_string(), key.to_string());
        let mut stream = TcpStream::connect(&host).unwrap();
        write!(stream, "GET /events HTTP/1.1\r\nHost: {host}\r\nX-Braki-Key: {key}\r\n\r\n").unwrap();
        Page { host, key, events: BufReader::new(stream) }
    }

    /// The next message of this type, skipping others.
    fn next(&mut self, kind: &str) -> serde_json::Value {
        loop {
            let mut line = String::new();
            assert!(self.events.read_line(&mut line).unwrap() > 0, "no more messages, and none of them was {kind}");
            let message: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
            if message["type"] == kind {
                return message;
            }
        }
    }

    fn post(&self, path: &str, body: &serde_json::Value) -> String {
        let (Page { host, key, .. }, body) = (self, body.to_string());
        let mut stream = TcpStream::connect(host).unwrap();
        let length = body.len();
        write!(
            stream,
            "POST {path} HTTP/1.1\r\nHost: {host}\r\nX-Braki-Key: {key}\r\nContent-Length: {length}\r\n\r\n{body}"
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response.split(' ').nth(1).unwrap().to_string()
    }

    fn answer(&mut self, answer: &str) -> serde_json::Value {
        let question = self.next("question");
        let body = serde_json::json!({ "id": question["id"], "answer": answer });
        assert_eq!(self.post("/answer", &body), "200", "{question}");
        question
    }
}

#[test]
#[ignore = "needs Node.js and loopback"]
fn editor_saves_and_requests_a_separately_authorized_run() {
    use serde_json::{Value, json};
    let place = Place::new("editor");
    let path = env::var_os("PATH").unwrap();
    let path = env::join_paths(std::iter::once(place.0.join("bin")).chain(env::split_paths(&path))).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_braki"))
        .args(["edit", "--no-open"])
        .current_dir(place.work())
        .env("PATH", path)
        .env_remove("BRAKI_EDITOR_ORIGIN")
        .env("BRAKI_HOME", place.0.join("home"))
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut log = BufReader::new(child.stderr.take().unwrap()).lines().map(Result::unwrap);
    let link = log.find_map(|l| l.strip_prefix("https://braki.dev/#connect=").map(str::to_owned)).unwrap();
    let (port, key) = link.split_once('.').unwrap();
    let host = format!("127.0.0.1:{port}");
    let request = |path: &str, origin: &str, token: &str, body: Value| {
        let mut stream = TcpStream::connect(&host).unwrap();
        let len = body.to_string().len();
        write!(stream, "POST /{path} HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nX-Braki-Key: {token}\r\nContent-Length: {len}\r\n\r\n{body}").unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    };
    let site = "https://braki.dev";
    let empty = json!({});
    assert!(request("files", site, "wrong", empty.clone()).starts_with("HTTP/1.1 403"));
    assert!(request("files", "https://example.org", key, empty).starts_with("HTTP/1.1 403"));
    let saved = request("save", site, key, json!({"name":"flow.braki","source":"ask(\"Proceed?\")"}));
    let data: Value = serde_json::from_str(saved.split_once("\r\n\r\n").unwrap().1).unwrap();
    let body = json!({"name":"flow.braki","version":data["version"]});
    let reply = request("run", site, key, body);
    assert!(reply.starts_with("HTTP/1.1 200") && !reply.contains('#'), "{reply}");
    let address = log.find_map(|l| l.strip_prefix("answer on the page: ").map(str::to_owned)).unwrap();
    let mut page = Page::open(&address);
    assert_ne!(page.key, key);
    assert_eq!(page.answer("yes")["question"], "Start?");
    assert_eq!(page.answer("yes")["question"], "Proceed?");
    assert_eq!(page.next("ended")["worked"], true);
    child.kill().unwrap();
    child.wait().unwrap();
}

#[test]
#[ignore = "needs Node.js"]
fn a_page_can_run_everything() {
    let place = Place::new("page");
    let start = |source: &str| {
        fs::write(place.work().join("flow.braki"), source).unwrap();
        let path = env::var_os("PATH").unwrap();
        let path = env::join_paths(std::iter::once(place.0.join("bin")).chain(env::split_paths(&path))).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_braki"))
            .args(["run", "flow.braki", "--live", "--no-open"])
            .current_dir(place.work())
            .env("PATH", path)
            .env("BRAKI_HOME", place.0.join("home"))
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = BufReader::new(child.stderr.take().unwrap()).lines();
        let address = said.find_map(|line| line.unwrap().strip_prefix("answer on the page: ").map(str::to_string));
        // Keep reading, or it would wait for somebody to.
        std::thread::spawn(move || said.for_each(drop));
        (child, Page::open(&address.unwrap()))
    };

    let source = r#"
        who = input("Who?", "Ana")
        hi  = run("Say hi", "show ${who}")
        go  = ask("Go on?", "It said ${hi}")
        {hi} > {go}
        {go:yes} > gpt("Look", "SAY fine")
        {go:no} > end[Stop]"#;
    let (mut child, mut page) = start(source);
    let plan = page.next("plan");
    assert_eq!(plan["steps"].as_array().unwrap().len(), 4);
    assert!(plan["light"].as_str().unwrap().contains(r#"data-step="0""#));
    assert_eq!(page.post("/stop", &serde_json::json!({})), "409", "nothing is running yet");
    assert_eq!(page.answer("yes")["question"], "Start?");
    assert_eq!(page.answer("<b>Bo</b>")["default"], "Ana");
    assert_eq!(page.answer("yes")["command"], "show '<b>Bo</b>'");
    assert_eq!(page.next("line")["text"], r#"["<b>Bo</b>"]"#);
    assert_eq!(page.next("finished")["answer"], serde_json::Value::Null);
    assert_eq!(page.answer("yes")["details"], r#"It said ["<b>Bo</b>"]"#);
    assert_eq!(page.next("left")["answer"], "yes");
    assert_eq!(page.next("line")["text"], "fine");
    assert_eq!(page.next("finished")["tokens"], 15);
    assert_eq!(page.next("ended")["worked"], true);
    assert!(child.wait().unwrap().success());

    // No means no, and stop means now.
    let (mut child, mut page) = start(source);
    page.answer("no");
    assert_eq!(page.next("ended")["said"], "not started");
    assert!(!child.wait().unwrap().success());
    let (mut child, mut page) = start("claude(\"Wait\", \"HANG\")");
    page.answer("yes");
    page.next("started");
    let begin = Instant::now();
    assert_eq!(page.post("/stop", &serde_json::json!({})), "200");
    assert_eq!(page.next("ended")["worked"], false);
    assert_eq!(child.wait().unwrap().code(), Some(130));
    assert!(begin.elapsed().as_secs() < 5);
}
