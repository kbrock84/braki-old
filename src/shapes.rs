use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

pub const fn point(x: f64, y: f64) -> Point {
    Point { x, y }
}

pub type IconPlace = fn(f64, f64) -> (Point, f64);

/// A node shape. All coordinates are relative to the top left of its box, and
/// every function takes a width and a height.
#[derive(Clone, Copy)]
pub struct Shape {
    /// Box needed around a block of text of the given size.
    pub size: fn(f64, f64) -> (f64, f64),
    /// Closed outline. Arrows stop here, and it is what gets drawn unless `path` is given.
    pub outline: fn(f64, f64) -> Vec<Point>,
    /// SVG path data for the outline, when it has curves.
    pub path: Option<fn(f64, f64) -> String>,
    /// SVG path data for extra lines drawn on top, unfilled.
    pub detail: Option<fn(f64, f64) -> String>,
    /// Where the text is centred.
    pub text_center: fn(f64, f64) -> Point,
    /// The height that arrows from the side aim at.
    pub middle: fn(f64, f64) -> f64,
    /// Details become ruled rows under a header, rather than small text under the label.
    pub rows: bool,
    /// SVG path data for a symbol drawn on top, filled.
    pub glyph: Option<fn(f64, f64) -> String>,
    /// The text sits beside the drawing, on the page, rather than inside it.
    pub text_outside: bool,
    /// Where an icon goes: its middle and its size. Otherwise it goes beside the text.
    pub icon_at: Option<IconPlace>,
    /// Draw only the text.
    pub bare: bool,
}

impl Default for Shape {
    fn default() -> Self {
        Shape {
            size: |w, h| (w + 32.0, h + 24.0),
            outline: rectangle,
            path: None,
            detail: None,
            text_center: |w, h| point(w / 2.0, h / 2.0),
            middle: |_, h| h / 2.0,
            rows: false,
            glyph: None,
            icon_at: None,
            text_outside: false,
            bare: false,
        }
    }
}

const CAP: f64 = 7.0; // depth of a cylinder's rim
const AVATAR: f64 = 22.0; // radius of the circle around a person
const FOLD: f64 = 12.0; // a page's turned corner
const BEHIND: f64 = 5.0; // how far each page sticks out from behind the next
const BAR: f64 = 15.0; // the top of a window
const TAIL: f64 = 9.0; // the point of a speech bubble

pub fn built_in_shapes() -> [(&'static str, Shape); 21] {
    let base = Shape::default();
    [
        ("box", base),
        ("round", Shape { path: Some(|w, h| rounded(w, h, 8f64.min(w / 2.0).min(h / 2.0), 0.0)), ..base }),
        (
            "pill",
            Shape {
                size: |w, h| (w + h + 44.0, h + 20.0),
                outline: |w, h| {
                    let r = w.min(h) / 2.0;
                    let mut points = arc((w - r, h / 2.0), (r, h / 2.0), -0.25, 0.25, 16);
                    points.extend(arc((r, h / 2.0), (r, h / 2.0), 0.25, 0.75, 16));
                    points
                },
                path: Some(|w, h| rounded(w, h, w.min(h) / 2.0, 0.0)),
                ..base
            },
        ),
        (
            "circle",
            Shape {
                size: |w, h| {
                    let d = (w.hypot(h) + 18.0).max(48.0);
                    (d, d)
                },
                outline: ellipse,
                path: Some(|w, h| {
                    let (x, y) = (w / 2.0, h / 2.0);
                    format!("M0,{y}A{x},{y} 0 1 1 {w},{y}A{x},{y} 0 1 1 0,{y}Z")
                }),
                ..base
            },
        ),
        (
            "diamond",
            Shape {
                size: |w, h| (w * 1.5 + 36.0, h * 2.4 + 24.0),
                outline: |w, h| polygon(&[(w / 2.0, 0.0), (w, h / 2.0), (w / 2.0, h), (0.0, h / 2.0)]),
                ..base
            },
        ),
        (
            "triangle",
            Shape {
                size: |w, h| (w * 1.7 + 44.0, h * 2.0 + 36.0),
                outline: |w, h| polygon(&[(w / 2.0, 0.0), (w, h), (0.0, h)]),
                text_center: |w, h| point(w / 2.0, h * 0.69),
                ..base
            },
        ),
        (
            "hexagon",
            Shape {
                size: |w, h| (w + 52.0, h + 24.0),
                outline: |w, h| {
                    let c = 14f64.min(w / 4.0);
                    polygon(&[(c, 0.0), (w - c, 0.0), (w, h / 2.0), (w - c, h), (c, h), (0.0, h / 2.0)])
                },
                ..base
            },
        ),
        (
            "octagon",
            Shape {
                size: |w, h| (w + 40.0, h + 26.0),
                outline: |w, h| {
                    let c = 12f64.min(w / 4.0).min(h / 3.0);
                    let (r, b) = (w - c, h - c);
                    polygon(&[(c, 0.0), (r, 0.0), (w, c), (w, b), (r, h), (c, h), (0.0, b), (0.0, c)])
                },
                ..base
            },
        ),
        (
            "slant",
            Shape {
                size: |w, h| (w + 56.0, h + 24.0),
                outline: |w, h| {
                    let c = 16f64.min(w / 4.0);
                    polygon(&[(c, 0.0), (w, 0.0), (w - c, h), (0.0, h)])
                },
                ..base
            },
        ),
        (
            "cylinder",
            Shape {
                size: |w, h| (w + 36.0, h + 24.0 + CAP * 2.0),
                outline: |w, h| {
                    let mut points = arc((w / 2.0, CAP), (w / 2.0, CAP), 0.5, 1.0, 16);
                    points.extend(arc((w / 2.0, h - CAP), (w / 2.0, CAP), 0.0, 0.5, 16));
                    points
                },
                path: Some(|w, h| {
                    let (x, b) = (w / 2.0, h - CAP);
                    format!("M0,{CAP}A{x},{CAP} 0 0 1 {w},{CAP}V{b}A{x},{CAP} 0 0 1 0,{b}Z")
                }),
                detail: Some(|w, _| format!("M0,{CAP}A{},{CAP} 0 0 0 {w},{CAP}", w / 2.0)),
                text_center: |w, h| point(w / 2.0, h / 2.0 + CAP / 2.0),
                ..base
            },
        ),
        (
            "tube",
            Shape {
                size: |w, h| (w + 32.0 + CAP * 2.0, h + 24.0),
                outline: |w, h| {
                    let mut points = arc((CAP, h / 2.0), (CAP, h / 2.0), 0.25, 0.75, 16);
                    points.extend(arc((w - CAP, h / 2.0), (CAP, h / 2.0), -0.25, 0.25, 16));
                    points
                },
                path: Some(|w, h| {
                    let (r, y) = (w - CAP, h / 2.0);
                    format!("M{CAP},0H{r}A{CAP},{y} 0 0 1 {r},{h}H{CAP}A{CAP},{y} 0 0 1 {CAP},0Z")
                }),
                detail: Some(|w, h| format!("M{0},0A{CAP},{1} 0 0 0 {0},{h}", w - CAP, h / 2.0)),
                text_center: |w, h| point(w / 2.0 - CAP / 2.0, h / 2.0),
                ..base
            },
        ),
        (
            "page",
            Shape {
                size: |w, h| (w + 32.0 + FOLD, h + 26.0),
                outline: |w, h| polygon(&[(0.0, 0.0), (w - FOLD, 0.0), (w, FOLD), (w, h), (0.0, h)]),
                detail: Some(|w, _| format!("M{},0V{FOLD}H{w}", w - FOLD)),
                ..base
            },
        ),
        (
            "cloud",
            Shape {
                size: |w, h| (w * 1.2 + 44.0, h * 1.3 + 40.0),
                outline: ellipse,
                path: Some(|w, h| {
                    const CURVES: [[(f64, f64); 3]; 4] = [
                        [(-0.04, 0.96), (-0.05, 0.5), (0.13, 0.46)],
                        [(0.08, 0.14), (0.32, 0.02), (0.42, 0.18)],
                        [(0.5, -0.08), (0.8, -0.04), (0.81, 0.3)],
                        [(1.03, 0.28), (1.07, 0.9), (0.82, 0.94)],
                    ];
                    let mut d = format!("M{},{}", 0.2 * w, 0.94 * h);
                    for curve in CURVES {
                        let [a, b, c] = curve.map(|(x, y)| format!("{},{}", x * w, y * h));
                        d += &format!("C{a} {b} {c}");
                    }
                    d + "Z"
                }),
                text_center: |w, h| point(w / 2.0, h * 0.58),
                ..base
            },
        ),
        (
            "person",
            Shape {
                size: |w, h| ((w + 8.0).max(AVATAR * 2.0), h + AVATAR * 2.0 + 6.0),
                outline: around_badge,
                path: Some(|w, _| circle(w / 2.0, AVATAR, AVATAR)),
                glyph: Some(|w, _| {
                    let x = w / 2.0;
                    let head = circle(x, AVATAR - 5.5, 6.5);
                    // Shoulders, cut off below by a circle just inside the outer one.
                    let body = format!(
                        "M{},{}c3,-4 8.5,-5.5 15,-5.5s12,1.5 15,5.5a17.5,17.5 0 0 1 -30,0Z",
                        x - 15.0,
                        AVATAR + 9.0
                    );
                    head + &body
                }),
                text_center: |w, h| point(w / 2.0, (h + AVATAR * 2.0 + 4.0) / 2.0),
                middle: |_, _| AVATAR,
                text_outside: true,
                ..base
            },
        ),
        (
            "badge",
            Shape {
                size: |w, h| ((w + 8.0).max(AVATAR * 2.0), h + AVATAR * 2.0 + 6.0),
                outline: around_badge,
                path: Some(|w, _| circle(w / 2.0, AVATAR, AVATAR)),
                icon_at: Some(|w, _| (point(w / 2.0, AVATAR), 24.0)),
                text_center: |w, h| point(w / 2.0, (h + AVATAR * 2.0 + 4.0) / 2.0),
                middle: |_, _| AVATAR,
                text_outside: true,
                ..base
            },
        ),
        (
            "pages",
            Shape {
                size: |w, h| (w + 32.0 + BEHIND * 2.0, h + 24.0 + BEHIND * 2.0),
                outline: |w, h| {
                    let b = BEHIND * 2.0;
                    polygon(&[(b, 0.0), (w, 0.0), (w, h - b), (w - b, h - b), (w - b, h), (0.0, h), (0.0, b), (b, b)])
                },
                path: Some(|w, h| {
                    let page = |n: f64| {
                        let (by, right, bottom) = (n * BEHIND, w - (2.0 - n) * BEHIND, h - n * BEHIND);
                        let top = (2.0 - n) * BEHIND;
                        // Only what shows from behind the page in front of it.
                        format!("M{by},{}V{top}H{right}V{bottom}H{}", top + BEHIND, right - BEHIND)
                    };
                    let (b, right) = (BEHIND * 2.0, w - BEHIND * 2.0);
                    format!("{}{}M0,{b}H{right}V{h}H0Z", page(2.0), page(1.0))
                }),
                text_center: |w, h| point(w / 2.0 - BEHIND, h / 2.0 + BEHIND),
                ..base
            },
        ),
        (
            "window",
            Shape {
                size: |w, h| (w + 36.0, h + 22.0 + BAR),
                path: Some(|w, h| rounded(w, h, 6.0, 0.0)),
                detail: Some(|w, _| format!("M0,{BAR}H{w}M9,7.5h.01M15,7.5h.01M21,7.5h.01")),
                text_center: |w, h| point(w / 2.0, (h + BAR) / 2.0),
                ..base
            },
        ),
        (
            "frame",
            Shape {
                size: |w, h| (w + 44.0, h + 24.0),
                detail: Some(|w, h| format!("M8,0V{h}M{},0V{h}", w - 8.0)),
                ..base
            },
        ),
        (
            "bubble",
            Shape {
                size: |w, h| (w + 32.0, h + 22.0 + TAIL),
                outline: |w, h| {
                    let b = h - TAIL;
                    polygon(&[(0.0, 0.0), (w, 0.0), (w, b), (30.0, b), (16.0, h), (16.0, b), (0.0, b)])
                },
                path: Some(|w, h| {
                    let (r, b) = (10f64.min((h - TAIL) / 2.0), h - TAIL);
                    let (right, low) = (w - r, b - r);
                    format!(
                        "M{r},0H{right}A{r},{r} 0 0 1 {w},{r}V{low}A{r},{r} 0 0 1 {right},{b}H30L16,{h}V{b}H{r}\
                         A{r},{r} 0 0 1 0,{low}V{r}A{r},{r} 0 0 1 {r},0Z"
                    )
                }),
                text_center: |w, h| point(w / 2.0, (h - TAIL) / 2.0),
                middle: |_, h| (h - TAIL) / 2.0,
                ..base
            },
        ),
        ("table", Shape { size: |w, h| (w + 24.0, h), path: Some(|w, h| rounded(w, h, 6.0, 0.0)), rows: true, ..base }),
        ("plain", Shape { size: |w, h| (w + 12.0, h + 8.0), text_outside: true, bare: true, ..base }),
    ]
}

/// A circle, and the name underneath.
fn around_badge(w: f64, h: f64) -> Vec<Point> {
    let mut points = arc((w / 2.0, AVATAR), (AVATAR, AVATAR), 0.375, 1.125, 32);
    let name = AVATAR * 2.0 + 2.0;
    points.extend(polygon(&[(w, name), (w, h), (0.0, h), (0.0, name)]));
    points
}

fn polygon(points: &[(f64, f64)]) -> Vec<Point> {
    points.iter().map(|&(x, y)| point(x, y)).collect()
}

pub fn rectangle(w: f64, h: f64) -> Vec<Point> {
    polygon(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)])
}

fn ellipse(w: f64, h: f64) -> Vec<Point> {
    arc((w / 2.0, h / 2.0), (w / 2.0, h / 2.0), 0.0, 1.0, 48)
}

/// Points along an elliptical arc; angles in turns, clockwise from the right.
fn arc((cx, cy): (f64, f64), (rx, ry): (f64, f64), from: f64, to: f64, steps: u32) -> Vec<Point> {
    (0..=steps)
        .map(|i| {
            let angle = (from + (to - from) * f64::from(i) / f64::from(steps)) * TAU;
            point(cx + rx * angle.cos(), cy + ry * angle.sin())
        })
        .collect()
}

fn circle(x: f64, y: f64, r: f64) -> String {
    format!("M{},{y}a{r},{r} 0 1 1 {d},0a{r},{r} 0 1 1 -{d},0Z", x - r, d = r * 2.0)
}

fn rounded(w: f64, h: f64, r: f64, top: f64) -> String {
    let (right, bottom, below) = (w - r, h - r, top + r);
    format!(
        "M{r},{top}H{right}A{r},{r} 0 0 1 {w},{below}V{bottom}A{r},{r} 0 0 1 {right},{h}\
         H{r}A{r},{r} 0 0 1 0,{bottom}V{below}A{r},{r} 0 0 1 {r},{top}Z"
    )
}

/// Where the line from inside a closed outline towards `toward` crosses it.
pub fn crossing(outline: &[Point], inside: Point, toward: Point) -> Point {
    let (dx, dy) = (toward.x - inside.x, toward.y - inside.y);
    let mut best = 0.0;
    for (i, a) in outline.iter().enumerate() {
        let b = outline[(i + 1) % outline.len()];
        let (ex, ey) = (b.x - a.x, b.y - a.y);
        let cross = dx * ey - dy * ex;
        if cross.abs() < 1e-9 {
            continue;
        }
        let t = ((a.x - inside.x) * ey - (a.y - inside.y) * ex) / cross;
        let u = ((a.x - inside.x) * dy - (a.y - inside.y) * dx) / cross;
        // The farthest crossing, so concave outlines don't catch arrows inside themselves.
        if t > best && (-1e-9..=1.0 + 1e-9).contains(&u) {
            best = t;
        }
    }
    point(inside.x + dx * best, inside.y + dy * best)
}
