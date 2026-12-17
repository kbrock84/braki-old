//! Opt-in connection from the web editor. Only flat .braki files are exposed.
//! A run gets its own process, origin and secret. The editor never receives
//! the address that can approve the plan, authorize scripts or answer prompts.
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::server::{Received, is_same, receive};

const LIMIT: u64 = 512 * 1024;

fn key() -> Result<String, String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn origin() -> Result<String, String> {
    let Ok(site) = env::var("BRAKI_EDITOR_ORIGIN") else { return Ok("https://braki.dev".into()) };
    if site.strip_prefix("http://127.0.0.1:").and_then(|p| p.parse::<u16>().ok()).is_none() {
        return Err("BRAKI_EDITOR_ORIGIN must be http://127.0.0.1:<port>".into());
    }
    Ok(site)
}

struct Workspace {
    folder: PathBuf,
    open: bool,
    child: Option<Child>,
    result: Option<bool>,
}

fn allowed(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".braki") else { return false };
    let device = stem.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    !stem.is_empty()
        && !stem.starts_with(['.', '-'])
        && stem.len() <= 180
        && stem.chars().all(|c| c.is_alphanumeric() || "_-. ".contains(c))
        && !matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !["COM", "LPT"].iter().any(|prefix| {
            device.strip_prefix(prefix).is_some_and(|number| {
                matches!(number, "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
            })
        })
}

fn read(path: &Path) -> Result<Option<String>, String> {
    let meta = match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result.map_err(|e| e.to_string())?,
    };
    if !meta.is_file() || meta.is_symlink() || meta.len() > LIMIT {
        return Err("choose a regular file up to 512 KiB".into());
    }
    let mut text = String::new();
    fs::File::open(path).and_then(|file| file.take(LIMIT + 1).read_to_string(&mut text)).map_err(|e| e.to_string())?;
    if text.len() > LIMIT as usize {
        return Err("file is too large".into());
    }
    Ok(Some(text))
}

fn version(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

impl Workspace {
    fn action(&mut self, path: &str, body: &Value) -> Result<Value, String> {
        if let Some(child) = &mut self.child
            && let Some(status) = child.try_wait().map_err(|e| e.to_string())?
        {
            self.result = Some(status.success());
            self.child = None;
        }
        if path == "/files" {
            let mut files = Vec::new();
            for item in fs::read_dir(&self.folder).map_err(|e| e.to_string())?.flatten() {
                let Some(name) = item.file_name().to_str().map(str::to_owned).filter(|s| allowed(s)) else { continue };
                if let Ok(Some(text)) = read(&item.path()) {
                    let hash = version(&text);
                    let changed = body["known"][&name] != hash;
                    files.push(json!({ "name":name, "version": hash, "source": changed.then_some(text) }));
                }
            }
            return Ok(json!({
                "folder":self.folder.file_name().unwrap_or_default().to_string_lossy(), "files":files,
                "running":self.child.is_some(), "result":self.result,
            }));
        }
        let name = body["name"].as_str().filter(|s| allowed(s)).ok_or("invalid diagram name")?;
        let file = self.folder.join(name);
        let previous = read(&file)?;
        if previous.as_deref().map(version).as_deref() != body["version"].as_str() {
            return Err("the file changed on disk".into());
        }
        match path {
            "/save" => {
                let source = body["source"]
                    .as_str()
                    .filter(|s| s.len() <= LIMIT as usize)
                    .ok_or("the file must be at most 512 KiB")?;
                let temp = self.folder.join(format!(".{}.tmp", key()?));
                let mut options = OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
                let mut output = options.open(&temp).map_err(|e| e.to_string())?;
                let save = || -> Result<(), String> {
                    output.write_all(source.as_bytes()).and_then(|()| output.sync_all()).map_err(|e| e.to_string())?;
                    drop(output);
                    if read(&file)? != previous {
                        return Err("the file changed on disk".into());
                    }
                    if previous.is_some() {
                        let permissions = fs::metadata(&file).map_err(|e| e.to_string())?.permissions();
                        fs::set_permissions(&temp, permissions).map_err(|e| e.to_string())?;
                        fs::rename(&temp, &file).map_err(|e| e.to_string())
                    } else {
                        // Never replace a newly created file.
                        fs::hard_link(&temp, &file).map_err(|e| e.to_string())
                    }
                };
                let result = save();
                let _ = fs::remove_file(&temp);
                result?;
                Ok(json!({"version": version(source)}))
            }
            "/run" if previous.is_some() => {
                if self.child.is_some() {
                    return Err("a run is still open".into());
                }
                let exe = env::current_exe().map_err(|e| e.to_string())?;
                let mut command = Command::new(exe);
                command.current_dir(&self.folder).args(["run", name, "--live"]).stdin(Stdio::null());
                if !self.open {
                    command.arg("--no-open");
                }
                let child = command.spawn().map_err(|e| e.to_string())?;
                self.child = Some(child);
                self.result = None;
                Ok(json!({"running": true, "opens": self.open}))
            }
            _ => Err("unknown action or missing file".into()),
        }
    }
}

struct Session {
    host: String,
    site: String,
    key: String,
    workspace: Mutex<Workspace>,
}

impl Session {
    fn respond(&self, mut stream: TcpStream) -> io::Result<()> {
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(10)))?;
        let Received { method, path, headers, body } = receive(&stream)?;
        if headers.get("host") != Some(&self.host) || headers.get("origin") != Some(&self.site) {
            return stream.write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n");
        }
        let (status, response) = if method == "OPTIONS" {
            ("204 No Content", String::new())
        } else if method != "POST" || !headers.get("x-braki-key").is_some_and(|k| is_same(k, &self.key)) {
            ("403 Forbidden", "{}".to_string())
        } else if let Ok(data) = serde_json::from_slice(&body) {
            let mut workspace = self.workspace.lock().unwrap_or_else(|broken| broken.into_inner());
            match workspace.action(&path, &data) {
                Ok(value) => ("200 OK", value.to_string()),
                Err(e) => ("409 Conflict", json!({"error":e}).to_string()),
            }
        } else {
            ("400 Bad Request", "{}".to_string())
        };
        write!(
            stream,
            "HTTP/1.1 {status}\r\nAccess-Control-Allow-Origin: {}\r\n\
            Access-Control-Allow-Headers: X-Braki-Key, Content-Type\r\nAccess-Control-Allow-Methods: POST\r\n\
            Access-Control-Max-Age: 300\r\nCache-Control: no-store\r\nContent-Type: application/json\r\n\
            X-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{response}",
            self.site
        )
    }
}

pub fn serve(folder: &Path, open: bool) -> Result<ExitCode, String> {
    let folder = folder.canonicalize().map_err(|e| e.to_string())?;
    if !folder.is_dir() {
        return Err("choose a folder for braki edit".into());
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let session = Arc::new(Session {
        host: format!("127.0.0.1:{port}"),
        site: origin()?,
        key: key()?,
        workspace: Mutex::new(Workspace { folder: folder.clone(), open, child: None, result: None }),
    });
    let address = format!("{}/#connect={port}.{}", session.site, session.key);
    eprintln!("Allowing {} to read and save .braki files in {} and request live runs.", session.site, folder.display());
    eprintln!("Keep this link private. Paste it into Connect CLI or open it here:\n{address}\nCtrl+C disconnects.");
    if open {
        let _ = super::live::show_page(&address, &super::home()?)?;
    }
    let count = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming().flatten() {
        if count.load(Ordering::Relaxed) >= 16 {
            continue;
        }
        let (session, count) = (session.clone(), count.clone());
        count.fetch_add(1, Ordering::Relaxed);
        thread::spawn(move || {
            let _ = session.respond(stream);
            count.fetch_sub(1, Ordering::Relaxed);
        });
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_diagram_basenames() {
        for name in [
            "../bad.braki",
            "x\\w.braki",
            ".secret.braki",
            "aux.braki",
            "foo:bar.braki",
            "--yes",
            "-f.braki",
            "file.js",
        ] {
            assert!(!allowed(name), "{name}");
        }
        assert!(allowed("My diagram-2.braki"));
        assert!(allowed("components.braki"));
        assert!(!allowed("COM1.braki"));
    }

    #[test]
    fn checks_versions_before_saving_or_running() {
        let folder = env::temp_dir().join(key().unwrap());
        fs::create_dir(&folder).unwrap();
        let file = folder.join("test.braki");
        let mut workspace = Workspace { folder: folder.clone(), open: false, child: None, result: None };
        let mut request = json!({"name":"test.braki","source":"[Hello]"});
        let created = workspace.action("/save", &request).unwrap();
        assert!(workspace.action("/save", &request).is_err());
        request["version"] = created["version"].clone();
        fs::write(&file, "[External]").unwrap();
        assert!(workspace.action("/save", &request).is_err());
        assert!(workspace.action("/run", &request).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "[External]");
        fs::remove_file(file).unwrap();
        fs::remove_dir(folder).unwrap();
    }
}
