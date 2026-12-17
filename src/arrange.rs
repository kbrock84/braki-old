//! Places boxes. Every container sets out what is directly inside it, and is then a box in the container around it.

use std::collections::{BTreeMap, HashMap};

use crate::layout::{LayoutEdge, LayoutGroup, LayoutInput, LayoutNode, Rect};
use crate::placing::{Align, Arrangement, Direction, Placing};
use crate::ranks::{Link, Ranked, rank};
use crate::resolve::Lines;
use crate::shapes::{Point, point};

/// Space between a group's border and its contents.
const PAD: f64 = 16.0;
/// Space between neighbours.
const GAP: f64 = 44.0;
/// Space between neighbours across a flow, where fewer arrows run.
const ASIDE: f64 = 36.0;
/// What an arrow needs around its label.
const LABEL_ROOM: f64 = 28.0;
/// Distance between arrows that run side by side.
pub const LANE: f64 = 12.0;
/// How far an arrow from a node to itself sticks out.
pub const LOOP: f64 = 24.0;

pub struct Arranged {
    pub boxes: HashMap<String, Rect>,
    pub channels: Vec<Channel>,
    /// For each edge, how it runs through the flow it is part of, if it is part of one.
    pub courses: Vec<Option<Course>>,
    /// For edges from something to itself: whether to draw them above it, rather than to its right.
    pub loops_above: HashMap<String, bool>,
}

/// Open space that arrows can run through.
#[derive(Clone, Copy, Debug)]
pub struct Channel {
    /// Whether arrows in it run up and down.
    pub vertical: bool,
    pub from: f64,
    pub to: f64,
    /// The best place for the first arrow.
    pub best: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Course {
    pub forward: Point,
    /// It closes a loop, against the flow.
    pub back: bool,
    /// It goes from one rank to the next.
    pub short: bool,
}

/// How far a box reaches from its anchor, which is the point that lines up with others.
#[derive(Clone, Copy, Debug, Default)]
struct Reach {
    before: f64,
    after: f64,
    /// Extra room beyond the visible box, for an arrow from it to itself.
    spare_before: f64,
    spare_after: f64,
}

impl Reach {
    fn total_before(&self) -> f64 {
        self.before + self.spare_before
    }

    fn total_after(&self) -> f64 {
        self.after + self.spare_after
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Block {
    x: Reach,
    y: Reach,
}

/// An edge between two things directly inside the same container, given by their positions among its contents.
struct Local {
    edge: usize,
    from: usize,
    to: usize,
    /// Where the edge really ends, relative to the anchors of those.
    from_at: Point,
    to_at: Point,
}

/// A container's contents, relative to some point.
struct Inside<'a> {
    boxes: Vec<(&'a str, Rect)>,
    channels: Vec<Channel>,
    bounds: Rect,
}

impl Inside<'_> {
    fn shift(&mut self, by: Point) {
        for (_, rect) in &mut self.boxes {
            *rect = rect.moved(by);
        }
        for c in &mut self.channels {
            let by = if c.vertical { by.x } else { by.y };
            *c = Channel { from: c.from + by, to: c.to + by, best: c.best + by, ..*c };
        }
        self.bounds = self.bounds.moved(by);
    }
}

/// Where things' anchors go, the channels between them, and the space it all takes.
type Plan = (Vec<Point>, Vec<Channel>, Rect);

struct Arranger<'a> {
    input: &'a LayoutInput,
    nodes: HashMap<&'a str, &'a LayoutNode>,
    groups: HashMap<&'a str, &'a LayoutGroup>,
    /// For each container, its edges: their index, and which of its contents they connect.
    edges: HashMap<Option<&'a str>, Vec<(usize, &'a str, &'a str)>>,
    /// The room needed by arrows from something to itself.
    loops: HashMap<&'a str, (f64, f64)>,
    courses: Vec<Option<Course>>,
    loops_above: HashMap<String, bool>,
}

pub fn arrange(input: &LayoutInput) -> Arranged {
    let nodes: HashMap<&str, &LayoutNode> = input.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let groups: HashMap<&str, &LayoutGroup> = input.groups.iter().map(|g| (g.id.as_str(), g)).collect();
    let parents: HashMap<&str, Option<&str>> = (input.nodes.iter().map(|n| (n.id.as_str(), n.group.as_deref())))
        .chain(input.groups.iter().map(|g| (g.id.as_str(), g.group.as_deref())))
        .collect();
    // From the outermost container in.
    let path = |id: &'_ String| {
        let id = parents.get_key_value(id.as_str()).map(|(id, _)| *id);
        let mut path: Vec<&str> = std::iter::successors(id, |id| parents[id]).collect();
        path.reverse();
        path
    };
    let mut edges: HashMap<Option<&str>, Vec<(usize, &str, &str)>> = HashMap::new();
    let mut loops: HashMap<&str, (f64, f64)> = HashMap::new();
    for (i, e) in input.edges.iter().enumerate() {
        if e.from == e.to {
            let room = loops.entry(&e.from).or_default();
            *room = (room.0.max(LOOP + e.label_width + 6.0), room.1.max(LOOP + e.label_height + 6.0));
            continue;
        }
        let (from, to) = (path(&e.from), path(&e.to));
        let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
        // Otherwise one end holds the other.
        if shared < from.len() && shared < to.len() {
            let container = shared.checked_sub(1).map(|i| from[i]);
            edges.entry(container).or_default().push((i, from[shared], to[shared]));
        }
    }
    let courses = vec![None; input.edges.len()];
    let mut arranger = Arranger { input, nodes, groups, edges, loops, courses, loops_above: HashMap::new() };
    let all = arranger.inside(None, Direction::default(), 1.0);
    Arranged {
        boxes: all.boxes.into_iter().map(|(id, rect)| (id.to_string(), rect)).collect(),
        channels: all.channels,
        courses: arranger.courses,
        loops_above: arranger.loops_above,
    }
}

impl<'a> Arranger<'a> {
    /// `direction` and `scale` are what the container around this one uses.
    fn inside(&mut self, container: Option<&'a str>, direction: Direction, scale: f64) -> Inside<'a> {
        let (placing, lines): (&'a Placing, &'a Lines) = match container {
            Some(id) => (&self.groups[id].placing, &self.groups[id].lines),
            None => (&self.input.placing, &self.input.lines),
        };
        let direction = placing.direction.unwrap_or(direction);
        let scale = placing.scale.unwrap_or(scale);

        let contents: Vec<&'a str> = lines.iter().flatten().flatten().map(String::as_str).collect();
        let mut held: Vec<Option<Inside>> = Vec::new();
        for id in &contents {
            held.push(if self.groups.contains_key(id) { Some(self.group(id, direction, scale)) } else { None });
        }
        if placing.equal {
            equalize(&contents, &mut held, &self.groups);
        }
        // An arrow from something to itself goes on a side that other arrows are unlikely to use.
        let loops_above = match placing.arrangement {
            Arrangement::Flow => matches!(direction, Direction::Left | Direction::Right),
            Arrangement::Row | Arrangement::Grid => true,
            Arrangement::Column => false,
        };
        self.loops_above.extend(contents.iter().map(|id| (id.to_string(), loops_above)));
        let blocks: Vec<Block> =
            contents.iter().zip(&held).map(|(id, held)| self.block(id, held.as_ref(), loops_above)).collect();

        let index: HashMap<&str, usize> = contents.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        // Where an end is, relative to the anchor of the thing that holds it.
        let end_at = |i: usize, end: &str| {
            let inside = held[i].as_ref().filter(|_| end != contents[i]);
            let found = inside.and_then(|inside| inside.boxes.iter().find(|(id, _)| *id == end));
            found.map_or(Point::default(), |(_, rect)| match self.nodes.get(end) {
                Some(node) => point(rect.center().x, rect.y + node.middle),
                None => rect.center(),
            })
        };
        let edges = self.edges.get(&container).cloned().unwrap_or_default();
        let locals: Vec<Local> = edges
            .into_iter()
            .map(|(edge, from, to)| {
                let (from, to, e) = (index[from], index[to], &self.input.edges[edge]);
                Local { edge, from, to, from_at: end_at(from, &e.from), to_at: end_at(to, &e.to) }
            })
            .collect();

        let (anchors, channels, bounds) = match placing.arrangement {
            Arrangement::Flow => {
                let flow = Flow { direction, scale, gap: placing.gap, blocks: &blocks, edges: &self.input.edges };
                let is_note = |id: &&str| self.nodes.get(id).is_some_and(|n| n.kind == "note");
                let notes: Vec<bool> = contents.iter().map(is_note).collect();
                flow.lay_out_with_notes(&notes, locals, &mut self.courses)
            }
            _ => {
                let cells = cells(placing.arrangement, lines, &index);
                grid(placing, scale, &cells, &blocks, &locals, &self.input.edges)
            }
        };

        let mut out = Inside { boxes: Vec::new(), channels, bounds };
        for (((id, held), block), at) in contents.iter().zip(held).zip(&blocks).zip(anchors) {
            let (x, y) = (at.x - block.x.before, at.y - block.y.before);
            let rect = Rect { x, y, width: block.x.before + block.x.after, height: block.y.before + block.y.after };
            out.boxes.push((id, rect));
            if let Some(mut held) = held {
                held.shift(at);
                out.boxes.append(&mut held.boxes);
                out.channels.append(&mut held.channels);
            }
        }
        out
    }

    /// A group with its border, or what a row, column or grid holds, around its own centre.
    fn group(&mut self, id: &'a str, direction: Direction, scale: f64) -> Inside<'a> {
        let group = self.groups[id];
        let mut inside = self.inside(Some(id), direction, scale);
        if group.visible {
            let header = if group.label_height > 0.0 { group.label_height + 4.0 } else { 0.0 };
            let contents = inside.bounds;
            let width = contents.width.max(group.label_width) + PAD * 2.0;
            inside.bounds = Rect {
                x: contents.center().x - width / 2.0,
                y: contents.y - PAD - header,
                width,
                height: contents.height + PAD * 2.0 + header,
            };
        }
        let center = inside.bounds.center();
        inside.shift(point(-center.x, -center.y));
        inside
    }

    fn block(&self, id: &str, held: Option<&Inside>, loops_above: bool) -> Block {
        let reach = |before, after| Reach { before, after, ..Reach::default() };
        let mut block = match held {
            Some(inside) => {
                let (w, h) = (inside.bounds.width / 2.0, inside.bounds.height / 2.0);
                Block { x: reach(w, w), y: reach(h, h) }
            }
            None => {
                let n = self.nodes[id];
                Block { x: reach(n.width / 2.0, n.width / 2.0), y: reach(n.middle, n.height - n.middle) }
            }
        };
        if let Some((width, height)) = self.loops.get(id) {
            if loops_above {
                block.y.spare_before = *height;
            } else {
                block.x.spare_after = *width;
            }
        }
        block
    }
}

/// Grows the groups among the contents to the size of the largest. Nodes have been sized already.
fn equalize(contents: &[&str], held: &mut [Option<Inside>], groups: &HashMap<&str, &LayoutGroup>) {
    let mut drawn: Vec<&mut Inside> = contents
        .iter()
        .zip(held)
        .filter(|(id, _)| groups.get(*id).is_some_and(|g| g.visible))
        .filter_map(|(_, held)| held.as_mut())
        .collect();
    let width = drawn.iter().map(|g| g.bounds.width).fold(0.0, f64::max);
    let height = drawn.iter().map(|g| g.bounds.height).fold(0.0, f64::max);
    for group in &mut drawn {
        group.bounds = Rect { x: -width / 2.0, y: -height / 2.0, width, height };
    }
}

// --- Rows, columns and grids ---

struct Cell {
    row: usize,
    column: usize,
    /// Which of the container's contents it holds.
    holds: usize,
}

fn cells(arrangement: Arrangement, lines: &Lines, index: &HashMap<&str, usize>) -> Vec<Cell> {
    let mut cells = Vec::new();
    for (line, ids) in lines.iter().enumerate() {
        for (place, id) in ids.iter().enumerate().filter_map(|(place, id)| Some((place, id.as_ref()?))) {
            let (row, column) = match arrangement {
                Arrangement::Row => (0, cells.len()),
                Arrangement::Column => (cells.len(), 0),
                Arrangement::Grid | Arrangement::Flow => (line, place),
            };
            cells.push(Cell { row, column, holds: index[id.as_str()] });
        }
    }
    cells
}

fn grid(
    placing: &Placing,
    scale: f64,
    cells: &[Cell],
    blocks: &[Block],
    locals: &[Local],
    edges: &[LayoutEdge],
) -> Plan {
    let rows = cells.iter().map(|c| c.row + 1).max().unwrap_or(0);
    let columns = cells.iter().map(|c| c.column + 1).max().unwrap_or(0);
    let (gap_x, gap_y) = placing.gap.unwrap_or((GAP * scale, GAP * scale));
    let (mut gaps_x, mut gaps_y) = (vec![gap_x; columns], vec![gap_y; rows]);
    // Labels on arrows between neighbours have to fit in the gap.
    let cell_of: HashMap<usize, &Cell> = cells.iter().map(|c| (c.holds, c)).collect();
    for l in locals {
        let (e, a, b) = (&edges[l.edge], cell_of[&l.from], cell_of[&l.to]);
        if e.label_width == 0.0 {
            continue;
        }
        if a.row == b.row && a.column.abs_diff(b.column) == 1 {
            let gap = &mut gaps_x[a.column.min(b.column)];
            *gap = gap.max(e.label_width + LABEL_ROOM);
        } else if a.row.abs_diff(b.row) == 1 {
            let gap = &mut gaps_y[a.row.min(b.row)];
            *gap = gap.max(e.label_height + LABEL_ROOM);
        }
    }

    let mut channels = Vec::new();
    let (x, width) = tracks(cells, |c| c.column, |i| blocks[i].x, placing.across, &gaps_x, true, &mut channels);
    let (y, height) = tracks(cells, |c| c.row, |i| blocks[i].y, placing.down, &gaps_y, false, &mut channels);
    let anchors = (0..blocks.len()).map(|i| point(x[&i], y[&i])).collect();
    (anchors, channels, Rect { x: 0.0, y: 0.0, width, height })
}

/// Positions along one axis: the anchor of each thing in the grid, and the total size.
fn tracks(
    cells: &[Cell],
    track: fn(&Cell) -> usize,
    reach: impl Fn(usize) -> Reach,
    align: Align,
    gaps: &[f64],
    vertical: bool,
    channels: &mut Vec<Channel>,
) -> (HashMap<usize, f64>, f64) {
    let mut anchors = HashMap::new();
    let mut at = 0.0;
    for (i, gap) in gaps.iter().enumerate() {
        let inside: Vec<usize> = cells.iter().filter(|c| track(c) == i).map(|c| c.holds).collect();
        let reaches: Vec<Reach> = inside.iter().map(|holds| reach(*holds)).collect();
        let (size, offsets) = line_up(&reaches, align);
        anchors.extend(inside.into_iter().zip(offsets.iter().map(|offset| at + offset)));
        at += size;
        if i + 1 < gaps.len() {
            channels.push(Channel { vertical, from: at, to: at + gap, best: at + gap / 2.0 });
            at += gap;
        }
    }
    (anchors, at)
}

/// The space that boxes need when their middles or edges are in line, and where in it their anchors go.
fn line_up(boxes: &[Reach], align: Align) -> (f64, Vec<f64>) {
    let most = |of: fn(&Reach) -> f64| boxes.iter().map(of).fold(0.0, f64::max);
    match align {
        Align::Middle => {
            let before = most(Reach::total_before);
            (before + most(Reach::total_after), vec![before; boxes.len()])
        }
        Align::Start => {
            let spare = most(|b| b.spare_before);
            (spare + most(|b| b.before + b.total_after()), boxes.iter().map(|b| spare + b.before).collect())
        }
        Align::End => {
            let end = most(|b| b.total_before() + b.after);
            (end + most(|b| b.spare_after), boxes.iter().map(|b| end - b.after).collect())
        }
    }
}

// --- Flows ---

/// Follows the arrows: things are in ranks along the flow, and in line with each other across it where possible.
struct Flow<'a> {
    direction: Direction,
    scale: f64,
    gap: Option<(f64, f64)>,
    blocks: &'a [Block],
    edges: &'a [LayoutEdge],
}

impl Flow<'_> {
    fn sideways(&self) -> bool {
        matches!(self.direction, Direction::Left | Direction::Right)
    }

    /// The part of a position that is across the flow.
    fn across(&self, p: Point) -> f64 {
        if self.sideways() { p.y } else { p.x }
    }

    /// A note goes right beside the one thing it is about, instead of taking part in the flow.
    fn lay_out_with_notes(&self, notes: &[bool], locals: Vec<Local>, courses: &mut [Option<Course>]) -> Plan {
        let count = |i: usize| locals.iter().filter(|l| l.from == i || l.to == i).count();
        let beside = |l: &Local| match (notes[l.from] && count(l.from) == 1, notes[l.to] && count(l.to) == 1) {
            (true, false) => Some((l.from, l.to, l.to_at)),
            (false, true) => Some((l.to, l.from, l.from_at)),
            _ => None,
        };
        let mut blocks = self.blocks.to_vec();
        let mut placed: BTreeMap<usize, (usize, Point)> = BTreeMap::new();
        for l in &locals {
            let Some((note, host, at)) = beside(l) else { continue };
            let (note_block, e) = (self.blocks[note], &self.edges[l.edge]);
            let host_block = &mut blocks[host];
            let (aside, along, note_aside, note_along, label, level) = if self.sideways() {
                (&mut host_block.y, &mut host_block.x, note_block.y, note_block.x, e.label_height, at.x)
            } else {
                (&mut host_block.x, &mut host_block.y, note_block.x, note_block.y, e.label_width, at.y)
            };
            let gap = if label > 0.0 { label + LABEL_ROOM } else { ASIDE * self.scale };
            let offset = aside.total_after() + gap + note_aside.total_before();
            aside.spare_after = offset + note_aside.total_after() - aside.after;
            along.spare_before = along.spare_before.max(note_along.total_before() - level - along.before);
            along.spare_after = along.spare_after.max(note_along.total_after() + level - along.after);
            placed.insert(note, (host, if self.sideways() { point(level, offset) } else { point(offset, level) }));
        }

        let others: Vec<usize> = (0..blocks.len()).filter(|i| !placed.contains_key(i)).collect();
        let place: HashMap<usize, usize> = others.iter().enumerate().map(|(place, i)| (*i, place)).collect();
        let blocks: Vec<Block> = others.iter().map(|i| blocks[*i]).collect();
        let locals: Vec<Local> = locals
            .iter()
            .filter(|l| beside(l).is_none())
            .map(|l| Local { from: place[&l.from], to: place[&l.to], ..*l })
            .collect();
        let (points, channels, bounds) = Flow { blocks: &blocks, ..*self }.lay_out_parts(&locals, courses);
        let anchor = |i: usize| match placed.get(&i) {
            Some((host, by)) => point(points[place[host]].x + by.x, points[place[host]].y + by.y),
            None => points[place[&i]],
        };
        ((0..self.blocks.len()).map(anchor).collect(), channels, bounds)
    }

    /// Parts that no arrow connects don't affect each other: they go side by side.
    fn lay_out_parts(&self, locals: &[Local], courses: &mut [Option<Course>]) -> Plan {
        let mut part_of: Vec<usize> = (0..self.blocks.len()).collect();
        let root = |part_of: &[usize], mut i: usize| {
            while part_of[i] != i {
                i = part_of[i];
            }
            i
        };
        for l in locals {
            let (a, b) = (root(&part_of, l.from), root(&part_of, l.to));
            part_of[a.max(b)] = a.min(b);
        }
        // Things without any arrows form one part together, so that they line up.
        let mut connected = vec![false; self.blocks.len()];
        for l in locals {
            (connected[l.from], connected[l.to]) = (true, true);
        }
        let loose = connected.iter().position(|connected| !connected);
        let mut parts: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, connected) in connected.iter().enumerate() {
            parts.entry(if *connected { root(&part_of, i) } else { loose.unwrap_or(i) }).or_default().push(i);
        }

        let mut anchors = vec![Point::default(); self.blocks.len()];
        let mut all = Inside { boxes: Vec::new(), channels: Vec::new(), bounds: Rect::around([]) };
        let gap = self.gaps().1.max(ASIDE * self.scale);
        for part in parts.into_values() {
            let blocks: Vec<Block> = part.iter().map(|i| self.blocks[*i]).collect();
            let place: HashMap<usize, usize> = part.iter().enumerate().map(|(place, i)| (*i, place)).collect();
            let inside = locals.iter().filter(|l| place.contains_key(&l.from));
            let inside: Vec<Local> = inside.map(|l| Local { from: place[&l.from], to: place[&l.to], ..*l }).collect();
            let (points, channels, bounds) = Flow { blocks: &blocks, ..*self }.lay_out(&inside, courses);
            let mut plan = Inside { boxes: Vec::new(), channels, bounds };
            let first = all.bounds.width == 0.0 && all.bounds.height == 0.0;
            let by = match (first, self.direction) {
                (true, _) => Point::default(),
                (_, Direction::Down) => point(all.bounds.right() + gap - bounds.x, all.bounds.y - bounds.y),
                (_, Direction::Up) => point(all.bounds.right() + gap - bounds.x, all.bounds.bottom() - bounds.bottom()),
                (_, Direction::Right) => point(all.bounds.x - bounds.x, all.bounds.bottom() + gap - bounds.y),
                (_, Direction::Left) => {
                    point(all.bounds.right() - bounds.right(), all.bounds.bottom() + gap - bounds.y)
                }
            };
            plan.shift(by);
            for (i, p) in part.iter().zip(points) {
                anchors[*i] = point(p.x + by.x, p.y + by.y);
            }
            all.channels.append(&mut plan.channels);
            all.bounds = if first { plan.bounds } else { Rect::around([all.bounds, plan.bounds]) };
        }
        (anchors, all.channels, all.bounds)
    }

    /// Along the flow, and across it.
    fn gaps(&self) -> (f64, f64) {
        match self.gap {
            Some((x, y)) if self.sideways() => (x, y),
            Some((x, y)) => (y, x),
            None => (GAP * self.scale, ASIDE * self.scale),
        }
    }

    fn lay_out(&self, locals: &[Local], courses: &mut [Option<Course>]) -> Plan {
        let (gap_along, gap_across) = self.gaps();
        let links: Vec<Link> = locals
            .iter()
            .map(|l| {
                let e = &self.edges[l.edge];
                let (from_at, to_at) = (self.across(l.from_at), self.across(l.to_at));
                let (along, across) =
                    if self.sideways() { (e.label_width, e.label_height) } else { (e.label_height, e.label_width) };
                Link { from: l.from, to: l.to, from_at, to_at, label_along: along, label_across: across }
            })
            .collect();
        let reaches: Vec<(f64, f64)> = self
            .blocks
            .iter()
            .map(|b| if self.sideways() { b.y } else { b.x })
            .map(|reach| (reach.total_before(), reach.total_after()))
            .collect();
        let Ranked { ranks, across, lanes, segments, bounds } = rank(&reaches, &links, gap_across);

        let reversed = matches!(self.direction, Direction::Left | Direction::Up);
        let sign = if reversed { -1.0 } else { 1.0 };
        let forward = if self.sideways() { point(sign, 0.0) } else { point(0.0, sign) };
        for l in locals {
            let (from, to) = (ranks[l.from], ranks[l.to]);
            courses[l.edge] = Some(Course { forward, back: to < from, short: from.abs_diff(to) == 1 });
        }

        // What lines up along a rank is where arrows arrive, which may be anywhere inside a group.
        let along_flow = |p: Point| if self.sideways() { p.x * sign } else { p.y * sign };
        let mut levels = vec![None; self.blocks.len()];
        for l in locals {
            let (last, at) = if ranks[l.from] < ranks[l.to] { (l.to, l.to_at) } else { (l.from, l.from_at) };
            let level = levels[last].get_or_insert(f64::INFINITY);
            *level = level.min(along_flow(at));
        }
        let levels: Vec<f64> = levels.into_iter().map(|level| level.unwrap_or(0.0)).collect();
        // Each rank is as deep as its deepest block.
        let mut depths = vec![(0f64, 0f64); ranks.iter().max().map_or(0, |last| last + 1)];
        for ((block, rank), level) in self.blocks.iter().zip(&ranks).zip(&levels) {
            let reach = if self.sideways() { block.x } else { block.y };
            let (mut before, mut after) = (reach.total_before(), reach.total_after());
            if reversed {
                (before, after) = (after, before);
            }
            (before, after) = (before + level, after - level);
            depths[*rank] = (depths[*rank].0.max(before), depths[*rank].1.max(after));
        }
        let mut channels = Vec::new();
        let mut along = Vec::new();
        let mut at = 0.0;
        for (r, (before, after)) in depths.iter().enumerate() {
            along.push(at + before);
            at += before + after;
            if r + 1 < depths.len() {
                let (size, best) = fit_arrows(&segments[r], gap_along);
                let (from, to, best) = (at, at + size, at + best);
                let vertical = self.sideways();
                channels.push(match reversed {
                    true => Channel { vertical, from: -to, to: -from, best: -best },
                    false => Channel { vertical, from, to, best },
                });
                at = to;
            }
        }
        channels.extend(lanes.iter().map(|x| Channel { vertical: !self.sideways(), from: *x, to: *x, best: *x }));

        let place = |across: f64, along: f64| {
            if self.sideways() { point(along * sign, across) } else { point(across, along * sign) }
        };
        let anchors =
            ranks.iter().zip(&across).zip(&levels).map(|((rank, x), level)| place(*x, along[*rank] - level)).collect();
        let (a, b) = (place(bounds.0, 0.0), place(bounds.1, at));
        let bounds = Rect { x: a.x.min(b.x), y: a.y.min(b.y), width: (a.x - b.x).abs(), height: (a.y - b.y).abs() };
        (anchors, channels, bounds)
    }
}

/// The room that the arrows between two ranks need, and the best place in it for one that has to turn.
fn fit_arrows(segments: &[crate::ranks::Segment], gap: f64) -> (f64, f64) {
    let leaving = |start: f64| segments.iter().filter(|s| (s.start - start).abs() < 0.5).count();
    // Arrows that share an end turn together.
    let mut spans: HashMap<(bool, i64), (f64, f64)> = HashMap::new();
    for s in segments.iter().filter(|s| (s.start - s.end).abs() > 1.0) {
        let shares_start = leaving(s.start) > 1;
        let key = (shares_start, if shares_start { s.start } else { s.end }.round() as i64);
        let span = spans.entry(key).or_insert((f64::INFINITY, f64::NEG_INFINITY));
        *span = (span.0.min(s.start).min(s.end), span.1.max(s.start).max(s.end));
    }
    let overlapping = |at: f64| spans.values().filter(|(from, to)| from - 8.0 < at && at < to + 8.0).count();
    let lanes = spans.values().map(|(from, _)| overlapping(*from)).max().unwrap_or(0);
    let turning = if lanes == 0 { 0.0 } else { lanes as f64 * LANE + 4.0 };

    let label = segments.iter().map(|s| s.label).fold(0.0, f64::max);
    if label == 0.0 {
        let size = gap.max(turning + LANE * 2.0);
        return (size, size / 2.0);
    }
    let size = gap.max(label + LABEL_ROOM + turning);
    if lanes == 0 {
        return (size, size / 2.0);
    }
    // Labels go between the turn and whichever end the arrows don't share.
    let fans_out = segments.iter().filter(|s| s.label > 0.0).all(|s| leaving(s.start) > 1);
    let aside = LANE + turning / 2.0;
    (size, if fans_out { aside } else { size - aside - 4.0 })
}
