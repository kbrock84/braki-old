use std::collections::HashMap;

use indexmap::IndexMap;

use crate::icons::GRID;
use crate::layout::{Layout, LayoutEdge, LayoutGroup, LayoutInput, LayoutNode, PlacedEdge, Rect};
use crate::looks::{Color, Fill, Look, Paint, Theme, paint};
use crate::plugin::{Language, Template, TemplateProps};
use crate::resolve::{Diagram, Edge, Node};
use crate::shapes::{Point, Shape, point, rectangle};
use crate::text::{FONT, TextBlock, measure};

/// A finished drawing that can stand alone or sit inside a node of another one.
pub struct Drawing {
    width: f64,
    height: f64,
    body: String,
    background: Color,
    title: String,
}

pub struct RenderContext<'a> {
    pub shapes: &'a IndexMap<String, Shape>,
    pub icons: &'a IndexMap<String, String>,
    pub layouts: &'a IndexMap<String, Layout>,
    pub theme: Theme,
    /// Drawings for nodes whose type was opened from a .braki file, by node id.
    pub nested: HashMap<String, Drawing>,
    /// Whether to number nodes and edges.
    pub marks: bool,
}

/// `name: type` in a table detail fills two columns.
struct Row<'a> {
    key: &'a str,
    value: &'a str,
}

struct SizedNode<'a> {
    node: &'a Node,
    shape: Shape,
    paint: Paint,
    width: f64,
    height: f64,
    label: TextBlock,
    details: TextBlock,
    rows: Vec<Row<'a>>,
}

const ROW: f64 = 24.0;
const ROW_TEXT: f64 = 12.5;
const HEADER: f64 = 32.0;
const MARGIN: f64 = 24.0;
/// The size of an icon beside text, and the space between them.
const ICON: f64 = 20.0;
const ICON_GAP: f64 = 8.0;
const GROUP_ICON: f64 = 16.0;
const CAPTION_GAP: f64 = 8.0;

pub fn draw(diagram: &Diagram, context: &RenderContext) -> Result<Drawing, String> {
    let theme = context.theme;
    let mut sized: Vec<SizedNode> = diagram.nodes.iter().map(|node| size_node(node, context)).collect();
    equalize(diagram, &mut sized);
    let wrap_at = if diagram.layout == "sequence" { 280.0 } else { 170.0 };
    let edge_labels: Vec<TextBlock> = diagram
        .edges
        .iter()
        .map(|e| {
            let words: Vec<&str> = [e.outcome.as_str(), &e.label].into_iter().filter(|s| !s.is_empty()).collect();
            TextBlock::new(&words.join(": "), 12.5, wrap_at)
        })
        .collect();
    let group_labels: Vec<TextBlock> = diagram.groups.iter().map(|g| TextBlock::new(&g.label, 13.0, 400.0)).collect();

    let input = LayoutInput {
        nodes: sized
            .iter()
            .map(|s| LayoutNode {
                id: s.node.id.clone(),
                kind: s.node.kind.clone(),
                width: s.width,
                height: s.height,
                group: s.node.group.clone(),
                outline: match s.node.look.template {
                    Some(_) => rectangle(s.width, s.height),
                    None => (s.shape.outline)(s.width, s.height),
                },
                middle: match s.node.look.template {
                    Some(_) => s.height / 2.0,
                    None => (s.shape.middle)(s.width, s.height),
                },
            })
            .collect(),
        groups: diagram
            .groups
            .iter()
            .zip(&group_labels)
            .map(|(g, label)| LayoutGroup {
                id: g.id.clone(),
                group: g.group.clone(),
                label_width: label.width + if g.look.icon.is_some() { GROUP_ICON + 6.0 } else { 0.0 },
                label_height: label.height,
                visible: g.visible,
                placing: g.placing.clone(),
                lines: g.lines.clone(),
            })
            .collect(),
        edges: diagram
            .edges
            .iter()
            .zip(&edge_labels)
            .map(|(e, label)| LayoutEdge {
                from: e.from.clone(),
                to: e.to.clone(),
                label_width: if label.is_empty() { 0.0 } else { label.width + 12.0 },
                label_height: if label.is_empty() { 0.0 } else { label.height + 6.0 },
                group: e.group.clone(),
                style: diagram.edges.iter().position(|other| drawn_alike(e, other)).unwrap_or(0),
            })
            .collect(),
        placing: diagram.placing.clone(),
        lines: diagram.lines.clone(),
    };
    let placement = context.layouts[&diagram.layout](&input)?;

    let label_boxes: Vec<Rect> = placement
        .edges
        .iter()
        .zip(&input.edges)
        .map(|(placed, e)| {
            let (width, height) = (e.label_width, e.label_height);
            Rect { x: placed.label.x - width / 2.0, y: placed.label.y - height / 2.0, width, height }
        })
        .collect();
    let dot = |p: &Point| Rect { x: p.x, y: p.y, width: 0.0, height: 0.0 };
    let boxes = placement.nodes.values().chain(placement.groups.values()).copied();
    let bounds = Rect::around(
        boxes
            .chain(label_boxes.iter().filter(|b| b.width > 0.0).copied())
            .chain(placement.edges.iter().flat_map(|e| e.points.iter().map(dot)))
            .chain(placement.guides.iter().flat_map(|(a, b)| [dot(a), dot(b)])),
    );

    let title = TextBlock::new(&diagram.title, 18.0, 600.0);
    let title_height = if title.is_empty() { 0.0 } else { title.height + 16.0 };
    let width = (bounds.width.max(title.width) + MARGIN * 2.0).ceil();
    let height = (bounds.height + title_height + MARGIN * 2.0).ceil();

    let mut out = vec![
        draw_text(&title, width / 2.0, MARGIN, theme.ink, 600, "middle"),
        format!(
            r#"<g transform="translate({} {})">"#,
            n((width - bounds.width) / 2.0 - bounds.x),
            n(MARGIN + title_height - bounds.y)
        ),
    ];

    // Outer groups first, so inner ones are drawn on top of them.
    let parent = |id: &str| diagram.groups.iter().find(|g| g.id == id).and_then(|g| g.group.as_deref());
    let mut groups: Vec<_> = diagram.groups.iter().zip(&group_labels).collect();
    groups.sort_by_key(|(g, _)| std::iter::successors(Some(g.id.as_str()), |id| parent(id)).count());
    for (group, label) in &groups {
        if let Some(rect) = placement.groups.get(&group.id) {
            out.push(draw_group(&group.look, label, rect, context));
        }
    }
    // What is behind a point, so that a label can hide the line under it without leaving a visible patch.
    let behind = |p: Point| {
        let group = groups.iter().rev().find(|(g, _)| placement.groups.get(&g.id).is_some_and(|r| r.contains(p)));
        group.map_or(theme.background, |(g, _)| group_fill(&g.look, theme))
    };
    let faint = theme.background.mix(theme.ink, 0.25);
    for (a, b) in &placement.guides {
        out.push(format!(r#"<path d="M{}L{}" stroke="{faint}" stroke-dasharray="3 4" fill="none"/>"#, at(*a), at(*b)));
    }
    let mark = |kind: &str, i: usize, markup: String| match context.marks {
        true => format!(r#"<g data-{kind}="{i}">{markup}</g>"#),
        false => markup,
    };
    for (i, (edge, placed)) in diagram.edges.iter().zip(&placement.edges).enumerate() {
        out.push(mark("edge", i, draw_edge(edge, placed, theme)));
    }
    for (i, s) in sized.iter().enumerate() {
        if let Some(rect) = placement.nodes.get(&s.node.id) {
            out.push(mark("step", i, draw_node(s, rect, context)?));
        }
    }
    // Labels last, so no line or node ever covers one.
    for (i, label) in edge_labels.iter().enumerate() {
        if !label.is_empty() {
            let backdrop = behind(placement.edges[i].label);
            out.push(mark("edge", i, draw_edge_label(&diagram.edges[i], label, &label_boxes[i], backdrop, theme)));
        }
    }
    out.push("</g>".to_string());
    out.retain(|markup| !markup.is_empty());

    Ok(Drawing { width, height, body: out.join("\n"), background: theme.background, title: diagram.title.clone() })
}

impl Drawing {
    pub fn to_svg(&self) -> String {
        let Drawing { width, height, body, background, title } = self;
        let name = escape(if title.is_empty() { "Diagram" } else { title });
        let font = escape(FONT);
        let title = if title.is_empty() { String::new() } else { format!("<title>{name}</title>\n") };
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" role="img" aria-label="{name}" font-family="{font}">
{title}<rect width="100%" height="100%" fill="{background}"/>
{body}
</svg>
"#
        )
    }

    pub fn to_html(&self) -> String {
        let title = escape(if self.title.is_empty() { "Diagram" } else { &self.title });
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
body {{ margin: 0; min-height: 100vh; display: grid; place-items: center; background: {}; }}
body > svg {{ max-width: 100%; height: auto; }}
</style>
</head>
<body>
{}</body>
</html>
"#,
            self.background,
            self.to_svg()
        )
    }
}

fn drawn_alike(a: &Edge, b: &Edge) -> bool {
    a.look == b.look && a.arrow_start == b.arrow_start && a.arrow_end == b.arrow_end
}

/// Gives the nodes in an `equal` container the size of the largest one there.
fn equalize(diagram: &Diagram, sized: &mut [SizedNode]) {
    let groups = diagram.groups.iter().map(|g| (Some(g.id.as_str()), &g.placing));
    for (container, _) in groups.chain([(None, &diagram.placing)]).filter(|(_, placing)| placing.equal) {
        let mut inside: Vec<&mut SizedNode> = sized
            .iter_mut()
            .filter(|s| s.node.group.as_deref() == container && s.node.look.template.is_none())
            .collect();
        let width = inside.iter().map(|s| s.width).fold(0.0, f64::max);
        let height = inside.iter().map(|s| s.height).fold(0.0, f64::max);
        for s in &mut inside {
            (s.width, s.height) = (width, height);
        }
    }
}

fn size_node<'a>(node: &'a Node, context: &RenderContext) -> SizedNode<'a> {
    let look = &node.look;
    let shape = context.shapes[look.shape.as_deref().unwrap_or("round")];
    let wrap_at = look.size.map_or(190.0, |(width, _)| (width - 32.0).max(40.0));
    let label = TextBlock::new(&node.label, 14.0, wrap_at);
    let small = if shape.rows { String::new() } else { node.details.join("\n") };
    let details = TextBlock::new(&small, 12.0, wrap_at);
    let rows: Vec<Row> = node.details.iter().filter(|_| shape.rows).map(|d| to_row(d)).collect();

    let beside = icon_width(look, &shape, label.is_empty() && details.is_empty());
    let (width, height) = if let Some(template) = &look.template {
        let natural = match &**template {
            Template::Markup(markup) => markup.size,
            Template::Braki(_) => context.nested.get(&node.id).map(|d| (d.width, d.height)),
        };
        let (width, height) = look.size.or(natural).unwrap_or((180.0, 80.0));
        match caption_height(node, &label) {
            0.0 => (width, height),
            caption => (width.max(label.width), height + caption),
        }
    } else {
        let (width, height) = if shape.rows {
            let widest = |texts: fn(&Row) -> f64| rows.iter().map(texts).fold(0.0, f64::max);
            let keys = widest(|r| measure(r.key, ROW_TEXT));
            let values = widest(|r| measure(r.value, ROW_TEXT));
            let columns = keys + if values > 0.0 { values + 20.0 } else { 0.0 };
            let header = HEADER.max(label.height + 14.0);
            (shape.size)((beside + label.width).max(96.0).max(columns), header + rows.len() as f64 * ROW)
        } else {
            let text_width = (beside + label.width.max(details.width)).max(if shape.bare { 0.0 } else { 36.0 });
            (shape.size)(text_width, (label.height + gap_between(&label, &details) + details.height).max(18.0))
        };
        // A size in the looks is a minimum: text always fits.
        let (min_width, min_height) = look.size.unwrap_or((0.0, 0.0));
        (width.max(min_width).round(), height.max(min_height).round())
    };
    let paint = paint(look.color, look.fill.unwrap_or_default(), context.theme);
    SizedNode { node, shape, paint, width, height, label, details, rows }
}

/// The room that an icon takes up beside the text.
fn icon_width(look: &Look, shape: &Shape, alone: bool) -> f64 {
    match look.icon {
        Some(_) if shape.icon_at.is_none() => ICON + if alone { 0.0 } else { ICON_GAP },
        _ => 0.0,
    }
}

/// Templates that don't place the label themselves get it underneath.
fn caption_height(node: &Node, label: &TextBlock) -> f64 {
    let placed = match node.look.template.as_deref() {
        None => true,
        Some(Template::Markup(markup)) => markup.shows_label,
        Some(Template::Braki(_)) => false,
    };
    if placed || label.is_empty() { 0.0 } else { label.height + CAPTION_GAP }
}

fn gap_between(label: &TextBlock, details: &TextBlock) -> f64 {
    if label.is_empty() || details.is_empty() { 0.0 } else { 3.0 }
}

fn to_row(detail: &str) -> Row<'_> {
    let (key, value) = detail.split_once(':').unwrap_or((detail, ""));
    Row { key: key.trim(), value: value.trim() }
}

fn group_fill(look: &Look, theme: Theme) -> Color {
    let tint = match look.fill.unwrap_or_default() {
        Fill::Soft => 0.05,
        Fill::Solid => 0.22,
        Fill::Outline => 0.0,
    };
    theme.background.mix(paint(look.color, Fill::Soft, theme).stroke, tint)
}

fn draw_group(look: &Look, label: &TextBlock, rect: &Rect, context: &RenderContext) -> String {
    let theme = context.theme;
    let Paint { stroke, text, .. } = paint(look.color, look.fill.unwrap_or_default(), theme);
    let ink = if look.fill == Some(Fill::Solid) { theme.ink } else { text };
    let border = format!(
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="10" fill="{}" stroke="{}"{}/>"#,
        n(rect.x),
        n(rect.y),
        n(rect.width),
        n(rect.height),
        group_fill(look, theme),
        theme.background.mix(stroke, 0.5),
        stroke_look(look),
    );
    let (mut left, mut icon) = (rect.x + 12.0, String::new());
    if let Some(path) = look.icon.as_ref().and_then(|name| context.icons.get(name)) {
        let middle = point(left + GROUP_ICON / 2.0, rect.y + 8.0 + label.line_height / 2.0);
        icon = draw_icon(path, middle, GROUP_ICON, stroke);
        left += GROUP_ICON + 6.0;
    }
    wrap_look(look, border + &icon + &draw_text(label, left, rect.y + 8.0, ink, 600, "start"))
}

fn draw_node(s: &SizedNode, rect: &Rect, context: &RenderContext) -> Result<String, String> {
    let SizedNode { node, shape, label, details, .. } = s;
    let look = &node.look;
    let (w, h) = (rect.width, rect.height);
    let mut out = String::new();
    // Text outside the drawing sits on the page, so it can't use a colour meant for a solid fill.
    let page = Paint { fill: context.theme.background, ..paint(look.color, Fill::Soft, context.theme) };

    if look.template.is_some() {
        let caption = caption_height(node, label);
        out += &draw_template(s, w, h - caption, context)?;
        if caption > 0.0 {
            out += &draw_text(label, w / 2.0, h - label.height, page.text, 600, "middle");
        }
    } else {
        let stroke = format!(r#"stroke="{}"{} stroke-linejoin="round""#, s.paint.stroke, stroke_look(look));
        if !shape.bare {
            let path = match shape.path {
                Some(path) => path(w, h),
                None => {
                    let points: Vec<String> = (shape.outline)(w, h).into_iter().map(at).collect();
                    format!("M{}Z", points.join("L"))
                }
            };
            out += &format!(r#"<path d="{path}" fill="{}" {stroke}/>"#, s.paint.fill);
        }
        if let Some(detail) = shape.detail {
            out += &format!(r#"<path d="{}" fill="none" {stroke} stroke-linecap="round"/>"#, detail(w, h));
        }
        if let Some(glyph) = shape.glyph {
            let color = if look.fill == Some(Fill::Solid) { s.paint.text } else { s.paint.stroke };
            out += &format!(r#"<path d="{}" fill="{color}"/>"#, glyph(w, h));
        }
        let solid = look.fill == Some(Fill::Solid);
        let icon_color = if solid && !shape.bare { s.paint.text } else { s.paint.stroke };
        let icon = look.icon.as_ref().and_then(|name| context.icons.get(name));
        if let Some(icon_at) = shape.icon_at {
            let (middle, size) = icon_at(w, h);
            match (icon, node.label.chars().next()) {
                (Some(icon), _) => out += &draw_icon(icon, middle, size, icon_color),
                (None, Some(first)) => {
                    let letter = TextBlock::new(&first.to_uppercase().to_string(), 18.0, size * 2.0);
                    out += &draw_text(&letter, middle.x, middle.y - letter.height / 2.0, icon_color, 600, "middle");
                }
                (None, None) => {}
            }
        }
        if shape.rows {
            out += &draw_rows(s, icon.map(|icon| (icon, icon_color)), w, h);
        } else {
            let mut center = (shape.text_center)(w, h);
            let text_width = label.width.max(details.width);
            let beside = icon_width(look, shape, text_width == 0.0);
            if let Some(icon) = icon.filter(|_| beside > 0.0) {
                let left = center.x - (beside + text_width) / 2.0;
                out += &draw_icon(icon, point(left + ICON / 2.0, center.y), ICON, icon_color);
                center.x += beside / 2.0;
            }
            let gap = gap_between(label, details);
            let top = center.y - (label.height + gap + details.height) / 2.0;
            let Paint { text, fill, .. } = if shape.text_outside { page } else { s.paint };
            out += &draw_text(label, center.x, top, text, 600, "middle");
            let quieter = text.mix(fill, 0.15);
            out += &draw_text(details, center.x, top + label.height + gap, quieter, 400, "middle");
        }
    }
    Ok(wrap_look(look, format!(r#"<g transform="translate({} {})">{out}</g>"#, n(rect.x), n(rect.y))))
}

fn draw_icon(path: &str, middle: Point, size: f64, color: Color) -> String {
    let scale = size / GRID;
    // As thick as other lines, whatever the size.
    let thickness = 1.5 / scale;
    format!(
        r#"<path d="{}" transform="translate({} {}) scale({})" fill="none" stroke="{color}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round"/>"#,
        escape(path),
        n(middle.x - size / 2.0),
        n(middle.y - size / 2.0),
        n(scale),
        n(thickness),
    )
}

fn draw_rows(s: &SizedNode, icon: Option<(&String, Color)>, w: f64, h: f64) -> String {
    let Paint { text, fill, stroke } = s.paint;
    let header = h - s.rows.len() as f64 * ROW;
    let beside = if icon.is_some() { ICON + ICON_GAP } else { 0.0 };
    let mut out = draw_text(&s.label, (w + beside) / 2.0, (header - s.label.height) / 2.0, text, 600, "middle");
    if let Some((icon, color)) = icon {
        let left = (w - beside - s.label.width) / 2.0;
        out += &draw_icon(icon, point(left + ICON / 2.0, header / 2.0), ICON, color);
    }
    let cell = |value: &str, x: f64, y: f64, anchor: &str, color: Color| match value {
        "" => String::new(),
        _ => format!(
            r#"<text x="{}" y="{}" font-size="{ROW_TEXT}" text-anchor="{anchor}" fill="{color}">{}</text>"#,
            n(x),
            n(y),
            escape(value)
        ),
    };
    for (i, row) in s.rows.iter().enumerate() {
        let y = header + i as f64 * ROW;
        let rule = if i == 0 { stroke } else { fill.mix(stroke, 0.35) };
        out += &format!(r#"<path d="M0,{}H{}" stroke="{rule}"/>"#, n(y), n(w));
        out += &cell(row.key, 12.0, y + 16.5, "start", text);
        out += &cell(row.value, w - 12.0, y + 16.5, "end", text.mix(fill, 0.3));
    }
    out
}

fn draw_template(s: &SizedNode, w: f64, h: f64, context: &RenderContext) -> Result<String, String> {
    let node = s.node;
    let size = format!(r#"width="{}" height="{}""#, n(w), n(h));
    let Some(template) = &node.look.template else { return Ok(String::new()) };
    let markup = match &**template {
        Template::Markup(markup) => markup,
        Template::Braki(_) => {
            let Some(inner) = context.nested.get(&node.id) else { return Ok(String::new()) };
            return Ok(format!(
                r#"<rect {size} rx="10" fill="{}" stroke="{}"{}/><svg {size} viewBox="0 0 {} {}">{}</svg>"#,
                inner.background,
                context.theme.background.mix(s.paint.stroke, 0.6),
                stroke_look(&node.look),
                inner.width,
                inner.height,
                inner.body,
            ));
        }
    };
    let content = (markup.render)(&TemplateProps {
        name: node.name.as_deref().unwrap_or(""),
        kind: &node.kind,
        label: &node.label,
        details: &node.details,
        paint: s.paint,
    })?;
    Ok(match markup.language {
        Language::Svg => {
            let (vw, vh) = markup.size.unwrap_or((w, h));
            format!(r#"<svg {size} viewBox="0 0 {vw} {vh}" color="{}">{content}</svg>"#, s.paint.stroke)
        }
        Language::Html => format!(
            r#"<foreignObject {size}><div xmlns="http://www.w3.org/1999/xhtml" style="width:100%;height:100%;box-sizing:border-box;font-size:14px;color:{}">{content}</div></foreignObject>"#,
            s.paint.text
        ),
    })
}

fn draw_edge(edge: &Edge, placed: &PlacedEdge, theme: Theme) -> String {
    let look = &edge.look;
    let color = match look.color {
        Some(_) => paint(look.color, Fill::Soft, theme).stroke,
        None => theme.background.mix(theme.ink, 0.55),
    };
    let mut points = placed.points.clone();
    let last = points.len() - 1;
    let leave = unit(between(points[0], points[1]));
    let arrive = unit(between(points[last - 1], points[last]));
    let size = if look.thick { 13.0 } else { 9.0 };
    let mut heads = String::new();
    // The line stops inside the arrowhead so that its square end never pokes out of the tip.
    if edge.arrow_end {
        heads += &arrowhead(points[last], arrive, size, color);
        points[last].x -= arrive.x * size * 0.7;
        points[last].y -= arrive.y * size * 0.7;
    }
    if edge.arrow_start {
        heads += &arrowhead(points[0], point(-leave.x, -leave.y), size, color);
        points[0].x += leave.x * size * 0.7;
        points[0].y += leave.y * size * 0.7;
    }
    let path = rounded_line(&points);
    wrap_look(look, format!(r#"<path d="{path}" fill="none" stroke="{color}"{}/>{heads}"#, stroke_look(look)))
}

fn draw_edge_label(edge: &Edge, label: &TextBlock, rect: &Rect, backdrop: Color, theme: Theme) -> String {
    let look = &edge.look;
    let color = match look.color {
        Some(_) => paint(look.color, Fill::Soft, theme).text,
        None => theme.background.mix(theme.ink, 0.8),
    };
    let back = format!(
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="4" fill="{backdrop}" fill-opacity="0.92"/>"#,
        n(rect.x),
        n(rect.y),
        n(rect.width),
        n(rect.height)
    );
    wrap_look(look, back + &draw_text(label, rect.center().x, rect.y + 3.0, color, 400, "middle"))
}

/// Straight lines with rounded corners.
fn rounded_line(points: &[Point]) -> String {
    const RADIUS: f64 = 8.0;
    let mut d = format!("M{}", at(points[0]));
    for corner in points.windows(3) {
        let (before, p, after) = (corner[0], corner[1], corner[2]);
        let (back, on) = (between(p, before), between(p, after));
        let radius = RADIUS.min(back.x.hypot(back.y) / 2.0).min(on.x.hypot(on.y) / 2.0);
        let (back, on) = (unit(back), unit(on));
        let start = point(p.x + back.x * radius, p.y + back.y * radius);
        let end = point(p.x + on.x * radius, p.y + on.y * radius);
        d += &format!("L{}Q{} {}", at(start), at(p), at(end));
    }
    d + &format!("L{}", at(points[points.len() - 1]))
}

fn arrowhead(tip: Point, dir: Point, size: f64, color: Color) -> String {
    let back = point(tip.x - dir.x * size, tip.y - dir.y * size);
    let half = size * 0.45;
    let a = point(back.x - dir.y * half, back.y + dir.x * half);
    let b = point(back.x + dir.y * half, back.y - dir.x * half);
    format!(r#"<path d="M{}L{}L{}Z" fill="{color}"/>"#, at(tip), at(a), at(b))
}

fn between(a: Point, b: Point) -> Point {
    point(b.x - a.x, b.y - a.y)
}

fn unit(v: Point) -> Point {
    match v.x.hypot(v.y) {
        0.0 => v,
        length => point(v.x / length, v.y / length),
    }
}

fn stroke_look(look: &Look) -> String {
    let width = if look.thick { "3" } else { "1.5" };
    let dashes = match (look.dashed, look.thick) {
        (false, _) => "",
        (true, false) => r#" stroke-dasharray="5 4""#,
        (true, true) => r#" stroke-dasharray="9 6""#,
    };
    format!(r#" stroke-width="{width}"{dashes}"#)
}

fn wrap_look(look: &Look, markup: String) -> String {
    let markup = if look.faded { format!(r#"<g opacity="0.45">{markup}</g>"#) } else { markup };
    match &look.href {
        Some(href) => format!(r#"<a href="{}">{markup}</a>"#, escape(href)),
        None => markup,
    }
}

fn draw_text(block: &TextBlock, x: f64, top: f64, color: Color, weight: u32, anchor: &str) -> String {
    let line = |(i, line): (usize, &String)| {
        let y = top + (i as f64 + 0.75) * block.line_height;
        format!(
            r#"<text x="{}" y="{}" font-size="{}" font-weight="{weight}" text-anchor="{anchor}" fill="{color}">{}</text>"#,
            n(x),
            n(y),
            block.size,
            escape(line)
        )
    };
    block.lines.iter().enumerate().map(line).collect()
}

/// Makes text safe inside markup and attributes, dropping characters that XML doesn't allow at all.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '<' | '>' | '&' | '"' | '\'' => out += &format!("&#{};", u32::from(c)),
            '\t' | '\n' | '\r' => out.push(c),
            '\u{fffe}' | '\u{ffff}' => {}
            c if c < ' ' => {}
            c => out.push(c),
        }
    }
    out
}

/// A coordinate, to two decimals.
fn n(value: f64) -> String {
    // Adding zero turns -0 into 0.
    ((value * 100.0 + 0.5).floor() / 100.0 + 0.0).to_string()
}

fn at(p: Point) -> String {
    format!("{},{}", n(p.x), n(p.y))
}
