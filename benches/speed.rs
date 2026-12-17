//! How long diagrams of different shapes and sizes take, from text to SVG.
//!
//! `cargo bench` prints a table, and fails if anything goes over its limit. The limits leave plenty of room for
//! slower machines: they are there to catch something that stopped scaling, not to measure a few percent.
//! `cargo bench -- tangle` runs only the cases with that in their name.

use std::time::{Duration, Instant};

use braki::{Options, render};

/// Makes the same choices every time.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0 * 48271 % 2147483647;
        self.0 as usize % n
    }
}

fn nodes(count: usize) -> String {
    (0..count).map(|i| format!("n{i} = [Node {i}]\n")).collect()
}

/// Arrows between anything and anything: the worst case, which nobody should have to read.
fn tangle(count: usize, arrows: usize) -> String {
    let mut random = Random(7);
    let mut out = nodes(count);
    for i in 0..arrows {
        out += &format!("{{n{}}} -l{i}> {{n{}}}\n", random.below(count), random.below(count));
    }
    out
}

/// Steps that mostly go to the next few, as in real flowcharts, with some going back.
fn flowchart(count: usize) -> String {
    let mut random = Random(11);
    let mut out = nodes(count);
    for i in 1..count {
        out += &format!("{{n{}}} > {{n{i}}}\n", i - 1 - random.below(i.min(4)));
        if i % 5 == 0 {
            out += &format!("{{n{i}}} -again> {{n{}}}\n", i - 1 - random.below(i.min(12)));
        }
    }
    out
}

fn chain(count: usize) -> String {
    let steps: Vec<String> = (0..count).map(|i| format!("{{n{i}}}")).collect();
    nodes(count) + &steps.join(" > ")
}

fn tree(count: usize) -> String {
    nodes(count) + &(1..count).map(|i| format!("{{n{}}} > {{n{i}}}\n", (i - 1) / 3)).collect::<String>()
}

/// One node that everything connects to.
fn hub(count: usize) -> String {
    nodes(count) + &(1..count).map(|i| format!("{{n{i}}} > {{n0}}\n")).collect::<String>()
}

/// Services in groups, mostly talking to their neighbours.
fn groups(count: usize, size: usize) -> String {
    let mut random = Random(13);
    let mut out = String::new();
    for g in 0..count {
        let inside = (0..size).map(|i| format!("n{} = [Node {i}]\n", g * size + i)).collect::<String>();
        out += &format!("group[Group {g}] {{\n{inside}}}\n");
    }
    let all = count * size;
    for i in 0..all {
        let near = (i / size * size + random.below(size)).min(all - 1);
        out += &format!("{{n{i}}} > {{n{near}}}\n");
        if i % 3 == 0 {
            out += &format!("{{n{i}}} -calls> {{n{}}}\n", random.below(all));
        }
    }
    out
}

fn grid(side: usize) -> String {
    let mut random = Random(17);
    let mut out = nodes(side * side) + "grid {\n";
    for row in 0..side {
        let cells: Vec<String> = (0..side).map(|column| format!("{{n{}}}", row * side + column)).collect();
        out += &(cells.join(", ") + "\n");
    }
    out += "}\n";
    for i in 0..side * side {
        out += &format!("{{n{i}}} > {{n{}}}\n", random.below(side * side));
    }
    out
}

fn sequence(messages: usize) -> String {
    let mut random = Random(19);
    let mut out = "diagram(sequence)\n".to_string() + &nodes(12);
    for i in 0..messages {
        out += &format!("{{n{}}} -message {i}> {{n{}}}\n", random.below(12), random.below(12));
    }
    out
}

fn main() {
    let ms = Duration::from_millis;
    let cases = [
        ("checkout example", include_str!("../examples/checkout.braki").to_string(), ms(10)),
        ("flowchart 30", flowchart(30), ms(10)),
        ("flowchart 300", flowchart(300), ms(100)),
        ("flowchart 1000", flowchart(1000), ms(400)),
        ("groups 8x6", groups(8, 6), ms(50)),
        ("groups 40x10", groups(40, 10), ms(500)),
        ("chain 3000", chain(3000), ms(800)),
        ("tree 1000", tree(1000), ms(250)),
        ("hub 300", hub(300), ms(120)),
        ("grid 20x20", grid(20), ms(1500)),
        ("sequence 1000", sequence(1000), ms(50)),
        ("tangle 50, 80 arrows", tangle(50, 80), ms(60)),
        ("tangle 150, 250 arrows", tangle(150, 250), ms(400)),
        ("tangle 400, 600 arrows", tangle(400, 600), ms(1000)),
    ];
    let wanted: Vec<String> = std::env::args().skip(1).filter(|arg| !arg.starts_with('-')).collect();

    // Long chains recurse deeply, so this needs as much stack as the program gives itself.
    let run = move || {
        let mut slow = Vec::new();
        println!("{:<24} {:>10} {:>10}", "", "time", "limit");
        for (name, source, limit) in cases {
            if !wanted.is_empty() && !wanted.iter().any(|w| name.contains(w.as_str())) {
                continue;
            }
            let mut best = Duration::MAX;
            let began = Instant::now();
            // The fastest run says most about the code, and least about what else the machine was doing.
            while best == Duration::MAX || began.elapsed() < ms(300) {
                let start = Instant::now();
                let result = render(&source, &Options::default());
                best = best.min(start.elapsed());
                assert!(result.output.is_some(), "{name} doesn't draw");
            }
            let show = |time: Duration| format!("{:.1} ms", time.as_secs_f64() * 1000.0);
            println!(
                "{name:<24} {:>10} {:>10}{}",
                show(best),
                show(limit),
                if best > limit { "  too slow" } else { "" }
            );
            if best > limit {
                slow.push(name);
            }
        }
        slow.is_empty()
    };
    let fast = std::thread::Builder::new().stack_size(512 << 20).spawn(run).unwrap().join();
    std::process::exit(if matches!(fast, Ok(true)) { 0 } else { 1 });
}
