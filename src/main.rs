mod running;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, fs, io, thread};

use braki::workflow::Agent;
use braki::{Diagnostic, FileOpener, Format, GUIDE, Options, plan, render};
use lexopt::prelude::*;
use running::{Pictures, Settings};

const USAGE: &str = "braki - diagrams from brackets

  braki <file.braki>           draw it to <file>.svg
  braki <file.braki> -o x.html draw it to a named .svg or .html file
  braki check <file.braki>     report mistakes without writing anything
  braki edit [folder]          connect this folder's .braki files to the editor at braki.dev
  braki run <file.braki>       run its steps, after showing you what they do
  braki guide                  print the language guide, e.g. for an LLM's prompt

Use - as the file to read from stdin, and -o - to write to stdout.

  -o, --output <file>   where to write; the extension picks SVG or HTML
  -f, --format <format> svg or html, when the extension doesn't say
      --theme <theme>   light or dark, unless the diagram chooses
      --root <folder>   folder that open() and use() may read from (default: the diagram's own)
      --allow-code      let open() run .tsx and .jsx templates, using your Node.js

When running:
      --live            show it on a page in your browser, and answer there
      --no-open         print the address instead of opening it (also for edit)
      --plan            only show what would run
      --set name=value  answer an input or a question, instead of being asked
      --agent <name>    claude, gpt or grok, for steps that say prompt
      --here            let agents that can edit change this folder, not a copy of the repository
      --minutes <n>     the most time for one step (default: 30)
      --tokens <n>      start no more agents after this many (default: 5000000)
      --yes             start without asking; commands are still asked about
      --allow <command> don't ask about this command, written as in the diagram
      --json            print what happens as JSON, one event on each line

  -h, --help
  -V, --version
";

/// Nested groups are followed recursively, so deep ones need more than the default stack.
const STACK: usize = 512 * 1024 * 1024;

fn main() -> ExitCode {
    let worker = thread::Builder::new().stack_size(STACK).spawn(run);
    match worker.map(|worker| worker.join()) {
        Ok(Ok(Ok(code))) => code,
        Ok(Ok(Err(message))) => {
            eprintln!("braki: {message}");
            ExitCode::from(2)
        }
        // The panic message has already been printed.
        Ok(Err(_)) => ExitCode::from(101),
        Err(e) => {
            eprintln!("braki: {e}");
            ExitCode::from(2)
        }
    }
}

#[derive(Default)]
struct Arguments {
    words: Vec<String>,
    output: Option<String>,
    format: Option<Format>,
    dark: bool,
    root: Option<PathBuf>,
    allow_code: bool,
    agent: Option<Agent>,
    settings: Settings,
    help: bool,
    version: bool,
}

fn read_arguments() -> Result<Arguments, lexopt::Error> {
    let mut arguments = Arguments::default();
    let mut parser = lexopt::Parser::from_env();
    while let Some(argument) = parser.next()? {
        match argument {
            Value(word) => arguments.words.push(word.string()?),
            Short('o') | Long("output") => arguments.output = Some(parser.value()?.string()?),
            Short('f') | Long("format") => {
                arguments.format = Some(match parser.value()?.string()?.as_str() {
                    "svg" => Format::Svg,
                    "html" => Format::Html,
                    other => return Err(format!("unknown format '{other}'").into()),
                });
            }
            Long("theme") => {
                arguments.dark = match parser.value()?.string()?.as_str() {
                    "light" => false,
                    "dark" => true,
                    other => return Err(format!("unknown theme '{other}'").into()),
                };
            }
            Long("root") => arguments.root = Some(parser.value()?.into()),
            Long("allow-code") => arguments.allow_code = true,
            Long("live") => arguments.settings.live = true,
            Long("no-open") => arguments.settings.open = false,
            Long("plan") => arguments.settings.show_only = true,
            Long("yes") => arguments.settings.yes = true,
            Long("here") => arguments.settings.here = true,
            Long("json") => arguments.settings.json = true,
            Long("allow") => arguments.settings.allow.push(parser.value()?.string()?),
            Long("set") => {
                let pair = parser.value()?.string()?;
                let (name, value) = pair.split_once('=').ok_or("--set needs name=value")?;
                arguments.settings.set.insert(name.trim().to_string(), value.to_string());
            }
            Long("agent") => {
                let name = parser.value()?.string()?;
                let agent = Agent::ALL.into_iter().find(|agent| agent.name() == name);
                arguments.agent =
                    Some(agent.ok_or_else(|| format!("unknown agent '{name}': use claude, gpt or grok"))?);
            }
            Long("minutes") => {
                let minutes: f64 = parser.value()?.parse()?;
                if !(minutes > 0.0 && minutes <= 10_000.0) {
                    return Err("--minutes needs a number above 0".into());
                }
                arguments.settings.minutes = minutes;
            }
            Long("tokens") => arguments.settings.tokens = parser.value()?.parse()?,
            Short('h') | Long("help") => arguments.help = true,
            Short('V') | Long("version") => arguments.version = true,
            _ => return Err(argument.unexpected()),
        }
    }
    Ok(arguments)
}

fn run() -> Result<ExitCode, String> {
    let arguments = read_arguments().map_err(|e| format!("{e}\nrun braki --help for usage"))?;
    if arguments.help || arguments.version {
        print(if arguments.help { USAGE } else { concat!("braki ", env!("CARGO_PKG_VERSION"), "\n") })?;
        return Ok(ExitCode::SUCCESS);
    }
    let words: Vec<&str> = arguments.words.iter().map(String::as_str).collect();
    let (checking, running, input) = match words[..] {
        [] => {
            eprint!("{USAGE}");
            return Ok(ExitCode::from(2));
        }
        ["guide"] => {
            print(GUIDE)?;
            return Ok(ExitCode::SUCCESS);
        }
        ["edit"] => return running::editor::serve(Path::new("."), arguments.settings.open),
        ["edit", folder] => return running::editor::serve(Path::new(folder), arguments.settings.open),
        ["check"] => return Err("which file should be checked?".to_string()),
        ["run"] => return Err("which file should be run?".to_string()),
        ["check", input] => (true, false, input),
        ["run", "-"] => return Err("a run needs a file, because you may have to answer questions".to_string()),
        ["run", input] => (false, true, input),
        [input] => (false, false, input),
        [_, extra, ..] => return Err(format!("unexpected argument '{extra}'\nrun braki --help for usage")),
    };

    let here = env::current_dir().map_err(|e| e.to_string())?;
    let from_stdin = input == "-";
    let path = here.join(if from_stdin { "stdin" } else { input });
    let source = if from_stdin {
        let mut text = String::new();
        io::stdin().read_to_string(&mut text).map(|_| text)
    } else {
        fs::read_to_string(&path)
    }
    .map_err(|e| format!("can't read {input}: {e}"))?;

    let output = arguments.output.as_deref();
    let names_html = output.is_some_and(|o| o.to_lowercase().ends_with(".html"));
    let format = arguments.format.unwrap_or(if names_html { Format::Html } else { Format::Svg });
    let folder = path.parent().unwrap_or(&here);
    let root = arguments.root.as_ref().map_or(folder.to_path_buf(), |root| here.join(root));
    let files = FileOpener::new(root, arguments.allow_code);
    let mut options = Options {
        format,
        name: path.to_string_lossy().into_owned(),
        dark: arguments.dark,
        open: Box::new(|path, from| files.open(path, from)),
        ..Options::default()
    };
    if running {
        let agent = arguments.agent.unwrap_or_else(|| running::usual_agent(&here));
        let planned = plan(&source, &options, agent);
        show(planned.diagnostics, &here);
        let Some(plan) = planned.plan else { return Ok(ExitCode::FAILURE) };
        let mut pictures = None;
        if arguments.settings.live && !arguments.settings.show_only {
            (options.format, options.marks) = (Format::Svg, true);
            let mut draw = |dark| {
                options.dark = dark;
                render(&source, &options)
            };
            let (light, dark) = (draw(false), draw(true));
            let (Some(light), Some(dark)) = (light.output, dark.output) else {
                show(light.diagnostics, &here);
                return Ok(ExitCode::FAILURE);
            };
            pictures = Some(Pictures { light, dark });
        }
        return running::start(&plan, &path, &here, arguments.settings, pictures);
    }
    let mut result = render(&source, &options);
    if checking {
        let planned = plan(&source, &options, Agent::Claude);
        let known: Vec<String> = result.diagnostics.iter().map(Diagnostic::to_string).collect();
        if planned.has_steps {
            result.output = result.output.filter(|_| planned.plan.is_some());
            let more = planned.diagnostics.into_iter().filter(|d| !known.contains(&d.to_string()));
            result.diagnostics.extend(more);
        }
    }
    show(result.diagnostics, &here);
    let Some(drawing) = result.output else { return Ok(ExitCode::FAILURE) };
    if checking {
        eprintln!("ok");
        return Ok(ExitCode::SUCCESS);
    }
    let extension = if format == Format::Html { "html" } else { "svg" };
    let target = match output {
        Some(target) => PathBuf::from(target),
        None if from_stdin => PathBuf::from("-"),
        None => Path::new(input).with_extension(extension),
    };
    if target == Path::new("-") {
        print(&drawing)?;
    } else {
        fs::write(&target, drawing).map_err(|e| format!("can't write {}: {e}", target.display()))?;
        eprintln!("wrote {}", target.display());
    }
    Ok(ExitCode::SUCCESS)
}

fn show(diagnostics: Vec<Diagnostic>, here: &Path) {
    for mut diagnostic in diagnostics {
        if let Ok(short) = Path::new(&diagnostic.file).strip_prefix(here) {
            diagnostic.file = short.display().to_string();
        }
        eprintln!("{diagnostic}\n");
    }
}

/// Unlike `print!`, doesn't panic when the reader has gone away, as in `braki guide | head`.
fn print(text: &str) -> Result<(), String> {
    match io::stdout().write_all(text.as_bytes()) {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => Err(e.to_string()),
        _ => Ok(()),
    }
}
