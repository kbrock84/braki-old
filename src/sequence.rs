use std::collections::HashMap;

use crate::layout::{LayoutEdge, LayoutGroup, LayoutInput, LayoutNode, PlacedEdge, Placement, Rect};
use crate::placing::Arrangement;
use crate::shapes::point;

/// Nodes across the top, arrows down the page in the order they were written. Groups frame the arrows inside them.
pub fn sequence(input: &LayoutInput) -> Result<Placement, String> {
    let LayoutInput { nodes, groups, edges, .. } = input;
    let scale = input.placing.scale.unwrap_or(1.0);
    let by_id: HashMap<&str, &LayoutNode> = nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let group_by_id: HashMap<&str, &LayoutGroup> = groups.iter().map(|g| (g.id.as_str(), g)).collect();
    if edges.iter().any(|e| !by_id.contains_key(e.from.as_str()) || !by_id.contains_key(e.to.as_str())) {
        return Err("in a sequence, arrows connect nodes, not groups".to_string());
    }
    let is_note = |id: &str| by_id[id].kind == "note";
    if edges.iter().any(|e| is_note(&e.from) && is_note(&e.to)) {
        return Err("in a sequence, a note connects to a node, not to another note".to_string());
    }
    // For an arrow touching a note: the note, and the node it is about.
    let note_on = |e: &LayoutEdge| -> Option<(&LayoutNode, String)> {
        if is_note(&e.from) {
            Some((by_id[e.from.as_str()], e.to.clone()))
        } else {
            is_note(&e.to).then(|| (by_id[e.to.as_str()], e.from.clone()))
        }
    };

    // Order of first use, so the conversation reads left to right, unless a row says otherwise.
    let mut actors: Vec<&LayoutNode> = Vec::new();
    let mut column: HashMap<&str, usize> = HashMap::new();
    let rows = groups.iter().filter(|g| !g.visible);
    if rows.clone().any(|g| g.placing.arrangement != Arrangement::Row) {
        return Err("in a sequence, only a row can place nodes: it sets their order".to_string());
    }
    let in_rows = rows.flat_map(|g| g.lines.iter().flatten().flatten()).filter(|id| by_id.contains_key(id.as_str()));
    let mentioned = in_rows.chain(edges.iter().flat_map(|e| [&e.from, &e.to])).chain(nodes.iter().map(|n| &n.id));
    for id in mentioned.filter(|id| !is_note(id)) {
        column.entry(id).or_insert_with(|| {
            actors.push(by_id[id.as_str()]);
            actors.len() - 1
        });
    }

    // Columns are as close as their headers and the labels between them allow.
    let mut xs: Vec<f64> = Vec::new();
    for (i, actor) in actors.iter().enumerate() {
        let mut x = match i {
            0 => 0.0,
            _ => xs[i - 1] + (actors[i - 1].width + actor.width) / 2.0 + 40.0 * scale,
        };
        for e in edges {
            if let Some((note, owner)) = note_on(e) {
                if column[owner.as_str()] + 1 == i {
                    x = x.max(xs[i - 1] + note.width + 32.0);
                }
                continue;
            }
            let (a, b) = (column[e.from.as_str()], column[e.to.as_str()]);
            if a == b && a + 1 == i {
                x = x.max(xs[a] + e.label_width + 64.0);
            } else if a != b && a.max(b) == i {
                x = x.max(xs[a.min(b)] + e.label_width + 36.0);
            }
        }
        xs.push(x);
    }

    let head_height = actors.iter().map(|a| a.height).fold(0.0, f64::max);
    let mut node_boxes: HashMap<String, Rect> = HashMap::new();
    for (a, x) in actors.iter().zip(&xs) {
        let rect = Rect { x: x - a.width / 2.0, y: head_height - a.height, width: a.width, height: a.height };
        node_boxes.insert(a.id.clone(), rect);
    }

    let mut y = head_height + 12.0;
    let mut frames = Frames::default();
    let mut placed = Vec::new();
    for e in edges {
        let mut path: Vec<&str> =
            std::iter::successors(e.group.as_deref(), |id| group_by_id[id].group.as_deref()).collect();
        path.reverse();
        let shared = frames.open.iter().zip(&path).take_while(|(a, b)| a == b).count();
        frames.close_to(shared, &mut y);
        for id in &path[shared..] {
            y += 14.0;
            frames.start(id, y);
            y += group_by_id[id].label_height + 4.0;
        }

        if let Some((note, owner)) = note_on(e) {
            let x = xs[column[owner.as_str()]];
            y += 14.0 * scale;
            node_boxes.insert(note.id.clone(), Rect { x: x + 16.0, y, width: note.width, height: note.height });
            let line = y + note.height / 2.0;
            y += note.height;
            frames.reach(x, x + 16.0 + note.width);
            let mut points = vec![point(x, line), point(x + 16.0, line)];
            if note.id == e.from {
                points.reverse();
            }
            placed.push(PlacedEdge { label: points[0], points });
            continue;
        }

        let (from, to) = (xs[column[e.from.as_str()]], xs[column[e.to.as_str()]]);
        y += 14.0 * scale + e.label_height;
        let (points, label);
        if from == to {
            points = vec![point(from, y), point(from + 32.0, y), point(from + 32.0, y + 22.0), point(from, y + 22.0)];
            // Beside the loop, where the column spacing left room for it.
            label = point(from + 38.0 + e.label_width / 2.0, y + 11.0);
            y += 28f64.max(e.label_height / 2.0 + 13.0);
            frames.reach(from, from + 42.0 + e.label_width);
        } else {
            points = vec![point(from, y), point(to, y)];
            label = point((from + to) / 2.0, y - e.label_height / 2.0 - 3.0);
            y += 8.0;
            frames.reach(from.min(to), from.max(to));
        }
        placed.push(PlacedEdge { points, label });
    }
    frames.close_to(0, &mut y);
    y += 24.0;

    let group_boxes = frames.boxes(&group_by_id);
    let guides = xs.iter().map(|x| (point(*x, head_height), point(*x, y))).collect();
    Ok(Placement { nodes: node_boxes, groups: group_boxes, edges: placed, guides })
}

struct Frame {
    top: f64,
    bottom: f64,
    left: f64,
    right: f64,
}

/// The groups of a sequence, sized as the arrows inside them are placed.
#[derive(Default)]
struct Frames<'a> {
    all: HashMap<&'a str, Frame>,
    open: Vec<&'a str>,
}

impl<'a> Frames<'a> {
    fn start(&mut self, id: &'a str, y: f64) {
        self.all.insert(id, Frame { top: y, bottom: y, left: f64::INFINITY, right: f64::NEG_INFINITY });
        self.open.push(id);
    }

    fn close_to(&mut self, keep: usize, y: &mut f64) {
        while self.open.len() > keep
            && let Some(frame) = self.open.pop().and_then(|id| self.all.get_mut(id))
        {
            *y += 12.0;
            frame.bottom = *y;
        }
    }

    fn reach(&mut self, left: f64, right: f64) {
        for id in &self.open {
            if let Some(frame) = self.all.get_mut(id) {
                frame.left = frame.left.min(left);
                frame.right = frame.right.max(right);
            }
        }
    }

    /// Outer frames need more room, for the ones inside them.
    fn boxes(&self, groups: &HashMap<&str, &LayoutGroup>) -> HashMap<String, Rect> {
        let sized = self.all.iter().map(|(id, f)| {
            let pad = 12.0 + self.levels(id, groups) * 10.0;
            let width = (f.right - f.left + pad * 2.0).max(groups[id].label_width + 28.0);
            (id.to_string(), Rect { x: f.left - pad, y: f.top, width, height: f.bottom - f.top })
        });
        sized.collect()
    }

    fn levels(&self, id: &str, groups: &HashMap<&str, &LayoutGroup>) -> f64 {
        let inner = self.all.keys().filter(|g| groups[*g].group.as_deref() == Some(id));
        1.0 + inner.map(|g| self.levels(g, groups)).fold(0.0, f64::max)
    }
}
