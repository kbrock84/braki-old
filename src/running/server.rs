//! Serves the live page, to this computer only.
//!
//! Whoever can talk to this can approve commands, and every program and every web page on this computer can try. So:
//! - It only listens on this computer, on a port that changes each time.
//! - Everything but the empty page needs a key. The key is in the part of the address that browsers never send.
//! - Web pages elsewhere can't send that key, not even by guessing: it goes in a header that they may not set.
//! - A name that somebody points at this computer doesn't work, because the address has to be the real one.

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

const PAGE: &str = include_str!("page/index.html");
const STYLE: &str = include_str!("page/page.css");
const SCRIPT: &str = include_str!("page/page.js");

/// No scripts but the page's own, and nothing from anywhere else.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src data:; \
                      font-src data:; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Connections at the same time.
const MOST_CONNECTIONS: usize = 64;
/// The longest start of a request, and the longest answer.
const MOST_HEAD: u64 = 16 * 1024;
const MOST_BODY: usize = 1024 * 1024;
/// What is shown of one round of a step. The whole of it is in the run's folder.
const MOST_LINES: usize = 1000;
const MOST_TEXT: usize = 200_000;

type Stop = Arc<dyn Fn() + Send + Sync>;

/// Everything that happened so far, for pages that open or reload later, and the question that is open.
#[derive(Default)]
pub struct Hub {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    messages: Vec<Arc<str>>,
    /// How many lines were shown for a step's round.
    lines: HashMap<(usize, usize), usize>,
    questions: u64,
    /// The answers that are allowed, or none if any text is.
    open: Option<Option<Vec<String>>>,
    answer: Option<String>,
    stop: Option<Stop>,
    ended: bool,
    /// Pages that haven't heard everything yet.
    listening: usize,
}

impl Hub {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|broken| broken.into_inner())
    }

    pub fn send(&self, message: &Value) {
        let mut state = self.state();
        if !state.ended {
            state.messages.push(message.to_string().into());
            self.changed.notify_all();
        }
    }

    /// Something that a step said while it works.
    pub fn line(&self, step: usize, time: usize, text: &str) {
        let count = {
            let mut state = self.state();
            let count = state.lines.entry((step, time)).or_default();
            *count += 1;
            *count
        };
        match count.cmp(&MOST_LINES) {
            std::cmp::Ordering::Less => {
                self.send(&json!({ "type": "line", "step": step, "time": time, "text": shorten(text, 2000) }));
            }
            std::cmp::Ordering::Equal => {
                self.send(&json!({ "type": "line", "step": step, "time": time, "text": "..." }));
            }
            std::cmp::Ordering::Greater => {}
        }
    }

    /// Shows a question and waits for the answer, however long it takes.
    pub fn ask(&self, mut question: Value, allowed: Option<Vec<String>>) -> Result<String, String> {
        let id = {
            let mut state = self.state();
            state.questions += 1;
            (state.open, state.answer) = (Some(allowed), None);
            state.questions
        };
        question["type"] = "question".into();
        question["id"] = id.into();
        self.send(&question);
        let mut state = self.state();
        loop {
            if let Some(answer) = state.answer.take() {
                drop(state);
                self.send(&json!({ "type": "answered", "id": id }));
                return Ok(answer);
            }
            if state.ended {
                return Err("the run was stopped".to_string());
            }
            state = self.changed.wait(state).unwrap_or_else(|broken| broken.into_inner());
        }
    }

    /// Only the question that is open can be answered, only once, and only with something it allows.
    fn answer(&self, body: &Value) -> bool {
        let mut state = self.state();
        let (Some(id), Some(answer)) = (body["id"].as_u64(), body["answer"].as_str()) else { return false };
        let fits = match &state.open {
            Some(Some(allowed)) => allowed.iter().any(|known| known == answer),
            Some(None) => true,
            None => false,
        };
        if !fits || id != state.questions {
            return false;
        }
        (state.open, state.answer) = (None, Some(answer.to_string()));
        self.changed.notify_all();
        true
    }

    /// From now on, the page can stop the run.
    pub fn can_stop(&self, stop: Stop) {
        self.state().stop = Some(stop);
        let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64);
        self.send(&json!({ "type": "running", "at": at }));
    }

    /// Says how it ended, and waits until open pages know.
    pub fn end(&self, worked: bool, said: &str) {
        self.send(&json!({ "type": "ended", "worked": worked, "said": said }));
        let mut state = self.state();
        state.ended = true;
        self.changed.notify_all();
        let start = Instant::now();
        while state.listening > 0 && start.elapsed() < Duration::from_secs(2) {
            let wait = self.changed.wait_timeout(state, Duration::from_millis(100));
            state = wait.unwrap_or_else(|broken| broken.into_inner()).0;
        }
    }

    /// Sends everything there is, and whatever comes, until the run is over or the page is closed.
    fn tell(&self, stream: &mut TcpStream) -> io::Result<()> {
        let mut told = 0;
        loop {
            let (messages, ended) = {
                let mut state = self.state();
                if state.messages.len() == told && !state.ended {
                    let wait = self.changed.wait_timeout(state, Duration::from_secs(5));
                    state = wait.unwrap_or_else(|broken| broken.into_inner()).0;
                }
                (state.messages[told..].to_vec(), state.ended)
            };
            told += messages.len();
            // An empty line finds out whether the page is still there.
            let text = messages.iter().map(|message| format!("{message}\n")).collect::<String>();
            stream.write_all(if text.is_empty() { b"\n" } else { text.as_bytes() })?;
            if ended {
                return stream.flush();
            }
        }
    }
}

/// Cuts text that is too long for a page.
pub fn shorten(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.to_string(),
    }
}

pub fn shorten_result(text: &str) -> String {
    shorten(text, MOST_TEXT)
}

/// Starts listening, and returns the address to open.
pub fn serve(hub: Arc<Hub>) -> Result<String, String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| format!("can't start the page: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("can't make a key: {e}"))?;
    let key: Arc<str> = bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>().into();
    let address = format!("http://127.0.0.1:{port}/#{key}");
    let connections = Arc::new(AtomicUsize::new(0));
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (hub, key, connections) = (hub.clone(), key.clone(), connections.clone());
            if connections.fetch_add(1, Ordering::SeqCst) >= MOST_CONNECTIONS {
                connections.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            thread::spawn(move || {
                let _ = respond(stream, &hub, &key, port);
                connections.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    Ok(address)
}

pub(super) struct Received {
    pub method: String,
    pub path: String,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

pub(super) fn receive(stream: &TcpStream) -> io::Result<Received> {
    let odd = || io::Error::from(io::ErrorKind::InvalidData);
    let mut reader = BufReader::new(stream);
    let mut head = reader.by_ref().take(MOST_HEAD);
    let mut line = || {
        let mut line = String::new();
        head.read_line(&mut line)?;
        match line.strip_suffix('\n') {
            Some(line) => Ok(line.trim_end_matches('\r').to_string()),
            None => Err(odd()),
        }
    };
    let first = line()?;
    let mut words = first.split(' ');
    let (method, path) = (words.next().unwrap_or_default().to_string(), words.next().ok_or_else(odd)?.to_string());
    let mut headers = HashMap::new();
    loop {
        let line = line()?;
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(':').ok_or_else(odd)?;
        // Two of the same could be read in two ways.
        if headers.insert(name.to_lowercase(), value.trim().to_string()).is_some() {
            return Err(odd());
        }
    }
    let length = headers.get("content-length").map_or(Ok(0), |length| length.parse().map_err(|_| odd()))?;
    if length > MOST_BODY || headers.contains_key("transfer-encoding") {
        return Err(odd());
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    Ok(Received { method, path, headers, body })
}

fn respond(mut stream: TcpStream, hub: &Hub, key: &str, port: u16) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let Received { method, path, headers, body } = receive(&stream)?;
    let header = |name: &str| headers.get(name).map(String::as_str);

    let host = header("host").unwrap_or_default();
    if host != format!("127.0.0.1:{port}") || header("origin").is_some_and(|from| from != format!("http://{host}")) {
        return send(&mut stream, "403 Forbidden", "text/plain", "");
    }
    let file = match (method.as_str(), path.as_str()) {
        ("GET", "/") => Some(("text/html", PAGE)),
        ("GET", "/page.css") => Some(("text/css", STYLE)),
        ("GET", "/page.js") => Some(("text/javascript", SCRIPT)),
        _ => None,
    };
    if let Some((kind, text)) = file {
        return send(&mut stream, "200 OK", kind, text);
    }
    if !is_same(header("x-braki-key").unwrap_or_default(), key) {
        return send(&mut stream, "403 Forbidden", "text/plain", "");
    }
    match (method.as_str(), path.as_str()) {
        ("GET", "/events") => {
            stream.write_all(head("200 OK", "application/x-ndjson", None).as_bytes())?;
            hub.state().listening += 1;
            let told = hub.tell(&mut stream);
            hub.state().listening -= 1;
            hub.changed.notify_all();
            told
        }
        ("POST", "/answer") => {
            let taken = serde_json::from_slice(&body).is_ok_and(|body| hub.answer(&body));
            send(&mut stream, if taken { "200 OK" } else { "409 Conflict" }, "text/plain", "")
        }
        ("POST", "/stop") => {
            let stop = hub.state().stop.clone();
            send(&mut stream, if stop.is_some() { "200 OK" } else { "409 Conflict" }, "text/plain", "")?;
            drop(stream);
            if let Some(stop) = stop {
                stop();
            }
            Ok(())
        }
        _ => send(&mut stream, "404 Not Found", "text/plain", ""),
    }
}

/// Takes as long for a wrong key as for the right one, so that time doesn't give it away.
pub(super) fn is_same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |odd, (a, b)| odd | (a ^ b)) == 0
}

fn head(status: &str, kind: &str, length: Option<usize>) -> String {
    let length = length.map(|length| format!("Content-Length: {length}\r\n")).unwrap_or_default();
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\n{length}Connection: close\r\n\
         Cache-Control: no-store\r\nContent-Security-Policy: {POLICY}\r\nX-Content-Type-Options: nosniff\r\n\
         X-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Opener-Policy: same-origin\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\n\r\n"
    )
}

fn send(stream: &mut TcpStream, status: &str, kind: &str, text: &str) -> io::Result<()> {
    stream.write_all((head(status, kind, Some(text.len())) + text).as_bytes())?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends this as it is, and returns the whole response.
    fn raw(address: &str, request: &str) -> String {
        let host = address.trim_start_matches("http://").split('/').next().unwrap();
        let mut stream = TcpStream::connect(host).unwrap();
        stream.write_all(request.replace("HOST", host).as_bytes()).unwrap();
        let mut response = String::new();
        let _ = stream.read_to_string(&mut response);
        response
    }

    fn post(address: &str, path: &str, headers: &str, body: &str) -> String {
        let length = body.len();
        raw(address, &format!("POST {path} HTTP/1.1\r\nHost: HOST\r\n{headers}Content-Length: {length}\r\n\r\n{body}"))
    }

    fn status(response: &str) -> &str {
        response.split(' ').nth(1).unwrap_or("none")
    }

    fn with_question(allowed: &[&str]) -> (Arc<Hub>, String, String, thread::JoinHandle<Result<String, String>>) {
        let hub = Arc::new(Hub::default());
        let address = serve(hub.clone()).unwrap();
        let key = format!("X-Braki-Key: {}\r\n", address.split('#').nth(1).unwrap());
        let allowed = allowed.iter().map(|answer| answer.to_string()).collect();
        let asking = hub.clone();
        let waiting = thread::spawn(move || asking.ask(json!({ "title": "Well?" }), Some(allowed)));
        while hub.state().messages.is_empty() {
            thread::sleep(Duration::from_millis(1));
        }
        (hub, address, key, waiting)
    }

    #[test]
    fn only_the_page_can_answer() {
        let (_, address, key, waiting) = with_question(&["yes", "no"]);
        let yes = r#"{"id":1,"answer":"yes"}"#;
        let wrong = format!("X-Braki-Key: {}\r\n", "0".repeat(64));
        for (headers, body, expected) in [
            ("", yes, "403"),
            (wrong.as_str(), yes, "403"),
            ("X-Braki-Key: \r\n", yes, "403"),
            (&format!("{key}Origin: https://example.com\r\n"), yes, "403"),
            (&format!("{key}Origin: null\r\n"), yes, "403"),
            (&key, r#"{"id":2,"answer":"yes"}"#, "409"),
            (&key, r#"{"id":1,"answer":"always"}"#, "409"),
            (&key, "not json", "409"),
            // Twice the same header.
            (&format!("{key}{key}"), yes, "none"),
        ] {
            assert_eq!(status(&post(&address, "/answer", headers, body)), expected, "{headers}{body}");
        }
        // Somebody else's name for this computer.
        let named = format!("GET /events HTTP/1.1\r\nHost: evil.example\r\n{key}\r\n");
        assert_eq!(status(&raw(&address, &named)), "403");
        assert_eq!(status(&raw(&address, "GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n")), "403");
        assert!(!waiting.is_finished());
        assert_eq!(status(&post(&address, "/answer", &key, yes)), "200");
        assert_eq!(waiting.join().unwrap().unwrap(), "yes");
        assert_eq!(status(&post(&address, "/answer", &key, yes)), "409", "it was answered already");
    }

    #[test]
    fn the_page_says_nothing_without_the_key() {
        let (hub, address, key, waiting) = with_question(&["yes"]);
        for path in ["/", "/page.js", "/page.css"] {
            let response = raw(&address, &format!("GET {path} HTTP/1.1\r\nHost: HOST\r\n\r\n"));
            assert_eq!(status(&response), "200");
            assert!(!response.contains("Well?") && !response.contains(address.split('#').nth(1).unwrap()));
            assert!(response.contains("script-src 'self'") && response.contains("X-Frame-Options: DENY"));
        }
        assert_eq!(status(&raw(&address, "GET /events HTTP/1.1\r\nHost: HOST\r\n\r\n")), "403");
        assert_eq!(status(&raw(&address, &format!("GET /../key HTTP/1.1\r\nHost: HOST\r\n{key}\r\n"))), "404");
        // Whoever comes late still hears everything.
        hub.end(true, "done");
        let response = raw(&address, &format!("GET /events HTTP/1.1\r\nHost: HOST\r\n{key}\r\n"));
        assert!(response.contains("Well?") && response.contains(r#""said":"done""#), "{response}");
        assert!(waiting.join().unwrap().is_err(), "the run is over, so nobody waits for an answer");
    }

    #[test]
    fn long_output_is_cut() {
        let hub = Hub::default();
        for _ in 0..MOST_LINES * 2 {
            hub.line(0, 1, &"x".repeat(5000));
        }
        assert_eq!(hub.state().messages.len(), MOST_LINES);
        assert!(hub.state().messages.iter().all(|message| message.len() < 2100));
    }
}
