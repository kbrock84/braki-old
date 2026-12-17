//! Finds a way for every arrow, in straight lines with as few corners as possible, then a place for its label.

use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap, HashSet};

use crate::arrange::{Arranged, Channel, Course, LANE, LOOP};
use crate::layout::{LayoutInput, PlacedEdge, Rect};
use crate::nearby::{Bands, Tiles};
use crate::shapes::{Point, crossing, point, rectangle};

// What makes a route worse, in pixels of extra length.
const BEND: f64 = 40.0;
const CROSSING: f64 = 60.0;
/// A place on a node that another arrow already uses.
const TAKEN: f64 = 60.0;

/// Arrows keep at least this far from boxes they pass.
const CLEAR: f64 = 6.0;
/// An arrow runs straight for at least this long where it leaves and arrives, if there is room: an arrowhead, and
/// the rounded corner before it.
pub const STRAIGHT: f64 = 18.0;
/// What each pixel short of that costs.
const SHORT: f64 = 60.0;
/// Beyond any diagram.
const FAR: f64 = 1e8;
/// Closer than this, arrows look like one.
const TOUCHING: f64 = 8.0;

/// Steps that the search may take for a whole diagram before it stops insisting on the very best routes. Diagrams
/// that people can read need far fewer.
const EFFORT: usize = 600_000;

/// Distance between the places on a side where arrows can meet it.
const SLOT: f64 = 14.0;

/// Top, right, bottom, left.
const SIDES: [Point; 4] = [point(0.0, -1.0), point(1.0, 0.0), point(0.0, 1.0), point(-1.0, 0.0)];

/// A stretch of a route, along one axis.
#[derive(Clone, Copy)]
struct Stretch {
    edge: usize,
    vertical: bool,
    /// Where it is on the other axis.
    at: f64,
    from: f64,
    to: f64,
}

/// Something that arrows can connect to: a node or a group.
struct Thing {
    rect: Rect,
    /// On the page, not relative to the box.
    outline: Vec<Point>,
    /// Where arrows aim.
    anchor: Point,
    is_node: bool,
    /// How long arrows should run straight in front of each side.
    straight: [f64; 4],
    /// The visible groups around it, and itself if it is one.
    groups: Vec<usize>,
}

/// What an edge connects, by the numbers of those things.
struct Link {
    from: usize,
    to: usize,
    style: usize,
    labelled: bool,
    in_flow: bool,
}

struct End<'a> {
    thing: usize,
    rect: Rect,
    outline: &'a [Point],
    anchor: Point,
    is_node: bool,
    /// It holds the other end, so arrows meet its border from the inside.
    inward: bool,
}

/// A place where an arrow can meet a side.
struct Slot {
    side: usize,
    at: Point,
    cost: f64,
}

struct Group {
    thing: usize,
    rect: Rect,
    /// The part of it that holds the label.
    title: Rect,
}

struct Router<'a> {
    input: &'a LayoutInput,
    arranged: &'a Arranged,
    /// All nodes, then all groups, in the order of the input.
    things: Vec<Thing>,
    links: Vec<Link>,
    /// Visible groups.
    groups: Vec<Group>,
    /// Good places for arrows to run, in order, and how much worse than the best they are.
    columns: Vec<(f64, f64)>,
    rows: Vec<(f64, f64)>,
    stretches: Vec<Stretch>,
    /// For each thing, the places in use by arrows so far: the edge, the side and where.
    taken: Vec<Vec<(usize, usize, Point)>>,
    /// Pairs of things that an arrow already connects.
    connected: HashSet<(usize, usize)>,
    /// Where the labels of straight arrows will go, so that others leave them alone.
    reserved: Vec<Rect>,

    // What is near a line: for horizontal lines, then for vertical ones.
    nodes_by: [Bands; 2],
    reserved_by: [Bands; 2],
    /// Stretches that run along a line.
    beside: [Bands; 2],
    /// Stretches that run across it.
    across: [Bands; 2],
}

pub fn route(input: &LayoutInput, arranged: &Arranged) -> Vec<PlacedEdge> {
    let mut router = Router::new(input, arranged);
    let mut routes: Vec<Vec<Point>> = vec![Vec::new(); input.edges.len()];

    // Straight ones first, then those deep inside groups, then short ones, so that others go around them.
    let mut order: Vec<(bool, Reverse<usize>, f64, usize)> = Vec::new();
    for (i, l) in router.links.iter().enumerate().filter(|(_, l)| l.from != l.to) {
        let (from, to) = (&router.things[l.from], &router.things[l.to]);
        let (dx, dy) = ((from.anchor.x - to.anchor.x).abs(), (from.anchor.y - to.anchor.y).abs());
        let depth = from.groups.iter().filter(|g| to.groups.contains(g)).count();
        order.push((dx.min(dy) > 0.5, Reverse(depth), dx + dy, i));
    }
    order.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)).then(a.3.cmp(&b.3)));
    let effort = (EFFORT / order.len().max(1)).max(400);
    let mut search = Search { effort, ..Search::default() };
    for (.., i) in order {
        routes[i] = router.connect(i, &mut search);
        router.remember(i, &routes[i]);
    }

    let mut placed: Vec<PlacedEdge> =
        routes.into_iter().map(|points| PlacedEdge { points, label: Point::default() }).collect();
    let labels = router.place_loops(&mut placed);
    router.place_labels(&mut placed, labels);
    placed
}

/// A box as (near side, far side) across a line, then along it.
fn sides(rect: &Rect, vertical: bool) -> ((f64, f64), (f64, f64)) {
    match vertical {
        true => ((rect.x, rect.right()), (rect.y, rect.bottom())),
        false => ((rect.y, rect.bottom()), (rect.x, rect.right())),
    }
}

impl<'a> Router<'a> {
    fn new(input: &'a LayoutInput, arranged: &'a Arranged) -> Router<'a> {
        let boxes = &arranged.boxes;
        let mut columns: Vec<(f64, f64)> = Vec::new();
        let mut rows: Vec<(f64, f64)> = Vec::new();
        let mut around = |rect: &Rect, by: f64, cost: f64| {
            columns.extend([(rect.x - by, cost), (rect.right() + by, cost)]);
            rows.extend([(rect.y - by, cost), (rect.bottom() + by, cost)]);
        };
        let parents = input.nodes.iter().map(|n| (n.id.as_str(), n.group.as_deref()));
        let parents: HashMap<&str, Option<&str>> =
            parents.chain(input.groups.iter().map(|g| (g.id.as_str(), g.group.as_deref()))).collect();
        let number: HashMap<&str, usize> = (input.nodes.iter().map(|n| n.id.as_str()))
            .chain(input.groups.iter().map(|g| g.id.as_str()))
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        let visible = |thing: &usize| thing.checked_sub(input.nodes.len()).is_some_and(|g| input.groups[g].visible);
        let thing = |id: &str, outline: &[Point], middle: Option<f64>| {
            let rect = boxes[id];
            let around = std::iter::successors(Some(id), |id| parents[id]).map(|id| number[id]);
            Thing {
                rect,
                outline: outline.iter().map(|p| point(p.x + rect.x, p.y + rect.y)).collect(),
                anchor: point(rect.center().x, middle.map_or(rect.center().y, |middle| rect.y + middle)),
                is_node: middle.is_some(),
                straight: [STRAIGHT; 4],
                groups: around.filter(visible).collect(),
            }
        };

        let mut things = Vec::new();
        for node in &input.nodes {
            around(&boxes[&node.id], STRAIGHT, 6.0);
            things.push(thing(&node.id, &node.outline, Some(node.middle)));
        }
        let mut nodes = Tiles::default();
        things.iter().for_each(|node: &Thing| nodes.add(node.rect));
        let room: Vec<[f64; 4]> = things.iter().map(|node| straight(&node.rect, &nodes, &things)).collect();
        things.iter_mut().zip(room).for_each(|(node, room)| node.straight = room);
        let mut groups = Vec::new();
        for g in &input.groups {
            let rect = boxes[&g.id];
            if g.visible {
                around(&rect, STRAIGHT, 6.0);
                around(&rect, -8.0, 30.0);
                let title = Rect { width: g.label_width + 16.0, height: g.label_height + 12.0, ..rect };
                groups.push(Group { thing: things.len(), rect, title });
            }
            things.push(thing(&g.id, &rectangle(rect.width, rect.height), None));
        }
        for channel in &arranged.channels {
            let lines = if channel.vertical { &mut columns } else { &mut rows };
            lines.extend(lanes(channel));
        }
        thin_out(&mut columns);
        thin_out(&mut rows);

        let links = input.edges.iter().zip(&arranged.courses).map(|(e, course)| Link {
            from: number[e.from.as_str()],
            to: number[e.to.as_str()],
            style: e.style,
            labelled: e.label_width > 0.0,
            in_flow: course.is_some(),
        });
        let all = Rect::around(things.iter().map(|t| t.rect)).grown(100.0);
        let bands = || [Bands::new(all.y, all.bottom()), Bands::new(all.x, all.right())];
        let mut nodes_by = bands();
        for (i, node) in things.iter().enumerate().filter(|(_, t)| t.is_node) {
            for vertical in [false, true] {
                let (across, _) = sides(&node.rect, vertical);
                nodes_by[usize::from(vertical)].add(across.0 - CLEAR, across.1 + CLEAR, i);
            }
        }
        Router {
            links: links.collect(),
            input,
            arranged,
            groups,
            columns,
            rows,
            stretches: Vec::new(),
            taken: vec![Vec::new(); things.len()],
            things,
            connected: HashSet::new(),
            reserved: Vec::new(),
            nodes_by,
            reserved_by: bands(),
            beside: bands(),
            across: bands(),
        }
    }

    fn end(&self, thing: usize, other: usize) -> End<'_> {
        let Thing { rect, outline, anchor, is_node, .. } = &self.things[thing];
        let inward = thing != other && self.holds(thing, other);
        End { thing, rect: *rect, outline, anchor: *anchor, is_node: *is_node, inward }
    }

    /// Whether a visible group is this thing, or somewhere around it.
    fn holds(&self, group: usize, thing: usize) -> bool {
        self.things[thing].groups.contains(&group)
    }

    /// Arrows that look alike and share an end may run together on the way there.
    fn may_merge(&self, a: usize, b: usize) -> bool {
        let (a, b) = (&self.links[a], &self.links[b]);
        // Only a flow keeps room for a label after they part.
        a.style == b.style
            && (a.from == b.from) != (a.to == b.to)
            && ((a.in_flow && b.in_flow) || !(a.labelled || b.labelled))
    }

    fn connect(&self, i: usize, search: &mut Search) -> Vec<Point> {
        let l = &self.links[i];
        let (from, to) = (self.end(l.from, l.to), self.end(l.to, l.from));
        // A label doesn't fit beside another arrow between the same two nodes, so it goes around.
        let crowded = l.labelled && self.connected.contains(&(l.from.min(l.to), l.from.max(l.to)));
        let starts = self.slots(i, &from, &to, true, crowded);
        let ends = self.slots(i, &to, &from, false, crowded);

        let mut near = Rect::around([from.rect, to.rect]).grown(240.0);
        for _ in 0..2 {
            if let Some((start, end, mut points)) = search.run(self, i, [&from, &to], &starts, &ends, near) {
                let last = points.len() - 1;
                points[0] = meet(&from, &starts[start]);
                points[last] = meet(&to, &ends[end]);
                return points;
            }
            near = near.grown(1e9);
        }
        // Boxed in on every side, which takes very small gaps.
        vec![crossing(from.outline, from.anchor, to.anchor), crossing(to.outline, to.anchor, from.anchor)]
    }

    fn slots(&self, i: usize, end: &End, other: &End, leaving: bool, crowded: bool) -> Vec<Slot> {
        let course = self.arranged.courses[i].filter(|_| !end.inward && !other.inward);
        let mut slots = Vec::new();
        for (side, out) in SIDES.into_iter().enumerate() {
            let upright = out.y == 0.0; // the side itself runs up and down
            let (rect, anchor) = (end.rect, end.anchor);
            let room = reach(end, upright);
            let mut offsets = offsets(room);
            // Straight across from the places on the other end, if they are within reach.
            let facing = if upright { other.anchor.y - anchor.y } else { other.anchor.x - anchor.x };
            let across = self::offsets(reach(other, upright)).into_iter().map(|offset| facing + offset);
            offsets.extend(across.filter(|offset| offset.abs() <= room));

            let at = |offset: f64| match upright {
                true => point(if out.x > 0.0 { rect.right() } else { rect.x }, anchor.y + offset),
                false => point(anchor.x + offset, if out.y > 0.0 { rect.bottom() } else { rect.y }),
            };
            // How far the true outline is behind the box there.
            let depth = |offset: f64| {
                let p = at(offset);
                let met = meet(end, &Slot { side, at: p, cost: 0.0 });
                (p.x - met.x).abs() + (p.y - met.y).abs()
            };
            let middle = depth(0.0);
            let pointed = room > 7.0 && depth(7.0) - middle > 2.0;
            let side_cost = course.map_or(0.0, |c| side_cost(c, out, leaving, pointed, crowded));
            for offset in offsets {
                let at = at(offset);
                // Always more than the length it could save, except on a group, where any place is as good.
                let off_middle = offset.abs() * if end.is_node { 1.25 } else { 0.1 };
                let sloping = (depth(offset) - middle).abs() * 10.0;
                let taken = self.taken[end.thing].iter().any(|(edge, taken_side, p)| {
                    let near = (p.x - at.x).abs() + (p.y - at.y).abs();
                    *taken_side == side && near < TOUCHING && !(near < 0.5 && self.may_merge(i, *edge))
                });
                let cost = side_cost + sloping + off_middle + if taken { TAKEN } else { 0.0 };
                slots.push(Slot { side, at, cost });
            }
        }
        slots
    }

    /// What an arrow meets along a line across the whole diagram.
    fn conditions(&self, i: usize, [from, to]: [&End; 2], near: &Rect, vertical: bool, at: f64, c: &mut Conditions) {
        c.clear();
        let (_, within) = sides(near, vertical);
        let direction = usize::from(vertical);
        for node in self.nodes_by[direction].at(at) {
            let (across, along) = sides(&self.things[node].rect, vertical);
            if across.0 - CLEAR < at && at < across.1 + CLEAR {
                // An arrow has to come right up to its own ends, but not run along them.
                let own = node == from.thing || node == to.thing;
                let margin = if own && across.0 < at && at < across.1 { 0.0 } else { CLEAR };
                c.blocked.push((along.0 - margin, along.1 + margin));
            }
        }
        let mut home: Option<&Rect> = None;
        for Group { thing, rect, title } in &self.groups {
            let (across, along) = sides(rect, vertical);
            let inside = across.0 < at && at < across.1;
            if inside && [from, to].iter().any(|end| end.thing == *thing && !end.inward) {
                c.blocked.push(along);
            }
            if (at - across.0).abs() < CLEAR || (at - across.1).abs() < CLEAR {
                c.slow(along.0, along.1, 5.0);
            }
            let (title_across, title_along) = sides(title, vertical);
            if title_across.0 < at && at < title_across.1 {
                c.slow(title_along.0, title_along.1, 10.0);
            }
            match (self.holds(*thing, from.thing), self.holds(*thing, to.thing)) {
                (false, false) if inside => c.slow(along.0, along.1, 3.0),
                (true, true) if home.is_none_or(|h| rect.width < h.width) => home = Some(rect),
                _ => {}
            }
        }
        // An arrow inside a group should stay there.
        if let Some(rect) = home {
            let (across, along) = sides(rect, vertical);
            if across.0 < at && at < across.1 {
                c.slow(-FAR, along.0, 2.0);
                c.slow(along.1, FAR, 2.0);
            } else {
                c.slow(-FAR, FAR, 2.0);
            }
        }
        for label in self.reserved_by[direction].at(at) {
            let (across, along) = sides(&self.reserved[label], vertical);
            if across.0 < at && at < across.1 {
                c.slow(along.0, along.1, 6.0);
            }
        }
        for s in self.beside[direction].at(at).map(|s| &self.stretches[s]) {
            let off = (s.at - at).abs();
            if off < TOUCHING && s.from < within.1 && s.to > within.0 && !(off < 0.5 && self.may_merge(i, s.edge)) {
                c.slow(s.from, s.to, 8.0);
            }
        }
        for s in self.across[direction].at(at).map(|s| &self.stretches[s]) {
            if s.from < at && at < s.to && !self.may_merge(i, s.edge) {
                c.crossings.push(s.at);
            }
        }
        c.ready();
    }

    fn remember(&mut self, i: usize, points: &[Point]) {
        for s in stretches(i, points) {
            let direction = usize::from(s.vertical);
            self.beside[direction].add(s.at - TOUCHING, s.at + TOUCHING, self.stretches.len());
            self.across[1 - direction].add(s.from, s.to, self.stretches.len());
            self.stretches.push(s);
        }
        let (e, l) = (&self.input.edges[i], &self.links[i]);
        let last = points.len() - 1;
        self.connected.insert((l.from.min(l.to), l.from.max(l.to)));
        if last == 1 && l.labelled {
            let middle = point((points[0].x + points[1].x) / 2.0, (points[0].y + points[1].y) / 2.0);
            let label = around(middle, e.label_width, e.label_height).grown(-2.0);
            for vertical in [false, true] {
                let (across, _) = sides(&label, vertical);
                self.reserved_by[usize::from(vertical)].add(across.0, across.1, self.reserved.len());
            }
            self.reserved.push(label);
        }
        for (thing, p, next) in [(l.from, points[0], points[1]), (l.to, points[last], points[last - 1])] {
            let Thing { rect, is_node, .. } = self.things[thing];
            let (dx, dy) = (next.x - p.x, next.y - p.y);
            let mut side = match dx.abs() > dy.abs() {
                true if dx > 0.0 => 1,
                true => 3,
                false if dy > 0.0 => 2,
                false => 0,
            };
            if rect.contains(next) && !is_node {
                side = (side + 2) % 4;
            }
            let on_box = match side {
                0 => point(p.x, rect.y),
                1 => point(rect.right(), p.y),
                2 => point(p.x, rect.bottom()),
                _ => point(rect.x, p.y),
            };
            self.taken[thing].push((i, side, on_box));
        }
    }

    /// Arrows from something to itself. Returns the space that their labels take.
    fn place_loops(&self, placed: &mut [PlacedEdge]) -> Tiles {
        let mut labels = Tiles::default();
        let mut earlier: HashMap<usize, usize> = HashMap::new();
        for (i, l) in self.links.iter().enumerate().filter(|(_, l)| l.from == l.to) {
            let e = &self.input.edges[i];
            let earlier = earlier.entry(l.from).or_default();
            let reach = LOOP + *earlier as f64 * LANE;
            *earlier += 1;
            let end = self.end(l.from, l.to);
            let (rect, a) = (end.rect, end.anchor);
            let above = self.arranged.loops_above.get(&e.from).copied().unwrap_or(false);
            let room = if above { rect.width / 2.0 } else { (a.y - rect.y).min(rect.bottom() - a.y) };
            let half = LANE.min(room * 0.6);
            let (first, second, label);
            if above {
                let top = rect.y - reach;
                let up = |x: f64| [crossing(end.outline, point(x, a.y), point(x, a.y - 1.0)), point(x, top)];
                (first, second) = (up(a.x - half), up(a.x + half));
                label = point(a.x, top - 2.0 - e.label_height / 2.0);
            } else {
                let far = rect.right() + reach;
                let right = |y: f64| [crossing(end.outline, point(a.x, y), point(a.x + 1.0, y)), point(far, y)];
                (first, second) = (right(a.y - half), right(a.y + half));
                label = point(far + 2.0 + e.label_width / 2.0, a.y);
            }
            placed[i] = PlacedEdge { points: vec![first[0], first[1], second[1], second[0]], label };
            labels.add(around(label, e.label_width, e.label_height).grown(2.0));
        }
        labels
    }

    fn place_labels(&self, placed: &mut [PlacedEdge], mut labels: Tiles) {
        let mut nodes = Tiles::default();
        for node in self.things.iter().filter(|t| t.is_node) {
            nodes.add(node.rect.grown(2.0));
        }
        let mut lines = Tiles::default();
        for s in &self.stretches {
            lines.add(match s.vertical {
                true => Rect { x: s.at - 2.0, y: s.from, width: 4.0, height: s.to - s.from },
                false => Rect { x: s.from, y: s.at - 2.0, width: s.to - s.from, height: 4.0 },
            });
        }

        let length = |points: &[Point]| points.windows(2).map(|p| distance(p[0], p[1])).sum::<f64>();
        let mut order: Vec<(f64, usize)> = (self.links.iter().enumerate())
            .filter(|(_, l)| l.labelled && l.from != l.to)
            .map(|(i, _)| (length(&placed[i].points), i))
            .collect();
        // Those with the least choice go first.
        order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (total, i) in order {
            let points = &placed[i].points;
            let e = &self.input.edges[i];
            let mut places: Vec<(f64, Point)> = Vec::new();
            let mut before = 0.0;
            for pair in points.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let long = distance(a, b);
                let parts = (long / 8.0).ceil().clamp(1.0, 100.0) as usize * 2;
                for part in (0..=parts).map(|n| n as f64 / parts as f64) {
                    let p = point(a.x + (b.x - a.x) * part, a.y + (b.y - a.y) * part);
                    let off_middle = ((before + long * part - total / 2.0).abs() + (part - 0.5).abs() * long) * 0.1;
                    places.push((off_middle, p));
                }
                before += long;
            }
            // From the best place on, until no other could be better.
            places.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut best = (f64::INFINITY, points[0]);
            for (off_middle, p) in places {
                if off_middle >= best.0 {
                    break;
                }
                let label = around(p, e.label_width, e.label_height);
                let covered = nodes.overlapping(&label).len() + labels.overlapping(&label).len();
                let lines = lines.overlapping(&label);
                let cost = off_middle + covered as f64 * 1000.0 + self.label_cost(i, points, &label, &lines);
                if cost < best.0 {
                    best = (cost, p);
                }
            }
            labels.add(around(best.1, e.label_width, e.label_height).grown(2.0));
            placed[i].label = best.1;
        }
    }

    /// What is wrong with a place for a label, apart from covering nodes and other labels.
    fn label_cost(&self, i: usize, points: &[Point], label: &Rect, stretches: &[usize]) -> f64 {
        let mut cost = 0.0;
        for Group { rect, title, .. } in &self.groups {
            if title.overlaps(label) {
                cost += 500.0;
            }
            let inside = rect.contains(point(label.x, label.y)) && rect.contains(point(label.right(), label.bottom()));
            if rect.overlaps(label) && !inside {
                cost += 60.0;
            }
        }
        for other in stretches.iter().map(|s| self.stretches[*s].edge).filter(|edge| *edge != i) {
            // On a stretch that arrows share, it would be unclear which one it belongs to.
            cost += if self.may_merge(i, other) { 90.0 } else { 50.0 };
        }
        let last = points.len() - 1;
        cost += points[1..last].iter().filter(|p| label.grown(10.0).contains(**p)).count() as f64 * 25.0;
        cost += if label.grown(8.0).contains(points[last]) { 150.0 } else { 0.0 };
        cost + if label.grown(4.0).contains(points[0]) { 60.0 } else { 0.0 }
    }
}

/// Where a slot is on the true outline, rather than on the box around it.
fn meet(end: &End, slot: &Slot) -> Point {
    let side = SIDES[slot.side];
    let inside = if side.x == 0.0 { point(slot.at.x, end.anchor.y) } else { point(end.anchor.x, slot.at.y) };
    crossing(end.outline, inside, point(inside.x + side.x, inside.y + side.y))
}

/// A crossing of two lines, entered in some direction.
#[derive(Clone, Copy, Default)]
struct State {
    /// The run that this belongs to; what earlier ones left behind doesn't count.
    run: u32,
    came_from: u32,
    cost: f64,
}

const NOWHERE: u32 = u32::MAX;

/// Finds the cheapest route along lines. Keeps its memory, so that the next run doesn't have to ask for it again.
#[derive(Default)]
struct Search {
    /// How many steps to take before settling for a good route instead of the best one.
    effort: usize,
    run: u32,
    states: Vec<State>,
    queue: BinaryHeap<Candidate>,
    /// For each column, then each row, where its conditions are, if they have been needed yet.
    known: Vec<u32>,
    conditions: Vec<Conditions>,
}

/// The places on one side of where an arrow goes, and the least that using one costs.
struct Goal {
    /// The direction an arrow arrives in.
    side: usize,
    area: Rect,
    cost: f64,
}

impl Goal {
    /// No route that goes on from here in this direction can cost less.
    fn remaining(&self, p: Point, side: usize) -> f64 {
        let out = |at: f64, from: f64, to: f64| if at < from { from - at } else { (to - at).min(0.0) };
        let dx = out(p.x, self.area.x, self.area.right());
        let dy = out(p.y, self.area.y, self.area.bottom());
        let ahead = |side: usize| dx * SIDES[side].x + dy * SIDES[side].y;
        let bends = match (self.side + 4 - side) % 4 {
            0 if ahead(side) < -0.01 => 4.0,
            0 if ahead((side + 1) % 4).abs() > 0.01 => 2.0,
            0 => 0.0,
            2 => 2.0,
            _ if ahead(side) < -0.01 || ahead(self.side) < -0.01 => 3.0,
            _ => 1.0,
        };
        dx.abs() + dy.abs() + bends * BEND + self.cost
    }
}

impl Search {
    /// The cheapest route between any two slots, using lines near the given area. Returns the slots it uses.
    fn run(
        &mut self,
        router: &Router,
        i: usize,
        ends: [&End; 2],
        starts: &[Slot],
        stops: &[Slot],
        near: Rect,
    ) -> Option<(usize, usize, Vec<Point>)> {
        let slots = || starts.iter().chain(stops);
        let xs = lines(&router.columns, slots().map(|s| s.at.x), near.x, near.right());
        let ys = lines(&router.rows, slots().map(|s| s.at.y), near.y, near.bottom());
        let index = |list: &[(f64, f64)], at: f64| list.partition_point(|line| line.0 < at - 0.01);
        // A state is a column, a row and a direction, packed into one number.
        let row_bits = ys.len().next_power_of_two().trailing_zeros();
        let state = |x: usize, y: usize, side: usize| ((x << row_bits | y) << 2) | side;
        let unpack = |state: usize| (state >> 2 >> row_bits, (state >> 2) & ((1 << row_bits) - 1), state & 3);
        let place = |state: usize| {
            let (x, y, _) = unpack(state);
            point(xs[x].0, ys[y].0)
        };
        let outward = |end: &End, side: usize| if end.inward { (side + 2) % 4 } else { side };

        self.run += 1;
        let run = self.run;
        self.states.resize(self.states.len().max(xs.len() << row_bits << 2), State::default());
        self.queue.clear();
        self.known.clear();
        self.known.resize(xs.len() + ys.len(), NOWHERE);
        let mut used = 0;

        // Arriving means travelling against the side that the slot is on.
        let mut arrivals: Vec<(usize, f64, usize)> = Vec::new();
        let mut goals: Vec<Goal> = Vec::new();
        for (slot, s) in stops.iter().enumerate() {
            let side = (outward(ends[1], s.side) + 2) % 4;
            arrivals.push((state(index(&xs, s.at.x), index(&ys, s.at.y), side), s.cost, slot));
            let here = Rect { x: s.at.x, y: s.at.y, width: 0.0, height: 0.0 };
            match goals.iter_mut().find(|g| g.side == side) {
                Some(goal) => {
                    goal.area = Rect::around([goal.area, here]);
                    goal.cost = goal.cost.min(s.cost);
                }
                None => goals.push(Goal { side, area: here, cost: s.cost }),
            }
        }
        arrivals.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        arrivals.dedup_by_key(|(state, ..)| *state);
        let arrival = |at: usize| arrivals.binary_search_by_key(&at, |a| a.0).ok().map(|found| &arrivals[found]);
        let remaining =
            |p: Point, side: usize| goals.iter().map(|goal| goal.remaining(p, side)).fold(f64::INFINITY, f64::min);

        let mut begins: Vec<(usize, usize)> = Vec::new();
        for (slot, s) in starts.iter().enumerate() {
            let side = outward(ends[0], s.side);
            let start = state(index(&xs, s.at.x), index(&ys, s.at.y), side);
            if self.states[start].run != run || s.cost < self.states[start].cost {
                self.states[start] = State { run, came_from: NOWHERE, cost: s.cost };
                begins.push((start, slot));
                let total = s.cost + remaining(s.at, side);
                self.queue.push(Candidate { total, cost: s.cost, state: start, done: false });
            }
        }

        // Beyond 1, it prefers getting closer over making sure that there is no cheaper way.
        let (mut haste, mut hurry) = (1.0, 0.15);
        let mut steps = 0;
        // What is better than everything in the queue doesn't have to wait in it.
        let mut next: Option<Candidate> = None;
        while let Some(Candidate { state: at, cost: known, done, .. }) = next.take().or_else(|| self.queue.pop()) {
            steps += 1;
            if steps % self.effort == 0 {
                haste += hurry;
                hurry *= 2.0;
                let states = &self.states;
                let again = |c: Candidate| match c.done {
                    true => c,
                    false => {
                        Candidate { total: states[c.state].cost + remaining(place(c.state), c.state % 4) * haste, ..c }
                    }
                };
                self.queue = std::mem::take(&mut self.queue).into_iter().map(again).collect();
            }
            let here = place(at);
            let State { came_from, cost, .. } = self.states[at];
            if done {
                let mut points = vec![here];
                let mut first = at;
                while self.states[first].came_from != NOWHERE {
                    let before = self.states[first].came_from as usize;
                    if before % 4 != first % 4 {
                        points.push(place(before));
                    }
                    first = before;
                }
                let start = begins.iter().rfind(|(state, _)| *state == first)?.1;
                points.push(starts[start].at);
                points.reverse();
                return Some((start, arrival(at)?.2, points));
            }
            let (x, y, side) = unpack(at);
            if known > cost {
                continue; // It has been reached in a better way since.
            }
            if let Some((_, extra, _)) = arrival(at) {
                self.queue.push(Candidate { total: cost + extra, cost, state: at, done: true });
            }
            let (states, queue) = (&mut self.states, &mut self.queue);
            let mut offer = |state: usize, cost: f64, p: Point| {
                let known = &mut states[state];
                if known.run != run || cost < known.cost - 1e-9 {
                    *known = State { run, came_from: at as u32, cost };
                    let total = cost + remaining(p, state & 3) * haste;
                    queue.push(Candidate { total, cost, state, done: false });
                }
            };
            // Turn, but not on the very edge of where it starts.
            if came_from != NOWHERE {
                let short = ends.iter().map(|end| too_short(&router.things[end.thing], here)).sum::<f64>() * SHORT;
                for turn in [(side + 1) % 4, (side + 3) % 4] {
                    let line = if SIDES[turn].x == 0.0 { xs[x].1 } else { ys[y].1 };
                    offer(state(x, y, turn), cost + BEND + line + short, here);
                }
            }
            // Or go on.
            let out = SIDES[side];
            let step = |at: usize, by: f64, count: usize| match by {
                0.0 => Some(at),
                _ if by > 0.0 => Some(at + 1).filter(|next| *next < count),
                _ => at.checked_sub(1),
            };
            if let (Some(nx), Some(ny)) = (step(x, out.x, xs.len()), step(y, out.y, ys.len())) {
                let p = point(xs[nx].0, ys[ny].0);
                let vertical = out.x == 0.0;
                let line = if vertical { x } else { xs.len() + y };
                if self.known[line] == NOWHERE {
                    if used == self.conditions.len() {
                        self.conditions.push(Conditions::default());
                    }
                    let at = if vertical { here.x } else { here.y };
                    router.conditions(i, ends, &near, vertical, at, &mut self.conditions[used]);
                    self.known[line] = used as u32;
                    used += 1;
                }
                let line = &self.conditions[self.known[line] as usize];
                let length = if vertical { line.cost(here.y, p.y) } else { line.cost(here.x, p.x) };
                if let Some(cost) = length.map(|length| cost + length) {
                    let state = state(nx, ny, side);
                    let known = &mut self.states[state];
                    if known.run != run || cost < known.cost - 1e-9 {
                        *known = State { run, came_from: at as u32, cost };
                        let on = Candidate { total: cost + remaining(p, side) * haste, cost, state, done: false };
                        if self.queue.peek().is_none_or(|best| on > *best) {
                            next = Some(on);
                        } else {
                            self.queue.push(on);
                        }
                    }
                }
            }
        }
        None
    }
}

/// How far from its middle a side can be used.
fn reach(end: &End, upright: bool) -> f64 {
    let (rect, anchor) = (end.rect, end.anchor);
    let room = if upright { (anchor.y - rect.y).min(rect.bottom() - anchor.y) } else { rect.width / 2.0 };
    room - 9.0
}

/// How long an arrow should run straight in front of each side of a box: less where something is close by, so that
/// it can still turn halfway.
fn straight(rect: &Rect, nodes: &Tiles, all: &[Thing]) -> [f64; 4] {
    let mut straight = [STRAIGHT; 4];
    for near in nodes.overlapping(&rect.grown(STRAIGHT * 2.0)).into_iter().map(|i| &all[i].rect) {
        let level = near.y < rect.bottom() && rect.y < near.bottom();
        let in_line = near.x < rect.right() && rect.x < near.right();
        let gaps = [
            (in_line, rect.y - near.bottom()),
            (level, near.x - rect.right()),
            (in_line, near.y - rect.bottom()),
            (level, rect.x - near.right()),
        ];
        for (side, (_, gap)) in gaps.into_iter().enumerate().filter(|(_, (facing, gap))| *facing && *gap > 0.0) {
            straight[side] = straight[side].min(gap / 2.0);
        }
    }
    straight
}

/// How much longer the stretch should be between a side of something and a corner in front of it.
fn too_short(thing: &Thing, corner: Point) -> f64 {
    let Thing { rect, straight, .. } = thing;
    let level = rect.y < corner.y && corner.y < rect.bottom();
    let in_line = rect.x < corner.x && corner.x < rect.right();
    let sides = [
        (in_line, corner.y - rect.y),
        (level, corner.x - rect.right()),
        (in_line, corner.y - rect.bottom()),
        (level, corner.x - rect.x),
    ];
    let short = sides.into_iter().zip(straight).filter(|((facing, _), _)| *facing);
    short.map(|((_, away), straight)| straight - away.abs()).fold(0.0, f64::max)
}

/// Places on a side, relative to its middle.
fn offsets(room: f64) -> Vec<f64> {
    let steps = (room / SLOT).floor().clamp(0.0, 6.0) as i32;
    let mut offsets: Vec<f64> = (-steps..=steps).map(|n| f64::from(n) * SLOT).collect();
    if steps == 0 && room > 6.0 {
        offsets.extend([room, -room]);
    }
    offsets
}

/// What it costs to use a side of something in a flow, where arrows normally leave and arrive along the flow.
fn side_cost(course: Course, out: Point, leaving: bool, pointed: bool, crowded: bool) -> f64 {
    let Course { forward, back, short } = course;
    let with_flow = out.x * forward.x + out.y * forward.y;
    let sideways = with_flow == 0.0;
    if crowded && !sideways {
        return 150.0;
    }
    if crowded || (back && sideways) {
        return 0.0;
    }
    let facing = (with_flow > 0.0) == leaving;
    match (back, sideways, facing) {
        (true, _, true) => 60.0,
        (true, _, false) => 20.0,
        // Corners of a diamond are made for this.
        (false, true, _) if pointed => 0.0,
        (false, true, _) => {
            if short {
                120.0
            } else {
                18.0
            }
        }
        (false, _, true) => 0.0,
        (false, _, false) => 250.0,
    }
}

/// Parallel lines in a channel, the best one in the middle.
fn lanes(channel: &Channel) -> Vec<(f64, f64)> {
    let Channel { from, to, best, .. } = *channel;
    let mut lanes = vec![(best, 0.0)];
    for n in 1..=12 {
        let off = f64::from(n) * LANE;
        lanes.extend(
            [best - off, best + off]
                .into_iter()
                .filter(|at| from + 10.0 <= *at && *at <= to - 10.0)
                .map(|at| (at, off * 0.2)),
        );
    }
    lanes
}

/// Puts lines in order, leaving out those right beside a better one: two arrows couldn't use both anyway.
fn thin_out(lines: &mut Vec<(f64, f64)>) {
    const BESIDE: f64 = TOUCHING * 0.75;
    tidy(lines);
    let mut kept: Vec<(f64, f64)> = Vec::new();
    for line in lines.iter() {
        match kept.last_mut() {
            Some(last) if line.0 - last.0 < BESIDE => {
                if line.1 < last.1 {
                    *last = *line;
                }
            }
            _ => kept.push(*line),
        }
    }
    *lines = kept;
}

/// Puts lines in order, with only the best of those in the same place.
fn tidy(lines: &mut Vec<(f64, f64)>) {
    lines.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    lines.dedup_by(|b, a| b.0 - a.0 < 0.01);
}

/// The lines to search: the usual ones within the area, and those that the slots are on.
fn lines(usual: &[(f64, f64)], slots: impl Iterator<Item = f64>, from: f64, to: f64) -> Vec<(f64, f64)> {
    let within = usual.partition_point(|line| line.0 < from)..usual.partition_point(|line| line.0 <= to);
    let mut lines: Vec<(f64, f64)> = usual[within].iter().copied().chain(slots.map(|at| (at, 3.0))).collect();
    tidy(&mut lines);
    lines
}

/// What is on a line across the diagram. Everything is in order once it is `ready`.
#[derive(Default)]
struct Conditions {
    /// Where no arrow can go, without overlaps.
    blocked: Vec<(f64, f64)>,
    /// Places where every pixel starts to count more, or less.
    changes: Vec<(f64, f64)>,
    /// For each of those, how much extra a pixel counts from there on, and what the line adds up to until there.
    totals: Vec<(f64, f64)>,
    crossings: Vec<f64>,
}

impl Conditions {
    fn clear(&mut self) {
        self.blocked.clear();
        self.changes.clear();
        self.totals.clear();
        self.crossings.clear();
    }

    /// Makes every pixel between two places count this many times.
    fn slow(&mut self, from: f64, to: f64, times: f64) {
        self.changes.extend([(from, times - 1.0), (to, 1.0 - times)]);
    }

    fn ready(&mut self) {
        let first = |a: &(f64, f64), b: &(f64, f64)| a.0.total_cmp(&b.0);
        self.crossings.sort_unstable_by(f64::total_cmp);
        self.blocked.sort_unstable_by(first);
        self.blocked.dedup_by(|next, last| {
            let joined = next.0 <= last.1;
            if joined {
                last.1 = last.1.max(next.1);
            }
            joined
        });
        self.changes.sort_unstable_by(first);
        let (mut extra, mut total, mut at) = (0.0, 0.0, 0.0);
        for (place, change) in &self.changes {
            total += extra * (place - at);
            extra += change;
            at = *place;
            self.totals.push((extra, total));
        }
    }

    /// What slow places add to the line from its start up to here.
    fn extra(&self, at: f64) -> f64 {
        match self.changes.partition_point(|change| change.0 <= at).checked_sub(1) {
            Some(last) => self.totals[last].1 + self.totals[last].0 * (at - self.changes[last].0),
            None => 0.0,
        }
    }

    /// What it costs to go from one point on the line to another, if that is possible.
    fn cost(&self, a: f64, b: f64) -> Option<f64> {
        let (from, to) = (a.min(b), a.max(b));
        let next = self.blocked.partition_point(|(_, end)| *end <= from + 0.01);
        if self.blocked.get(next).is_some_and(|(start, _)| *start < to - 0.01) {
            return None;
        }
        let crossed = |end: f64| self.crossings.partition_point(|at| *at <= end);
        let crossings = crossed(to) - crossed(from);
        let slow = if self.changes.is_empty() { 0.0 } else { (self.extra(to) - self.extra(from)).max(0.0) };
        Some(to - from + slow + crossings as f64 * CROSSING)
    }
}

/// A state to look at next; the queue gives the cheapest first.
struct Candidate {
    /// What the whole route will cost, at least.
    total: f64,
    cost: f64,
    state: usize,
    /// It only has to arrive.
    done: bool,
}

impl Ord for Candidate {
    fn cmp(&self, other: &Self) -> Ordering {
        other.total.total_cmp(&self.total).then(other.state.cmp(&self.state)).then(self.done.cmp(&other.done))
    }
}

impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Candidate {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Candidate {}

fn stretches(edge: usize, points: &[Point]) -> impl Iterator<Item = Stretch> {
    points.windows(2).map(move |pair| {
        let (a, b) = (pair[0], pair[1]);
        let vertical = (a.x - b.x).abs() < (a.y - b.y).abs();
        let (at, from, to) = if vertical { (a.x, a.y, b.y) } else { (a.y, a.x, b.x) };
        Stretch { edge, vertical, at, from: from.min(to), to: from.max(to) }
    })
}

fn around(center: Point, width: f64, height: f64) -> Rect {
    Rect { x: center.x - width / 2.0, y: center.y - height / 2.0, width, height }
}

fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}
