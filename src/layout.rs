use std::collections::HashMap;

use crate::arrange::arrange;
use crate::placing::Placing;
use crate::resolve::Lines;
use crate::route::route;
use crate::sequence::sequence;
use crate::shapes::{Point, point};

/// A rectangle, placed by its top left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn center(&self) -> Point {
        point(self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    pub fn contains(&self, p: Point) -> bool {
        (self.x..=self.x + self.width).contains(&p.x) && (self.y..=self.y + self.height).contains(&p.y)
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    pub fn grown(&self, by: f64) -> Rect {
        Rect { x: self.x - by, y: self.y - by, width: self.width + by * 2.0, height: self.height + by * 2.0 }
    }

    pub fn moved(&self, by: Point) -> Rect {
        Rect { x: self.x + by.x, y: self.y + by.y, ..*self }
    }

    pub fn overlaps(&self, other: &Rect) -> bool {
        self.x < other.right() && other.x < self.right() && self.y < other.bottom() && other.y < self.bottom()
    }

    /// The smallest rectangle around some others; empty if there are none.
    pub fn around(rects: impl IntoIterator<Item = Rect>) -> Rect {
        let all = rects.into_iter().reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            let right = (a.x + a.width).max(b.x + b.width);
            let bottom = (a.y + a.height).max(b.y + b.height);
            Rect { x, y, width: right - x, height: bottom - y }
        });
        all.unwrap_or(Rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 })
    }
}

#[derive(Debug)]
pub struct LayoutNode {
    pub id: String,
    pub kind: String,
    pub width: f64,
    pub height: f64,
    pub group: Option<String>,
    /// The node's outline, relative to its top left corner.
    pub outline: Vec<Point>,
    /// The height that lines up with other nodes in a row, measured from the top.
    pub middle: f64,
}

/// A group, or a row, column or grid, which is only there to place things.
#[derive(Debug)]
pub struct LayoutGroup {
    pub id: String,
    pub group: Option<String>,
    pub label_width: f64,
    pub label_height: f64,
    pub visible: bool,
    pub placing: Placing,
    /// What is directly inside.
    pub lines: Lines,
}

#[derive(Debug)]
pub struct LayoutEdge {
    pub from: String,
    pub to: String,
    pub label_width: f64,
    pub label_height: f64,
    /// The visible group that the edge was written in.
    pub group: Option<String>,
    /// Edges with the same number are drawn alike, so those with a common end may run together.
    pub style: usize,
}

#[derive(Debug)]
pub struct LayoutInput {
    pub nodes: Vec<LayoutNode>,
    pub groups: Vec<LayoutGroup>,
    /// In source order.
    pub edges: Vec<LayoutEdge>,
    /// How the diagram itself places what is directly inside it.
    pub placing: Placing,
    pub lines: Lines,
}

#[derive(Clone, Debug, Default)]
pub struct PlacedEdge {
    /// At least two. Corners are drawn rounded.
    pub points: Vec<Point>,
    /// Centre of the label.
    pub label: Point,
}

/// Positions may be anywhere on the plane; the renderer crops to fit.
#[derive(Debug, Default)]
pub struct Placement {
    pub nodes: HashMap<String, Rect>,
    /// Groups left out are not drawn.
    pub groups: HashMap<String, Rect>,
    /// One per input edge, in the same order.
    pub edges: Vec<PlacedEdge>,
    /// Faint background lines, such as lifelines.
    pub guides: Vec<(Point, Point)>,
}

/// Fails with a readable message if the diagram can't be laid out this way.
pub type Layout = fn(&LayoutInput) -> Result<Placement, String>;

pub const BUILT_IN_LAYOUTS: [(&str, Layout); 2] = [("flow", flow), ("sequence", sequence)];

/// Boxes are placed first, from the inside out; then arrows find their way between them.
fn flow(input: &LayoutInput) -> Result<Placement, String> {
    let arranged = arrange(input);
    let edges = route(input, &arranged);
    let mut boxes = arranged.boxes;
    let mut take = |id: &String| boxes.remove(id).map(|rect| (id.clone(), rect));
    Ok(Placement {
        nodes: input.nodes.iter().filter_map(|n| take(&n.id)).collect(),
        groups: input.groups.iter().filter(|g| g.visible).filter_map(|g| take(&g.id)).collect(),
        edges,
        guides: Vec::new(),
    })
}
