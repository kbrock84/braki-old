use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

use crate::plugin::TemplateProps;

/// Draws .tsx and .jsx templates with the user's own Node and React. One helper
/// process starts with the first template and serves them all.
#[derive(Default)]
pub struct ComponentHost {
    helper: Option<Helper>,
}

struct Helper {
    process: Child,
    /// Taken on drop: closing it is what tells the helper to finish.
    requests: Option<ChildStdin>,
    answers: BufReader<ChildStdout>,
}

impl ComponentHost {
    /// Compiles a template, and returns the size it exports, if any.
    pub fn load(&mut self, file: &str) -> Result<Option<(f64, f64)>, String> {
        let size = self.ask(&json!({ "file": file }))?;
        if size.is_null() {
            return Ok(None);
        }
        let side = |i: usize| size[i].as_f64().filter(|n| *n > 0.0);
        side(0).zip(side(1)).map(Some).ok_or_else(|| "size must look like [200, 64]".to_string())
    }

    pub fn render(&mut self, file: &str, props: &TemplateProps) -> Result<String, String> {
        let html = self.ask(&json!({
            "file": file,
            "props": {
                "name": props.name,
                "type": props.kind,
                "label": props.label,
                "details": props.details,
                "fill": props.paint.fill.to_string(),
                "stroke": props.paint.stroke.to_string(),
                "text": props.paint.text.to_string(),
            },
        }))?;
        Ok(html.as_str().unwrap_or_default().to_string())
    }

    fn ask(&mut self, request: &Value) -> Result<Value, String> {
        let helper = match &mut self.helper {
            Some(helper) => helper,
            None => self.helper.insert(Helper::start()?),
        };
        let mut answer = helper.exchange(request).map_err(|e| format!("the component helper stopped: {e}"))?;
        match answer["error"].as_str() {
            Some(error) => Err(error.to_string()),
            None => Ok(answer["ok"].take()),
        }
    }
}

impl Helper {
    fn start() -> Result<Helper, String> {
        let mut process = Command::new("node")
            .args(["--input-type=commonjs", "-e", include_str!("components.js")])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("needs Node.js, which didn't start: {e}"))?;
        let requests = process.stdin.take();
        let answers = process.stdout.take().ok_or("needs Node.js, which didn't start properly")?;
        Ok(Helper { process, requests, answers: BufReader::new(answers) })
    }

    fn exchange(&mut self, request: &Value) -> std::io::Result<Value> {
        if let Some(requests) = &mut self.requests {
            writeln!(requests, "{request}")?;
            requests.flush()?;
        }
        let mut line = String::new();
        self.answers.read_line(&mut line)?;
        Ok(serde_json::from_str(&line)?)
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        drop(self.requests.take());
        let _ = self.process.wait();
    }
}
