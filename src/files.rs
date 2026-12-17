use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::components::ComponentHost;
use crate::diagnostics::Source;
use crate::looks;
use crate::plugin::{Language, Markup, Template, TemplateProps};
use crate::render::escape;

/// Reads templates and kits from disk, relative to the file that mentions them.
pub struct FileOpener {
    root: PathBuf,
    allow_code: bool,
    components: Rc<RefCell<ComponentHost>>,
}

impl FileOpener {
    /// Files outside `root` can't be opened. `allow_code` lets .tsx and .jsx
    /// templates run; they are programs with full access to this machine.
    pub fn new(root: impl Into<PathBuf>, allow_code: bool) -> FileOpener {
        FileOpener { root: root.into(), allow_code, components: Rc::default() }
    }

    pub fn open(&self, path: &str, from: &Source) -> Result<Template, String> {
        let folder = Path::new(&from.name).parent().unwrap_or(Path::new(""));
        let file = self.locate(&folder.join(path), path)?;
        let name = file.to_string_lossy().into_owned();
        let read = || fs::read_to_string(&file).map_err(|e| format!("can't read {path}: {e}"));
        let extension = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        match extension.as_str() {
            "braki" => Ok(Template::Braki(Source { name, text: read()? })),
            "html" => Ok(html_template(&read()?)),
            "svg" => svg_template(&read()?).ok_or_else(|| format!("{path} doesn't contain an <svg> element")),
            "png" | "jpg" | "jpeg" | "gif" | "webp" => {
                let bytes = fs::read(&file).map_err(|e| format!("can't read {path}: {e}"))?;
                let subtype = if extension == "jpg" { "jpeg" } else { &extension };
                Ok(image_template(subtype, &bytes))
            }
            "tsx" | "jsx" if !self.allow_code => Err(format!("{path} is a program; pass --allow-code if you trust it")),
            "tsx" | "jsx" => self.component_template(name, path),
            _ => Err(format!("can't open {path}: use .braki, .html, .svg, .tsx, .jsx or an image")),
        }
    }

    /// Follows links before checking, so a link inside the root can't point out of it.
    fn locate(&self, file: &Path, path: &str) -> Result<PathBuf, String> {
        let wanted: PathBuf = file.components().collect();
        let real =
            fs::canonicalize(file).map_err(|_| format!("can't find {path} (looked for {})", wanted.display()))?;
        let root = fs::canonicalize(&self.root).map_err(|e| format!("can't use {}: {e}", self.root.display()))?;
        if !real.starts_with(&root) {
            let root = plain(&root);
            return Err(format!("{path} is outside {}; pass --root to allow a wider folder", root.display()));
        }
        Ok(plain(&real))
    }

    fn component_template(&self, file: String, path: &str) -> Result<Template, String> {
        let size = self.components.borrow_mut().load(&file).map_err(|e| format!("{path}: {e}"))?;
        let host = self.components.clone();
        let path = path.to_string();
        Ok(Template::Markup(Markup {
            language: Language::Html,
            size,
            shows_label: true,
            render: Box::new(move |props| host.borrow_mut().render(&file, props).map_err(|e| format!("{path}: {e}"))),
        }))
    }
}

/// Windows canonical paths start with `\\?\`, which other programs and people stumble over.
fn plain(path: &Path) -> PathBuf {
    match path.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
        Some(short) if short.as_bytes().get(1) == Some(&b':') => PathBuf::from(short),
        _ => path.to_path_buf(),
    }
}

/// Fills `${label}`, `${details}`, `${name}`, `${type}`, `${fill}`, `${stroke}` and `${text}`; anything else is left alone.
fn fill(markup: &str, props: &TemplateProps, line_break: &str) -> String {
    let mut out = String::new();
    let mut rest = markup;
    while let Some(start) = rest.find("${") {
        let (before, from) = rest.split_at(start);
        out += before;
        let end = from.find('}').map_or(from.len(), |i| i + 1);
        let value = match from[2..].split('}').next().unwrap_or("").trim() {
            "label" => Some(escape(props.label).replace('\n', line_break)),
            "details" => Some(props.details.iter().map(|d| escape(d)).collect::<Vec<_>>().join(line_break)),
            "name" => Some(props.name.to_string()),
            "type" => Some(props.kind.to_string()),
            "fill" => Some(props.paint.fill.to_string()),
            "stroke" => Some(props.paint.stroke.to_string()),
            "text" => Some(props.paint.text.to_string()),
            _ => None,
        };
        match value {
            Some(value) => {
                out += &value;
                rest = &from[end..];
            }
            None => {
                out += "${";
                rest = &from[2..];
            }
        }
    }
    out + rest
}

fn markup_template(language: Language, markup: String, size: Option<(f64, f64)>, line_break: &'static str) -> Template {
    let shows_label =
        markup.split("${").skip(1).any(|after| after.split('}').next().is_some_and(|k| k.trim() == "label"));
    let render = Box::new(move |props: &TemplateProps| Ok(fill(&markup, props, line_break)));
    Template::Markup(Markup { language, size, shows_label, render })
}

fn html_template(html: &str) -> Template {
    let size = attribute(html, "data-size").and_then(looks::size);
    markup_template(Language::Html, to_xml(html).trim().to_string(), size, "<br/>")
}

/// Standalone SVG files are XML, which has no doctype there, no `&nbsp;` and no unclosed `<br>`.
fn to_xml(html: &str) -> String {
    const VOID: [&str; 12] =
        ["area", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"];
    let mut out = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        let (before, tag) = rest.split_at(start);
        out += before;
        let name: String = tag[1..].chars().take_while(char::is_ascii_alphanumeric).collect();
        let is_void = VOID.contains(&name.to_lowercase().as_str());
        let is_doctype = tag.get(..9).is_some_and(|t| t.eq_ignore_ascii_case("<!doctype"));
        match tag_end(tag) {
            Some(end) if is_void => {
                out += tag[..end].trim_end().trim_end_matches('/').trim_end();
                out += "/>";
                rest = &tag[end + 1..];
            }
            Some(end) if is_doctype => rest = &tag[end + 1..],
            _ => {
                out.push('<');
                rest = &tag[1..];
            }
        }
    }
    (out + rest).replace("&nbsp;", "&#160;")
}

/// Where the `>` of a tag is, skipping any inside quotes.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in tag.char_indices() {
        match (quote, c) {
            (None, '>') => return Some(i),
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if q == c => quote = None,
            _ => {}
        }
    }
    None
}

/// The first value given to an attribute in some markup.
fn attribute<'a>(markup: &'a str, name: &str) -> Option<&'a str> {
    markup.match_indices(name).find_map(|(i, _)| {
        let standalone = markup[..i].ends_with(|c: char| c.is_whitespace());
        let value = markup[i + name.len()..].strip_prefix('=').filter(|_| standalone)?;
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        value[1..].split(quote).next()
    })
}

fn svg_template(file: &str) -> Option<Template> {
    let start =
        file.match_indices("<svg").map(|(i, _)| i).find(|i| file[i + 4..].starts_with(['>', ' ', '\t', '\r', '\n']))?;
    let end = file.rfind("</svg>").filter(|end| *end > start)? + "</svg>".len();
    let markup = &file[start..end];
    let tag = &markup[..tag_end(markup)?];
    let view_box: Vec<f64> = attribute(tag, "viewBox")
        .map(|v| v.split([' ', ',', '\n', '\t']).filter_map(|n| n.parse().ok()).collect())
        .unwrap_or_default();
    // Percentages say nothing about the real size, so only plain numbers and px count.
    let side = |name: &str, i: usize| -> Option<f64> {
        let pixels = attribute(tag, name).and_then(|v| v.trim_end_matches("px").parse().ok());
        pixels.or(view_box.get(i).copied()).filter(|n| n.is_finite() && *n > 0.0)
    };
    let size = side("width", 2).zip(side("height", 3));
    Some(markup_template(Language::Svg, markup.to_string(), size, " "))
}

fn image_template(subtype: &str, bytes: &[u8]) -> Template {
    let image = format!(r#"<image href="data:image/{subtype};base64,{}" width="100%" height="100%"/>"#, base64(bytes));
    markup_template(Language::Svg, image, Some((96.0, 96.0)), " ")
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let group = chunk.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - chunk.len()));
        for i in 0..4 {
            let digit = DIGITS[(group >> (18 - 6 * i) & 63) as usize];
            out.push(if i <= chunk.len() { char::from(digit) } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_base64() {
        let encoded = ["", "f", "fo", "foo", "foob"].map(|s| base64(s.as_bytes()));
        assert_eq!(encoded, ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg=="]);
        assert_eq!(base64(&[0xfb, 0xff]), "+/8=");
    }

    #[test]
    fn turns_html_into_xml() {
        assert_eq!(to_xml("<!DOCTYPE html><p>a<br>b&nbsp;</p>"), "<p>a<br/>b&#160;</p>");
        assert_eq!(
            to_xml(r#"<img alt="a > b" src='x' /> 1 < 2 <brand>"#),
            r#"<img alt="a > b" src='x'/> 1 < 2 <brand>"#
        );
    }
}
