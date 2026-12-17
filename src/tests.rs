use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use indexmap::IndexMap;

use crate::diagnostics::{Reporter, Severity, Source};
use crate::icons::{BUILT_IN_ICONS, OTHER_NAMES};
use crate::layout::{BUILT_IN_LAYOUTS, LayoutEdge, LayoutGroup, LayoutInput, LayoutNode, PlacedEdge, Placement, Rect};
use crate::looks::{COLORS, Color, Look};
use crate::placing::Arrangement;
use crate::resolve::{BUILT_IN_TYPES, Diagram, Vocabulary, resolve};
use crate::route::STRAIGHT;
use crate::shapes::{Point, Shape, built_in_shapes, point, rectangle};
use crate::{FileOpener, Format, Options, Plugin, Rendered, render};

fn model(text: &str) -> (Diagram, Vec<String>) {
    let vocabulary = Vocabulary {
        shapes: built_in_shapes().iter().map(|(name, _)| name.to_string()).collect(),
        icons: BUILT_IN_ICONS.iter().map(|(name, _)| name.to_string()).collect(),
        layouts: BUILT_IN_LAYOUTS.iter().map(|(name, _)| name.to_string()).collect(),
        colors: COLORS.iter().map(|(name, color)| (name.to_string(), *color)).collect::<IndexMap<_, _>>(),
        types: Vec::new(),
    };
    let mut reporter = Reporter::default();
    let source = Rc::new(Source { name: "test.braki".to_string(), text: text.to_string() });
    let open = |_: &str, _: &Source| Err("no files".to_string());
    let diagram = resolve(source, &mut reporter, &vocabulary, &open, &HashMap::new());
    (diagram, reporter.diagnostics.into_iter().map(|d| d.message).collect())
}

/// Arrows as `from -label-> to`, with labels in place of generated ids.
fn arrows(text: &str) -> Vec<String> {
    let (diagram, _) = model(text);
    let label = |id: &str| {
        let nodes = diagram.nodes.iter().map(|n| (&n.id, &n.label));
        let mut all = nodes.chain(diagram.groups.iter().map(|g| (&g.id, &g.label)));
        all.find(|(other, _)| *other == id).map(|(_, label)| label.clone()).unwrap()
    };
    let show = |e: &crate::resolve::Edge| {
        let line = if e.look.dashed { '~' } else { '-' };
        let colon = if e.outcome.is_empty() || e.label.is_empty() { "" } else { ": " };
        let (start, end) = (if e.arrow_start { "<" } else { "" }, if e.arrow_end { ">" } else { "" });
        format!("{} {start}{line}{}{colon}{}{line}{end} {}", label(&e.from), e.outcome, e.label, label(&e.to))
    };
    diagram.edges.iter().map(show).collect()
}

fn look(text: &str) -> Look {
    model(text).0.nodes.remove(0).look
}

fn label(text: &str) -> String {
    model(text).0.nodes.remove(0).label
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Renders as if from a file in the given folder.
fn render_in(folder: &Path, text: &str, allow_code: bool) -> Rendered {
    let files = FileOpener::new(folder, allow_code);
    let name = folder.join("test.braki").to_string_lossy().into_owned();
    render(text, &Options { name, open: Box::new(move |path, from| files.open(path, from)), ..Options::default() })
}

fn errors(rendered: &Rendered) -> Vec<String> {
    rendered.diagnostics.iter().filter(|d| d.severity == Severity::Error).map(|d| d.to_string()).collect()
}

#[track_caller]
fn assert_error(text: &str, expected: &str) {
    let found = errors(&render_in(&root().join("examples"), text, false)).join("\n");
    assert!(found.contains(expected), "expected {expected:?} from {text:?}, got: {found}");
}

#[track_caller]
fn assert_clean(text: &str) -> String {
    let rendered = render(text, &Options::default());
    assert_eq!(errors(&rendered), Vec::<String>::new(), "{text}");
    rendered.output.unwrap()
}

fn temp_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("braki-test-{}-{name}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn reads_every_kind_of_arrow() {
    for (source, expected) in [
        ("[a]>[b]", "a --> b"),
        ("[a]<[b]", "b --> a"),
        ("[a]<>[b]", "a <--> b"),
        ("[a]-[b]", "a -- b"),
        ("[a]->[b]", "a --> b"),
        ("[a]-->[b]", "a --> b"),
        ("[a]<-[b]", "b --> a"),
        ("[a]<->[b]", "a <--> b"),
        ("[a]-save it>[b]", "a -save it-> b"),
        ("[a] -save it-> [b]", "a -save it-> b"),
        ("[a]<save it-[b]", "b -save it-> a"),
        ("[a]<sync>[b]", "a <-sync-> b"),
        ("[a]-knows-[b]", "a -knows- b"),
        ("[a]~later~>[b]", "a ~later~> b"),
        ("[a]~>[b]", "a ~~> b"),
        ("[a]~[b]", "a ~~ b"),
        ("[a]-read-only copy>[b]", "a -read-only copy-> b"),
        ("[a]<read-only copy-[b]", "b -read-only copy-> a"),
        ("[a]-\"x > [y]\">[b]", "a -x > [y]-> b"),
        ("[a]-go>(red)[b]", "a -go-> b"),
        ("[a]<go-(red)[b]", "b -go-> a"),
    ] {
        assert_eq!(arrows(source), [expected], "{source}");
    }
}

#[test]
fn chains_and_lists_connect_as_written() {
    assert_eq!(arrows("[a], [b] > [c], [d]"), ["a --> c", "a --> d", "b --> c", "b --> d"]);
    assert_eq!(arrows("[a]\n  > [b] // then\n  -done> [c]"), ["a --> b", "b -done-> c"]);
    assert_eq!(arrows("a = [a] > [b]\n{a} > [c]"), ["a --> b", "a --> c"]);
}

#[test]
fn outcomes_label_the_arrow_leaving_the_decision() {
    let source = "a=[a]\nok=if[ok]\n{a}>{ok:yes}-save>[b]\n{a}>{ok:no}>[c]";
    assert_eq!(arrows(source), ["a --> ok", "ok -yes: save-> b", "ok -no-> c"]);
    assert_eq!(arrows("ok=if[ok]\n[b]<{ok:yes}<[a]"), ["ok -yes-> b", "a --> ok"]);
    assert!(model("ok=if[ok]\n[a]>{ok:yes}").1[0].contains("outcome has no arrow"));
}

#[test]
fn text_is_kept_word_for_word() {
    assert_eq!(label(r#"[a [b] "c" // http://x]"#), r#"a [b] "c" // http://x"#);
    assert_eq!(label(r"[a \] \$ \|\nb \x]"), "a ] $ |\nb \\x");
    assert_eq!(label("[one  \n    two]"), "one\ntwo");
    assert_eq!(label("[日本 é]"), "日本 é");
    assert_eq!(label("[\"Hit: ${msg}\"]\nmsg = \"no ${why}\"\nwhy = \"reason\""), "Hit: no reason");
    let (diagram, _) = model(r#"[users | id: uuid | "a | b"]"#);
    assert_eq!(
        (diagram.nodes[0].label.as_str(), &diagram.nodes[0].details[..]),
        ("users", &["id: uuid".to_string(), "a | b".to_string()][..])
    );
}

#[test]
fn later_looks_win() {
    let layered = look("q = (pill red)\nq(blue thick)\na = q[x](green)\n{a}(dashed) > [b]");
    assert_eq!(layered.shape.as_deref(), Some("pill"));
    assert_eq!(layered.color, Color::from_hex("#2f9e5b"));
    assert!(layered.thick && layered.dashed);
    assert_eq!(look("if(triangle)\nif[x]").shape.as_deref(), Some("triangle"));
    let built = look("brand = (#abc)\nservice = (hexagon brand)\nservice[x]");
    assert_eq!((built.shape.as_deref(), built.color), (Some("hexagon"), Color::from_hex("#aabbcc")));
    let (diagram, _) = model("async = (purple dashed)\n[a]>(async thick)[b]");
    let edge = &diagram.edges[0].look;
    assert!(edge.dashed && edge.thick && edge.color == Color::from_hex("#8257d9"));
}

#[test]
fn types_and_nodes_may_share_a_name() {
    assert_eq!(arrows("db = db[db]\n[a]>{db}"), ["a --> db"]);
}

#[test]
fn links_cannot_run_code() {
    assert_eq!(look("[x](https://a.b/c?d=1)").href.as_deref(), Some("https://a.b/c?d=1"));
    assert_error("[x](javascript:alert(1))", "plain words");
}

#[test]
fn groups_hold_what_is_made_or_listed_inside() {
    let (diagram, messages) = model("a=[a]\nb=[b]\ng = group[G]{\n  {a}\n  c = [c]\n  {c} > {b}\n}\n{g} > {b}");
    assert!(messages.is_empty());
    let groups: Vec<_> = diagram.nodes.iter().map(|n| (n.label.as_str(), n.group.as_deref())).collect();
    assert_eq!(groups, [("a", Some("g")), ("b", None), ("c", Some("g"))]);

    let (nested, _) = model("group[o]{ group[i]{ [x], [y] } }");
    assert_eq!(nested.groups[1].group.as_ref(), Some(&nested.groups[0].id));
    assert!(nested.nodes.iter().all(|n| n.group.as_ref() == Some(&nested.groups[1].id)));
}

/// Places a diagram's boxes and arrows, with made-up sizes.
fn place(text: &str) -> (LayoutInput, Placement) {
    let (diagram, messages) = model(text);
    let failed: Vec<_> =
        messages.iter().filter(|m| !m.contains("second, separate") && !m.contains("nothing is")).collect();
    assert!(failed.is_empty(), "{text}\n{failed:?}");
    let size = |label: &str| (40.0 + label.len() as f64 * 8.0, 30.0 + (label.len() % 4) as f64 * 10.0);
    let label = |text: &str| if text.is_empty() { (0.0, 0.0) } else { (12.0 + text.len() as f64 * 7.0, 22.0) };
    let input = LayoutInput {
        nodes: (diagram.nodes.iter())
            .map(|n| {
                let (width, height) = size(&n.label);
                let outline = rectangle(width, height);
                let (id, kind, group) = (n.id.clone(), n.kind.clone(), n.group.clone());
                LayoutNode { id, kind, width, height, group, outline, middle: height / 2.0 }
            })
            .collect(),
        groups: (diagram.groups.iter())
            .map(|g| LayoutGroup {
                id: g.id.clone(),
                group: g.group.clone(),
                label_width: label(&g.label).0,
                label_height: label(&g.label).1,
                visible: g.visible,
                placing: g.placing.clone(),
                lines: g.lines.clone(),
            })
            .collect(),
        edges: (diagram.edges.iter())
            .map(|e| LayoutEdge {
                from: e.from.clone(),
                to: e.to.clone(),
                label_width: label(&e.label).0,
                label_height: label(&e.label).1,
                group: e.group.clone(),
                style: 0,
            })
            .collect(),
        placing: diagram.placing,
        lines: diagram.lines,
    };
    let placement = BUILT_IN_LAYOUTS[0].1(&input).unwrap();
    (input, placement)
}

fn spot(text: &str, name: &str) -> Rect {
    let (_, placement) = place(text);
    placement.nodes.get(name).or(placement.groups.get(name)).copied().unwrap()
}

#[test]
fn rows_columns_and_grids_put_things_where_they_say() {
    let nodes = "a = [a]\nb = [a longer one]\nc = [ccc]\nd = [dd]\n{a} > {d}\n";
    let at = |placing: &str, name: &str| spot(&format!("{nodes}{placing}"), name);
    let row = |words: &str| ["c", "a", "b"].map(|n| at(&format!("row{words} {{ {{c}}, {{a}}, {{b}} }}"), n));
    let column = |words: &str| ["c", "a", "b"].map(|n| at(&format!("column{words} {{\n{{c}}\n{{a}}\n{{b}}\n}}"), n));

    let [c, a, b] = row("");
    assert_eq!((c.center().y, a.center().y), (a.center().y, b.center().y));
    assert!(c.right() < a.x && a.right() < b.x);
    let [c, a, b] = row("(top gap 70)");
    assert_eq!((c.y, a.y, a.x - c.right(), b.x - a.right()), (a.y, b.y, 70.0, 70.0));
    let [c, a, b] = row("(bottom)");
    assert_eq!((c.bottom(), a.bottom()), (a.bottom(), b.bottom()));
    let [c, a, b] = column("");
    assert_eq!((c.center().x, a.center().x), (a.center().x, b.center().x));
    assert!(c.bottom() < a.y && a.bottom() < b.y);
    let [c, a, b] = column("(right gap 10)");
    assert_eq!((c.right(), a.right(), a.y - c.bottom()), (a.right(), b.right(), 10.0));

    let grid = "grid(left gap 30x50) {\n{a}, {b}\n., {c}\n{d}\n}";
    let [a, b, c, d] = ["a", "b", "c", "d"].map(|n| at(grid, n));
    assert_eq!((a.center().y, b.x, a.x), (b.center().y, c.x, d.x));
    assert_eq!((b.x - a.right().max(d.right()), c.y > b.bottom(), d.y > c.bottom()), (30.0, true, true));
}

#[test]
fn groups_choose_their_own_arrangement() {
    let source = "diagram(right)\na = [a]\nb = [b]\ng = group[G](down) { c = [c] > d = 1 }";
    assert!(!model(source).1.is_empty());
    let source = "diagram(right)\na = [a]\nc = [c]\nd = [d]\n{a} > {c} > {d}\ng = group[G](down) { {c}, {d} }";
    let [a, c, d] = ["a", "c", "d"].map(|n| spot(source, n));
    assert!(a.right() < c.x && c.bottom() < d.y && c.center().x == d.center().x);
    let source = "x = [x]\ny = [y]\ng = group[G](row gap 5) { {y}, {x} }";
    assert_eq!(spot(source, "x").x - spot(source, "y").right(), 5.0);
}

#[test]
fn equal_gives_everything_one_size() {
    let source = "row(equal) {\n group[A] { a = [a] }, group[B] { b = [b]\n{b} > [c] } }";
    let (_, placement) = place(source);
    let sizes: Vec<_> = placement.groups.values().map(|r| (r.width, r.height)).collect();
    assert_eq!((sizes.len(), sizes[0]), (2, sizes[1]));
    let output = assert_clean("row(equal) { [a], [a much longer label], [x | y | z] }");
    let path = |output: &str| output.matches("<path").count();
    assert_eq!(path(&output), 3);
}

#[test]
fn an_arrow_to_a_row_goes_to_everything_in_it() {
    assert_eq!(arrows("[a] -x> row { [b], column { [c], [d] } }"), ["a -x-> b", "a -x-> c", "a -x-> d"]);
    assert_eq!(arrows("b = [b]\nall = row { {b}, [c] }\n{all} > [d]"), ["b --> d", "c --> d"]);
}

#[test]
fn things_in_a_chain_are_in_line() {
    let source = "a = [a]\nb = [a longer b]\nc = [c]\nd = [d]\n{a} > {b} > {c}\n{b} > {d}\n{c} > [e]";
    let [a, b, c] = ["a", "b", "c"].map(|n| spot(source, n).center().x);
    assert!((a - b).abs() < 0.01 && (b - c).abs() < 0.01);
    let source = "p = [parent]\na = [a]\nb = [bbbbbb]\n{p} > {a}, {b}";
    let [p, a, b] = ["p", "a", "b"].map(|n| spot(source, n).center().x);
    assert!((p - (a + b) / 2.0).abs() < 0.5);
}

/// Nested rows, columns, grids and groups at random, with arrows between anything in them.
fn random_diagram(random: &mut dyn FnMut(usize) -> usize) -> String {
    fn fill(random: &mut dyn FnMut(usize) -> usize, names: &mut Vec<String>, depth: usize, top: bool) -> String {
        let mut out = String::new();
        for _ in 0..1 + random(3) {
            if !top && random(4) == 0 {
                out += "., ";
            }
            if depth == 0 || random(3) > 0 {
                names.push(format!("n{}", names.len()));
                let end = if random(2) == 0 { ", " } else { "\n" };
                out += &format!("{{{}}}{end}", names[names.len() - 1]);
                continue;
            }
            let words = ["", "(gap 20)", "(compact)", "(equal)"][random(4)];
            let kind = random(5);
            let opening = ["row", "column", "grid", "group[Some label]", "group[]"][kind];
            let inside = fill(random, names, depth - 1, kind != 2);
            out += &format!("{opening}{words} {{\n{inside}}}\n");
        }
        if out.ends_with(", ") {
            out.truncate(out.len() - 2);
            out += "\n";
        }
        out
    }
    let mut names = Vec::new();
    let body = fill(random, &mut names, 3, true);
    let mut out = format!("diagram({})\n", ["down", "right", "up", "left"][random(4)]);
    for name in &names {
        out += &format!("{name} = [{}]\n", "x".repeat(random(12)));
    }
    out += &body;
    for _ in 0..random(names.len() * 2) {
        let (a, b) = (random(names.len()), random(names.len()));
        out += &format!("{{n{a}}} {}> {{n{b}}}\n", ["", "-label"][random(2)]);
    }
    out
}

#[test]
fn positions_hold_in_any_diagram() {
    let mut seed: u64 = 11;
    let mut random = |n: usize| {
        seed = seed * 48271 % 2147483647;
        seed as usize % n.max(1)
    };
    let (mut arrows, mut covered, mut cells, mut groups, mut ends, mut short) = (0, 0, 0, 0, 0, 0);
    for _ in 0..1500 {
        let source = random_diagram(&mut random);
        let (input, placement) = place(&source);
        assert_eq!(placement.nodes.len(), input.nodes.len(), "{source}");
        let grids = input.groups.iter().filter(|g| g.placing.arrangement == Arrangement::Grid);
        cells += grids.flat_map(|g| &g.lines).filter(|line| line.len() > 1).flatten().count();
        groups += placement.groups.len();
        let close = |a: f64, b: f64| (a - b).abs() < 0.01;

        for g in input.groups.iter().filter(|g| g.lines.iter().flatten().flatten().count() > 1) {
            let rows: Vec<Vec<Option<Rect>>> = (g.lines.iter())
                .map(|line| line.iter().map(|id| placement.nodes.get(id.as_ref()?).copied()).collect())
                .collect();
            let all: Vec<Rect> = rows.iter().flatten().flatten().copied().collect();
            let (level, stacked) = match g.placing.arrangement {
                Arrangement::Row => (vec![all], vec![]),
                Arrangement::Column => (vec![], vec![all]),
                Arrangement::Grid => {
                    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
                    let column = |i: usize| rows.iter().filter_map(|row| *row.get(i)?).collect();
                    (
                        rows.iter().map(|r| r.iter().flatten().copied().collect()).collect(),
                        (0..width).map(column).collect(),
                    )
                }
                Arrangement::Flow => continue,
            };
            for row in level {
                assert!(
                    row.windows(2).all(|p| close(p[0].center().y, p[1].center().y) && p[0].right() < p[1].x),
                    "{source}"
                );
            }
            for column in stacked {
                assert!(
                    column.windows(2).all(|p| close(p[0].center().x, p[1].center().x) && p[0].bottom() < p[1].y),
                    "{source}"
                );
            }
        }

        let nodes: Vec<&Rect> = placement.nodes.values().collect();
        for (i, a) in nodes.iter().enumerate() {
            assert!(nodes[..i].iter().all(|b| !a.overlaps(b)), "overlap in\n{source}");
        }
        for (id, group) in input.nodes.iter().map(|n| (&n.id, &n.group)) {
            if let Some(around) = group.as_ref().and_then(|g| placement.groups.get(g)) {
                assert!(around.contains(placement.nodes[id].center()), "{source}");
            }
        }

        let parent = |id: &str| input.groups.iter().find(|g| g.id == id).and_then(|g| g.group.as_deref());
        for (group, around) in &placement.groups {
            for node in &input.nodes {
                let inside = std::iter::successors(node.group.as_deref(), |id| parent(id)).any(|id| id == group);
                assert!(inside || !around.overlaps(&placement.nodes[&node.id]), "{} in {group} of\n{source}", node.id);
            }
        }

        for (edge, placed) in input.edges.iter().zip(&placement.edges) {
            arrows += 1;
            let straight = |p: &[Point]| close(p[0].x, p[1].x) || close(p[0].y, p[1].y);
            assert!(placed.points.len() >= 2 && placed.points.windows(2).all(straight), "{source}");
            let p = &placed.points;
            // Small gaps leave less room for that.
            if p.len() > 2 && !source.contains("gap 20") && !source.contains("compact") {
                // Straight stretches from and to what it connects.
                let length = |a: Point, b: Point| (a.x - b.x).abs() + (a.y - b.y).abs();
                for stretch in [length(p[0], p[1]), length(p[p.len() - 2], p[p.len() - 1])] {
                    ends += 1;
                    short += usize::from(stretch < STRAIGHT - 0.1);
                }
            }
            for pair in placed.points.windows(2) {
                let path =
                    Rect::around(pair.iter().map(|p| Rect { x: p.x, y: p.y, width: 0.0, height: 0.0 })).grown(0.5);
                let hit = placement
                    .nodes
                    .iter()
                    .find(|(id, r)| r.grown(-1.0).overlaps(&path) && **id != edge.from && **id != edge.to);
                assert!(hit.is_none(), "an arrow runs through {hit:?} in\n{source}");
            }
            let (w, h) = (edge.label_width, edge.label_height);
            let label = Rect { x: placed.label.x - w / 2.0, y: placed.label.y - h / 2.0, width: w, height: h };
            covered += usize::from(w > 0.0 && nodes.iter().any(|n| n.overlaps(&label)));
        }
    }
    println!("{arrows} arrows, {covered} labels cover a node, {cells} cells, {groups} groups");
    assert!(short * 100 < ends, "{short} of {ends} arrow ends are too short");
    // Labels can't always fit when gaps are tight, but nearly always do.
    assert!(covered * 50 < arrows, "{covered} of {arrows} labels cover a node");
}

#[test]
fn misplaced_words_say_what_would_work() {
    for (source, message, hint) in [
        ("row(left) { [a] }", "a row can't be 'left'", "top, middle or bottom"),
        ("column(top) { [a] }", "a column can't be 'top'", "left, center or right"),
        ("diagram(top)\n[a]", "a flow can't be 'top'", "down, right, left or up"),
        ("row(gap) { [a] }", "'gap' needs a size", "gap 40"),
        ("row(blue) { [a] }", "a row can't be 'blue'", "group[Label](row blue)"),
        ("row(botom) { [a] }", "a row can't be 'botom'", "did you mean 'bottom'"),
        ("row[Label] { [a] }", "has no label", "group[Label](row)"),
        ("row = (blue)", "'row' is a reserved word", ""),
        ("[a](row)", "not a look", "up to what holds a node"),
        ("row { ., [a] }", "only a grid has", "each line is a row"),
        ("grid", "on its own", ""),
        ("grid(gap 3)", "a grid needs contents", "{api}, {worker}"),
        ("a=[a]\nrow { {a}, {a} }", "'a' is already placed here", ""),
        ("a=[a]\nrow { {a}, [b] }\ncolumn { {a}, [c] }", "already has a place", "a grid can line things up both ways"),
        ("group[g]{ a=[a] }\nrow { {a}, [b] }", "inside a group", "place the group itself"),
        ("diagram(sequence)\ncolumn { [a], [b] }", "only a row", ""),
    ] {
        let found = errors(&render(source, &Options::default())).join("\n");
        assert!(found.contains(message) && found.contains(hint), "{source:?} gave: {found}");
    }
}

#[test]
fn a_row_sets_the_order_of_a_sequence() {
    let source = "diagram(sequence)\na = [First]\nb = [Second]\n{b} > {a}\n";
    let x = |output: &str, label: &str| output.find(&format!(">{label}<")).unwrap();
    let (plain, ordered) = (assert_clean(source), assert_clean(&format!("{source}row {{ {{a}}, {{b}} }}")));
    assert_eq!(x(&plain, "First") < x(&plain, "Second"), x(&ordered, "First") < x(&ordered, "Second"));
    assert_ne!(plain, ordered);
}

/// The names of the built-in types, except for those that can't be drawn with a label.
fn element_names() -> Vec<&'static str> {
    let lines = BUILT_IN_TYPES.lines().filter_map(|line| line.split_once('=')).map(|(name, _)| name.trim());
    lines.filter(|name| !["node", "group", "edge"].contains(name)).collect()
}

#[test]
fn every_element_draws_and_is_in_the_guide() {
    let guide = crate::GUIDE;
    for name in element_names() {
        let output = assert_clean(&format!("{name}[Something]"));
        assert!(output.contains("Something"), "{name}");
        assert!(guide.contains(&format!("`{name}`")), "{name} is missing from the guide");
        let example = include_str!("../examples/elements.braki");
        assert!(example.contains(&format!("{name}[")), "{name} is missing from the example");
        assert_clean(&format!("[Something]({name})")); // as a look
    }
    for (icon, path) in BUILT_IN_ICONS {
        assert!(element_names().contains(icon), "the icon {icon} has no type");
        let output = assert_clean(&format!("{icon}[Something]"));
        assert!(output.contains(path), "{icon} doesn't show its icon");
        assert!(
            path.starts_with('M') && path.chars().all(|c| " .-".contains(c) || c.is_ascii_alphanumeric()),
            "{icon}"
        );
    }
}

#[test]
fn icons_go_with_any_look() {
    let icon = |name: &str| BUILT_IN_ICONS.iter().find(|(other, _)| *other == name).unwrap().1;
    for source in [
        "db[Secrets](lock)",
        "if[too late?](lock thick)",
        "table[users | id: uuid](lock)",
        "lock[]",
        "[a](lock)",
        "group[Vault](lock) { [a] }",
        "safe = (lock blue)\nsafe[a]",
        "lock = (lock blue)\nlock[a]", // replacing a type can still use its icon
        "lock(blue)\nlock[a]",
        "lock = [a]\nlock2 = lock[b]\n{lock} > {lock2}", // nodes have names of their own
    ] {
        assert!(assert_clean(source).contains(icon("lock")), "{source}");
    }
    // An icon makes room for itself.
    let wide = |source: &str| {
        let output = assert_clean(source);
        output.split(" width=\"").nth(1).unwrap().split('"').next().unwrap().parse::<f64>().unwrap()
    };
    assert!(wide("[Quite a long label](lock)") >= wide("[Quite a long label]") + 20.0);
    // Without one, a badge shows the first letter.
    assert!(assert_clean("[zoe](badge)").contains(">Z</text>"));

    let icons = vec![("spiral".to_string(), "M12 12a3 3 0 0 1 6 0".to_string())];
    let plugins = vec![Plugin { icons, ..Plugin::default() }];
    let output = render("[a](spiral)", &Options { plugins, ..Options::default() });
    assert!(output.output.unwrap().contains("M12 12a3 3 0 0 1 6 0"));
}

#[test]
fn other_common_names_lead_to_the_right_one() {
    let names = element_names();
    for (other, usual) in OTHER_NAMES {
        assert!(names.contains(usual) && !names.contains(other), "{other} -> {usual}");
        let found = errors(&render(&format!("{other}[Something]"), &Options::default())).join("\n");
        assert!(found.contains(&format!("did you mean '{usual}'?")), "{other} gave: {found}");
    }
    let found = errors(&render("[a](Load-Balancer)", &Options::default())).join("\n");
    assert!(found.contains("did you mean 'balancer'?"), "{found}");
}

#[test]
fn large_diagrams_stay_in_bounds() {
    // Centring once made these grow without end.
    let mut seed: u64 = 5;
    let mut random = |n: usize| {
        seed = seed * 48271 % 2147483647;
        seed as usize % n
    };
    for _ in 0..60 {
        let count = 20 + random(60);
        let mut source: String = (0..count).map(|i| format!("n{i} = [n{i}]\n")).collect();
        for _ in 0..count + random(count) {
            source += &format!("{{n{}}} > {{n{}}}\n", random(count), random(count));
        }
        let (_, placement) = place(&source);
        let all = Rect::around(placement.nodes.values().copied());
        assert!(all.width < count as f64 * 400.0 && all.height < count as f64 * 400.0, "{all:?}\n{source}");
    }
}

#[test]
fn awkward_groups_still_draw() {
    for source in ["g = group[g]{}\n[a]>{g}", "g = group[g]{ a = [a] }\n{g}>{a}", "g = group[g]{ [a] }\n{g}>{g}"] {
        assert_clean(source);
    }
}

#[test]
fn mistakes_come_with_a_place_and_a_fix() {
    for (source, place, message, hint) in [
        ("[a]>{usr}\nuser=[u]", "1:5", "no node called 'usr'", "did you mean {user}"),
        ("usr[a]", "1:1", "no type called 'usr'", "did you mean 'user'"),
        ("[a](bleu)", "1:5", "not a look", "did you mean 'blue'"),
        ("unused = (bleu)", "1:11", "not a look", "did you mean 'blue'"),
        ("[a](color: red)", "1:5", "plain words", "red dashed"),
        ("[a](dark)", "1:5", "not a look", "diagram(dark)"),
        ("[a]>(round)[b]", "1:6", "which an arrow can't have", ""),
        ("circle[a]", "1:1", "no type called 'circle'", "circle = (circle)"),
        ("[a]-save [b]", "1:4", "before the arrow was finished", "finish the arrow"),
        ("[a]-save", "1:4", "never reaches a node", "finish it"),
        ("[a]>save>[b]", "1:5", "'save' is not a node", "{save}"),
        ("[a]>|yes|[b]", "1:5", "expected a node", "before the arrowhead"),
        ("[a", "1:1", "never closed", r"\["),
        ("[a] [b]", "1:5", "unexpected '['", "arrow"),
        ("{my-node}>[b]", "1:1", "not a valid name", "letters"),
        ("a=[x]\na=[y]", "2:1", "already defined", ""),
        ("a = hello", "1:5", "needs a value", "[label]"),
        ("[${nope}]", "1:2", "no text called 'nope'", "define it"),
        ("a = \"${b}\"\nb = \"${a}\"\n[${a}]", "2:6", "defined in terms of itself", ""),
        ("a = (b)\nb = (a)", "2:6", "in terms of itself", "without the ="),
        ("diagram(sideways)", "1:9", "not something a diagram can be", "choose from"),
        ("group[x]", "1:1", "needs contents", "group["),
        ("group[x]{\n[a]", "1:9", "never closed", ""),
        ("graph TD", "1:1", "on its own", "creates one"),
        ("a=[a]\ngroup[x]{ {a} }\ngroup[y]{ {a} }", "3:11", "already in another group", "only be in one"),
        ("x = group[x]{ {x} }", "1:15", "cannot contain itself", ""),
        ("x = group[x]{ {y} }\ny = group[y]{ {x} }", "2:15", "cannot contain itself", ""),
        ("diagram(sequence)\ng=group[g]{ [a] }\n{g}>[b]", "1:1", "not groups", ""),
        ("[é]>{日}", "1:5", "expected a name", "letters"),
    ] {
        let rendered = render(source, &Options::default());
        assert!(rendered.output.is_none(), "{source}");
        let first = &errors(&rendered)[0];
        for expected in [&format!("diagram.braki:{place} error"), message, hint] {
            assert!(first.contains(expected), "expected {expected:?} from {source:?}, got: {first}");
        }
    }
}

#[test]
fn all_mistakes_are_reported_at_once() {
    let rendered = render("[a](bleu)\n[b]>>[c]\nfoo[d]", &Options::default());
    let lines: Vec<usize> = rendered.diagnostics.iter().map(|d| d.line).collect();
    assert_eq!(lines, [2, 1, 3]);
}

#[test]
fn likely_slips_are_warnings() {
    let (_, messages) = model("[a]>db[x]\n[b]>db[x]\nlonely=[l]");
    assert_eq!(messages, ["this is a second, separate 'x' node", "nothing is connected to 'lonely'"]);
}

#[test]
fn windows_line_endings_change_nothing() {
    let source = "diagram[T](right)\n// note\na = [a\n  b | c]\ngroup[g]{\n  {a}\n}\n{a}\n  > [c]\n";
    assert_eq!(assert_clean(source), assert_clean(&source.replace('\n', "\r\n")));
}

#[test]
fn no_input_crashes_it() {
    const PIECES: [&str; 32] = [
        "[", "]", "{", "}", "(", ")", "<", ">", "-", "~", "\"", "\\", "$", "${", "|", ",", "=", ":", "//", "\n", " ",
        "a", "if", "group", "open", "use", "diagram", "red", "é", "日本", "\t", "\r\n",
    ];
    let mut seed: u64 = 7;
    let mut random = |n: usize| {
        seed = seed * 48271 % 2147483647;
        seed as usize % n
    };
    for _ in 0..20_000 {
        let source: String = (0..1 + random(14)).map(|_| PIECES[random(PIECES.len())]).collect();
        render(&source, &Options::default());
    }
    assert_error(&"group[a]{".repeat(5000), "nested too deeply");
}

#[test]
fn tsx_needs_permission() {
    assert_error("f = open(\"./custom-nodes/fancyNode.tsx\")\nf[x]", "--allow-code");
}

#[test]
fn files_stay_inside_the_root() {
    assert_error("x = open(\"../Cargo.toml\")", "is outside");
    assert_error("\nx = open(\"./nope.html\")", "2:11 error: can't find ./nope.html");
    assert_error("use(\"./custom-nodes/anotherNode.html\")", "only works with .braki");
}

#[test]
fn html_templates_are_filled_safely() {
    let source = "c = open(\"./custom-nodes/anotherNode.html\")\nc[<script>alert(1)</script>]";
    let output = render_in(&root().join("examples"), source, false).output.unwrap();
    assert!(!output.contains("<script"));
    assert!(output.contains("<br/>"));
}

#[test]
fn svg_templates_keep_their_size_and_take_the_colour() {
    let folder = temp_folder("svg");
    let icon = r#"<?xml version="1.0"?><svg viewBox="0 0 24 24" stroke="currentColor"><path d="M0 0h9"/></svg>"#;
    fs::write(folder.join("i.svg"), icon).unwrap();
    let output = render_in(&folder, "i = open(\"./i.svg\")\ni[Cap](#123456)", false).output.unwrap();
    assert!(output.contains(r##"height="24" viewBox="0 0 24 24" color="#123456"><svg viewBox"##), "{output}");
    assert!(output.contains(">Cap<"));
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn diagrams_can_hold_diagrams_but_not_themselves() {
    let folder = temp_folder("nested");
    fs::write(folder.join("loop.braki"), "me = open(\"./loop.braki\")\nme[x]").unwrap();
    fs::write(folder.join("inner.braki"), "[inner ${label}]").unwrap();
    let looping = render_in(&folder, "me = open(\"./loop.braki\")\nme[x]", false);
    assert!(errors(&looping)[0].contains("containing itself"));
    let nested = render_in(&folder, "i = open(\"./inner.braki\")\ni[one] > i[two]", false).output.unwrap();
    assert!(nested.contains(">inner one<") && nested.contains(">inner two<"));
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn kits_share_looks_and_the_file_itself_wins() {
    let source = "diagram(light)\nuse(\"./kit.braki\")\nservice = (round red)\nservice[x]";
    let output = render_in(&root().join("examples"), source, false).output.unwrap();
    assert!(output.contains(r##"fill="#ffffff""##) && !output.contains("#5b21b6"));
}

#[test]
fn labels_cannot_inject_markup() {
    let output = assert_clean("diagram[\"<b>\"]\n[\"<img src=x>\" | \"</svg>\"] -\"<i>\"> [b]");
    assert!(!["<b>", "<img", "<i>"].iter().any(|tag| output.contains(tag)));
    assert_eq!(output.matches("</svg>").count(), 1);
}

#[test]
fn every_shape_draws_in_every_direction() {
    for (shape, _) in built_in_shapes() {
        for direction in ["down", "up", "left", "right", "sequence"] {
            let output = assert_clean(&format!(
                "diagram({direction})\nt = ({shape})\na = t[a | b]\nb = t[]\n{{a}} -x> {{b}} > {{a}} -self> {{a}}"
            ));
            assert!(!output.contains("NaN") && !output.contains("inf"), "{shape} {direction}");
        }
    }
}

#[test]
fn empty_source_gives_an_empty_drawing() {
    assert!(assert_clean("").starts_with("<svg"));
}

#[test]
fn html_wraps_the_same_svg() {
    let options = Options { format: Format::Html, ..Options::default() };
    let html = render("diagram[T]\n[a]>[b]", &options).output.unwrap();
    assert!(html.starts_with("<!doctype html>") && html.contains("<title>T</title>"));
    assert!(html.contains(&assert_clean("diagram[T]\n[a]>[b]")));
}

#[test]
fn sequences_repeat_arrows() {
    assert_eq!(arrows("a=[a]\nb=[b]\n{a}>{b}\n{a}>{b}").len(), 1);
    assert_eq!(arrows("diagram(sequence)\na=[a]\nb=[b]\n{a}>{b}\n{a}>{b}").len(), 2);
}

#[test]
fn plugins_add_shapes_layouts_colours_and_types() {
    let wedge = Shape { outline: |w, h| vec![point(0.0, 0.0), point(w, h), point(0.0, h)], ..Shape::default() };
    let plugin = Plugin {
        shapes: vec![("wedge".to_string(), wedge)],
        icons: Vec::new(),
        layouts: vec![("pile".to_string(), |input| {
            let place = |(i, n): (usize, &crate::LayoutNode)| {
                (n.id.clone(), Rect { x: 0.0, y: i as f64 * 100.0, width: n.width, height: n.height })
            };
            let edge = |_| PlacedEdge { points: vec![Point::default(), point(0.0, 9.0)], ..Default::default() };
            Ok(Placement {
                nodes: input.nodes.iter().enumerate().map(place).collect(),
                edges: input.edges.iter().map(edge).collect(),
                ..Default::default()
            })
        })],
        colors: vec![("brand".to_string(), Color([0x12, 0x34, 0x56]))],
        types: "lambda = (wedge brand)".to_string(),
    };
    let options = Options { plugins: vec![plugin], ..Options::default() };
    let rendered = render("diagram(pile)\nlambda[a] > lambda[b]", &options);
    assert_eq!(errors(&rendered), Vec::<String>::new());
    assert!(rendered.output.unwrap().contains(r##"stroke="#123456""##));
}

#[test]
fn every_example_and_every_braki_block_in_the_docs_draws() {
    let examples = root().join("examples");
    let mut sources = Vec::new();
    for entry in fs::read_dir(&examples).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "braki") {
            sources.push(fs::read_to_string(path).unwrap());
        }
    }
    for doc in ["README.md", "docs/guide.md"] {
        let text = fs::read_to_string(root().join(doc)).unwrap().replace("\r\n", "\n");
        let blocks: Vec<String> =
            text.split("```braki\n").skip(1).filter_map(|b| b.split("```").next()).map(str::to_string).collect();
        assert!(!blocks.is_empty(), "{doc}");
        sources.extend(blocks);
    }
    for source in sources {
        // TSX needs Node and React, which `cargo test` can't count on; see the test below.
        let failed = errors(&render_in(&examples, &source, false));
        let other: Vec<_> = failed.iter().filter(|e| !e.contains("--allow-code")).collect();
        assert!(other.is_empty(), "{source}\n{other:?}");
    }
}

/// Run with `cargo test -- --ignored`, after `npm install` in examples/.
#[test]
#[ignore = "needs Node.js and the packages in examples/"]
fn tsx_templates_draw() {
    let source = "f = open(\"./custom-nodes/fancyNode.tsx\")\nf[<Hi> | one] > f[Bye]";
    let rendered = render_in(&root().join("examples"), source, true);
    assert_eq!(errors(&rendered), Vec::<String>::new());
    let output = rendered.output.unwrap();
    assert!(output.contains("<strong>&lt;Hi&gt;</strong>") && output.contains("<strong>Bye</strong>"));
}
