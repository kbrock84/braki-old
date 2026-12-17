//! Runs other programs, with a time limit, and without leaving any behind.

use std::env;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

/// The most that is kept of what a program prints.
const MOST: usize = 10 * 1024 * 1024;

pub struct Output {
    /// Missing if it was killed.
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}

/// Gets each line as it is printed, and whether it was printed as an error.
pub(super) type Seen = Arc<dyn Fn(&str, bool) + Send + Sync>;

/// Every program that is running now, so that all of them can be ended.
#[derive(Default)]
pub struct Processes {
    running: Mutex<Vec<u32>>,
    stopped: AtomicBool,
}

impl Processes {
    /// Ends everything that runs, and whatever it started. Nothing new can start afterwards.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        for id in self.list().drain(..) {
            end(id);
        }
    }

    fn list(&self) -> std::sync::MutexGuard<'_, Vec<u32>> {
        self.running.lock().unwrap_or_else(|broken| broken.into_inner())
    }

    pub(super) fn run(
        &self,
        mut command: Command,
        input: String,
        limit: Duration,
        seen: Option<Seen>,
    ) -> Result<Output, String> {
        let program = command.get_program().to_string_lossy().into_owned();
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = {
            // Holding the list means that `stop` can't miss one that is just starting.
            let mut running = self.list();
            if self.stopped.load(Ordering::SeqCst) {
                return Err("the run was stopped".to_string());
            }
            let child = command.spawn().map_err(|e| {
                let long = command.get_args().any(|a| a.len() > 8000 || a.to_string_lossy().contains('\n'));
                let hint = "\na result that is long or has several lines may not fit in an argument; a script can read it from stdin";
                format!("can't start {program}: {e}{}", if long { hint } else { "" })
            })?;
            running.push(child.id());
            child
        };
        let id = child.id();
        if let Some(mut stdin) = child.stdin.take() {
            // Many programs never read this, which must not hold anything up.
            thread::spawn(move || stdin.write_all(input.as_bytes()));
        }
        let (out, err) = (collect(child.stdout.take(), seen.clone(), false), collect(child.stderr.take(), seen, true));
        let code = self.wait(&mut child, limit);
        self.list().retain(|running| *running != id);
        // Something it left running in the background may keep these open, so take what has arrived by then.
        let until = Instant::now() + Duration::from_secs(1);
        let text = |(kept, finished): Collected| {
            let _ = finished.recv_timeout(until.saturating_duration_since(Instant::now()));
            let kept = kept.lock().unwrap_or_else(|broken| broken.into_inner());
            String::from_utf8_lossy(&kept).into_owned()
        };
        let (out, err) = (text(out), text(err));
        Ok(Output { code: code?, out, err })
    }

    fn wait(&self, child: &mut Child, limit: Duration) -> Result<Option<i32>, String> {
        let start = Instant::now();
        let mut pause = Duration::from_millis(5);
        loop {
            let status = child.try_wait().map_err(|e| e.to_string())?;
            if self.stopped.load(Ordering::SeqCst) {
                return Err("the run was stopped".to_string());
            }
            if let Some(status) = status {
                return Ok(status.code());
            }
            if start.elapsed() > limit {
                end(child.id());
                let _ = child.kill();
                let _ = child.wait();
                let minutes = limit.as_secs_f64() / 60.0;
                return Err(format!("it took longer than {minutes} minutes; --minutes allows more"));
            }
            thread::sleep(pause);
            pause = (pause * 2).min(Duration::from_millis(100));
        }
    }
}

/// Ends a program and everything it started.
fn end(id: u32) {
    let mut command = if cfg!(windows) {
        let system = env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
        let mut command = Command::new(Path::new(&system).join("System32").join("taskkill.exe"));
        command.args(["/T", "/F", "/PID", &id.to_string()]);
        command
    } else {
        let mut command = Command::new("/bin/kill");
        command.args(["-KILL", "--", &format!("-{id}")]);
        command
    };
    let _ = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

/// What has been printed so far, and a sign once there won't be more.
type Collected = (Arc<Mutex<Vec<u8>>>, mpsc::Receiver<()>);

fn collect(from: Option<impl Read + Send + 'static>, seen: Option<Seen>, is_error: bool) -> Collected {
    let (sender, receiver) = mpsc::channel();
    let kept = Arc::new(Mutex::new(Vec::new()));
    let keep = kept.clone();
    thread::spawn(move || {
        let Some(mut from) = from else { return };
        let (mut chunk, mut line) = (vec![0; 64 * 1024], Vec::new());
        // Keep reading even when there is too much, or the program would wait forever for somebody to.
        while let Ok(size @ 1..) = from.read(&mut chunk) {
            let kept = {
                let mut kept = keep.lock().unwrap_or_else(|broken| broken.into_inner());
                let room = size.min(MOST - kept.len());
                kept.extend(&chunk[..room]);
                &chunk[..room]
            };
            let Some(seen) = &seen else { continue };
            for part in kept.split_inclusive(|byte| *byte == b'\n') {
                line.extend(part);
                if part.ends_with(b"\n") {
                    seen(String::from_utf8_lossy(&line).trim_end(), is_error);
                    line.clear();
                }
            }
        }
        let _ = sender.send(());
    });
    (kept, receiver)
}

/// Finds a program the way a terminal would, but never in the current folder: somebody else's files may be there.
/// On Windows, this also finds programs such as npm, which are really `.cmd` files.
pub fn find_program(name: &str, folder: &Path) -> Option<PathBuf> {
    let endings: &[&str] = if cfg!(windows) { &[".exe", ".com", ".cmd", ".bat"] } else { &[""] };
    let with_ending = |path: PathBuf| {
        let lower = name.to_lowercase();
        let has_ending = endings.iter().any(|ending| !ending.is_empty() && lower.ends_with(ending));
        if has_ending {
            return Some(path).filter(|path| path.is_file());
        }
        let ended = endings.iter().map(|ending| {
            let mut path = path.clone().into_os_string();
            path.push(ending);
            PathBuf::from(path)
        });
        ended.into_iter().find(|path| path.is_file())
    };
    if name.contains('/') || (cfg!(windows) && name.contains(['\\', ':'])) {
        return with_ending(folder.join(name));
    }
    let path = env::var_os("PATH")?;
    env::split_paths(&path).filter(|entry| entry.is_absolute()).find_map(|entry| with_ending(entry.join(name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs Node.js"]
    fn keeps_output_when_something_stays_behind() {
        let mut command = Command::new(find_program("node", Path::new(".")).unwrap());
        // The second one keeps stdout open long after the first has ended.
        let code = "console.log('said');
            const stay = ['-e', 'setTimeout(() => {}, 4000)'];
            require('child_process').spawn(process.execPath, stay, { detached: true, stdio: ['ignore', 1, 2] }).unref()";
        command.args(["-e", code]);
        let start = Instant::now();
        let output = Processes::default().run(command, String::new(), Duration::from_secs(20), None).unwrap();
        assert_eq!((output.code, output.out.trim()), (Some(0), "said"));
        assert!(start.elapsed() < Duration::from_secs(3), "it waited for the one that stayed");
    }
}
