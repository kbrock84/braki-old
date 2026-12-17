//! How things are written for a person who has to judge them.

use std::path::Path;

use braki::workflow::Piece;

pub fn shown_text(text: &[Piece]) -> String {
    let shown = text.iter().map(|piece| match piece {
        Piece::Text(text) => text.clone(),
        Piece::Result(name) => format!("${{{name}}}"),
    });
    shown.collect()
}

/// A command as it is in the diagram, with quotes only where they matter.
pub fn shown_command(command: &[Vec<Piece>]) -> String {
    quoted(command.iter().map(|argument| shown_text(argument)))
}

pub fn quoted(arguments: impl Iterator<Item = String>) -> String {
    let quote = |argument: String| {
        let plain = !argument.is_empty() && !argument.contains(|c: char| c.is_whitespace() || "'\"|&;<>".contains(c));
        match (plain, argument.contains('\'')) {
            (true, _) => argument,
            (false, false) => format!("'{argument}'"),
            (false, true) => format!("\"{argument}\""),
        }
    };
    arguments.map(quote).collect::<Vec<_>>().join(" ")
}

/// Makes visible what could otherwise hide or fake something in a terminal: control characters, and those that turn
/// text around or take no space.
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.replace("\r\n", "\n").chars() {
        let hidden = matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}')
            || matches!(c, '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}');
        match c {
            '\n' => out.push('\n'),
            '\t' => out.push_str("    "),
            c if c.is_control() || hidden => out.extend(c.escape_unicode()),
            c => out.push(c),
        }
    }
    out
}

pub fn shown_path(path: &Path) -> String {
    let path = clean(&path.display().to_string());
    if cfg!(windows) { path.replace('/', "\\") } else { path }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_what_would_be_hidden() {
        assert_eq!(clean("ok\nline\ttab"), "ok\nline    tab");
        assert_eq!(clean("a\u{1b}[2Kb"), "a\\u{1b}[2Kb");
        assert_eq!(clean("rm\rls"), "rm\\u{d}ls");
        assert_eq!(clean("\u{202e}gnp.exe\u{200b}"), "\\u{202e}gnp.exe\\u{200b}");
        assert_eq!(clean("caf\u{e9} \u{65e5}\u{672c}"), "caf\u{e9} \u{65e5}\u{672c}");
    }
}
