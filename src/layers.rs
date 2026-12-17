//! Decides which rank everything in a flow is in, and the order within each rank that crosses the fewest arrows.
//! The method is that of Gansner et al., "A Technique for Drawing Directed Graphs", as used by Graphviz and dagre.
//!
//! Things are numbers from 0 up, and arrows are pairs of those.

type Arrow = (usize, usize);

/// For each thing, what its arrows lead to.
fn neighbours(count: usize, arrows: impl Iterator<Item = Arrow>) -> Vec<Vec<usize>> {
    let mut lists = vec![Vec::new(); count];
    for (from, to) in arrows {
        lists[from].push(to);
    }
    lists
}

/// A rank for each thing, from 0 up, so that arrows point to later ranks and are as short as possible in total.
/// Arrows that would close a loop point back instead.
pub fn ranks(count: usize, arrows: &[Arrow]) -> Vec<usize> {
    let forward = without_loops(count, arrows);
    let mut ranks = as_late_as_possible(count, &forward);
    shorten(&mut ranks, &forward);
    let first = ranks.iter().min().copied().unwrap_or(0);
    ranks.into_iter().map(|rank| (rank - first) as usize).collect()
}

/// The same arrows, with those turned around that lead back to where a walk along the arrows came from.
fn without_loops(count: usize, arrows: &[Arrow]) -> Vec<Arrow> {
    #[derive(Clone, Copy, PartialEq)]
    enum Seen {
        Not,
        OnTheWay,
        Done,
    }
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (i, (from, _)) in arrows.iter().enumerate() {
        out[*from].push(i);
    }
    let mut seen = vec![Seen::Not; count];
    let mut forward = arrows.to_vec();
    for start in 0..count {
        if seen[start] != Seen::Not {
            continue;
        }
        seen[start] = Seen::OnTheWay;
        let mut way = vec![(start, 0)];
        while let Some((at, next)) = way.last_mut() {
            let Some(arrow) = out[*at].get(*next) else {
                seen[*at] = Seen::Done;
                way.pop();
                continue;
            };
            *next += 1;
            let to = arrows[*arrow].1;
            match seen[to] {
                Seen::Not => {
                    seen[to] = Seen::OnTheWay;
                    way.push((to, 0));
                }
                Seen::OnTheWay => forward[*arrow] = (to, arrows[*arrow].0),
                Seen::Done => {}
            }
        }
    }
    forward
}

/// Ranks counted back from the ends.
fn as_late_as_possible(count: usize, arrows: &[Arrow]) -> Vec<i32> {
    let before = neighbours(count, arrows.iter().map(|(from, to)| (*to, *from)));
    let mut waiting = vec![0; count];
    for (from, _) in arrows {
        waiting[*from] += 1;
    }
    let mut ranks = vec![0; count];
    let mut ready: Vec<usize> = (0..count).filter(|i| waiting[*i] == 0).collect();
    while let Some(at) = ready.pop() {
        for from in &before[at] {
            ranks[*from] = ranks[*from].min(ranks[at] - 1);
            waiting[*from] -= 1;
            if waiting[*from] == 0 {
                ready.push(*from);
            }
        }
    }
    ranks
}

/// A tree of arrows that are as short as they can be. Everything that arrows connect is in the same tree.
struct Tree {
    /// For each thing, the arrows of the tree that it is an end of.
    near: Vec<Vec<usize>>,
    /// Everything, so that whatever hangs below something comes right after it.
    order: Vec<usize>,
    /// For each thing, its place in that order, and the place after the last one below it.
    span: Vec<(usize, usize)>,
    /// The arrow that each thing hangs from.
    up: Vec<Option<usize>>,
}

impl Tree {
    /// Shifts ranks until there is such a tree.
    fn new(ranks: &mut [i32], arrows: &[Arrow]) -> Tree {
        let count = ranks.len();
        let mut all_near: Vec<Vec<usize>> = vec![Vec::new(); count];
        for (i, (from, to)) in arrows.iter().enumerate() {
            all_near[*from].push(i);
            all_near[*to].push(i);
        }
        let mut near = vec![Vec::new(); count];
        let mut inside = vec![false; count];
        for start in 0..count {
            if inside[start] {
                continue;
            }
            inside[start] = true;
            let mut members = vec![start];
            loop {
                let mut looked_at = 0;
                while looked_at < members.len() {
                    let at = members[looked_at];
                    looked_at += 1;
                    for i in &all_near[at] {
                        let (from, to) = arrows[*i];
                        let other = if from == at { to } else { from };
                        if !inside[other] && ranks[to] - ranks[from] == 1 {
                            inside[other] = true;
                            near[at].push(*i);
                            near[other].push(*i);
                            members.push(other);
                        }
                    }
                }
                // Move all of it towards the nearest thing outside.
                let leaving = arrows.iter().filter(|(from, to)| inside[*from] != inside[*to]);
                let Some((from, to)) = leaving.min_by_key(|(from, to)| ranks[*to] - ranks[*from]) else { break };
                let slack = ranks[*to] - ranks[*from] - 1;
                let by = if inside[*from] { slack } else { -slack };
                members.iter().for_each(|i| ranks[*i] += by);
            }
        }
        let mut tree = Tree { near, order: Vec::new(), span: vec![(0, 0); count], up: vec![None; count] };
        tree.number(arrows);
        tree
    }

    fn number(&mut self, arrows: &[Arrow]) {
        let count = self.near.len();
        self.order.clear();
        self.span.fill((usize::MAX, 0));
        for start in 0..count {
            if self.span[start].0 != usize::MAX {
                continue;
            }
            self.up[start] = None;
            let mut waiting = vec![start];
            while let Some(at) = waiting.pop() {
                self.span[at] = (self.order.len(), self.order.len() + 1);
                self.order.push(at);
                let from = self.up[at];
                for i in self.near[at].iter().filter(|i| Some(**i) != from) {
                    let other = if arrows[*i].0 == at { arrows[*i].1 } else { arrows[*i].0 };
                    self.up[other] = Some(*i);
                    waiting.push(other);
                }
            }
        }
        for at in self.order.iter().rev() {
            if let Some(above) = self.above(*at, arrows) {
                self.span[above].1 = self.span[above].1.max(self.span[*at].1);
            }
        }
    }

    fn above(&self, at: usize, arrows: &[Arrow]) -> Option<usize> {
        let (from, to) = arrows[self.up[at]?];
        Some(if from == at { to } else { from })
    }
}

/// Network simplex: wherever moving a whole part of the tree makes arrows shorter in total, moves it as far as it goes.
fn shorten(ranks: &mut [i32], arrows: &[Arrow]) {
    let count = ranks.len();
    let mut tree = Tree::new(ranks, arrows);
    // How many more arrows leave each thing than arrive at it.
    let mut surplus = vec![0; count];
    for (from, to) in arrows {
        surplus[*from] += 1;
        surplus[*to] -= 1;
    }
    let mut start = 0;
    // It always ends by itself in practice, but nobody has proven that it does so quickly.
    let most = 10_000_000 / (count + arrows.len()).max(1) + 100;
    for _ in 0..most {
        // The surplus of everything from each thing down.
        let mut below = surplus.clone();
        for at in tree.order.iter().rev() {
            if let Some(above) = tree.above(*at, arrows) {
                below[above] += below[*at];
            }
        }
        let too_long = |at: &usize| match tree.up[*at] {
            // More arrows would become shorter than longer by pulling the two apart.
            Some(up) if arrows[up].0 == *at => below[*at] < 0,
            Some(_) => below[*at] > 0,
            None => false,
        };
        let Some(part) = (start..count).chain(0..start).find(too_long) else { return };
        start = part;

        let (first, end) = tree.span[part];
        let inside = |at: usize| (first..end).contains(&tree.span[at].0);
        let leave = tree.up[part].unwrap_or_default();
        let outward = arrows[leave].0 == part;
        // The shortest arrow that goes the other way keeps the two parts together from here on.
        let others = arrows.iter().enumerate().filter(|(_, (from, to))| match outward {
            true => !inside(*from) && inside(*to),
            false => inside(*from) && !inside(*to),
        });
        let Some((enter, (from, to))) = others.min_by_key(|(_, (from, to))| ranks[*to] - ranks[*from]) else { return };
        let slack = ranks[*to] - ranks[*from] - 1;
        let by = if outward { -slack } else { slack };
        tree.order[first..end].iter().for_each(|at| ranks[*at] += by);
        for end in [arrows[leave].0, arrows[leave].1] {
            tree.near[end].retain(|i| *i != leave);
        }
        tree.near[*from].push(enter);
        tree.near[*to].push(enter);
        tree.number(arrows);
    }
}

/// The order within each rank. Every arrow goes from a thing to one in the next rank.
pub fn order(ranks: &[usize], arrows: &[Arrow]) -> Vec<Vec<usize>> {
    let count = ranks.len();
    let down = neighbours(count, arrows.iter().copied());
    let up = neighbours(count, arrows.iter().map(|(from, to)| (*to, *from)));
    let mut layers = as_met(ranks, &down);
    let mut place = vec![0; count];
    for layer in &layers {
        put(layer, &mut place);
    }

    // Goes up and down, placing everything in the middle of what it connects to, until that stops helping.
    let count_all = |layers: &[Vec<usize>], place: &[usize]| -> usize {
        layers.windows(2).map(|pair| crossings(&pair[0], pair[1].len(), &down, place)).sum()
    };
    let mut best = (count_all(&layers, &place), layers.clone());
    let (mut sweep, mut since_best) = (0, 0);
    while best.0 > 0 && since_best < 4 {
        let last = layers.len().saturating_sub(1);
        for i in 0..last {
            let (layer, others) = if sweep % 2 == 1 { (i + 1, &up) } else { (last - 1 - i, &down) };
            arrange(&mut layers[layer], others, &place, sweep % 4 >= 2);
            put(&layers[layer], &mut place);
        }
        swap_neighbours(&mut layers, [&up, &down], &mut place);
        let crossings = count_all(&layers, &place);
        since_best += 1;
        // If it makes no difference, things stay in the order they were written in.
        if crossings < best.0 {
            best = (crossings, layers.clone());
            since_best = 0;
        }
        sweep += 1;
    }
    best.1
}

fn put(layer: &[usize], place: &mut [usize]) {
    for (i, at) in layer.iter().enumerate() {
        place[*at] = i;
    }
}

/// Everything in the order that a walk along the arrows comes across it, starting from the first rank.
fn as_met(ranks: &[usize], down: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut layers = vec![Vec::new(); ranks.iter().max().map_or(0, |last| last + 1)];
    let mut starts: Vec<usize> = (0..ranks.len()).collect();
    starts.sort_by_key(|i| ranks[*i]);
    let mut met = vec![false; ranks.len()];
    for start in starts {
        let mut waiting = vec![start];
        while let Some(at) = waiting.pop() {
            if !std::mem::replace(&mut met[at], true) {
                layers[ranks[at]].push(at);
                waiting.extend(down[at].iter().rev().filter(|next| !met[**next]));
            }
        }
    }
    layers
}

/// Sorts a layer by the average place of what each thing connects to. Things without any stay where they are.
fn arrange(layer: &mut [usize], others: &[Vec<usize>], place: &[usize], later_first: bool) {
    let mut movable: Vec<(f64, usize, usize)> = Vec::new();
    for (i, at) in layer.iter().enumerate().filter(|(_, at)| !others[**at].is_empty()) {
        let sum: usize = others[*at].iter().map(|other| place[*other]).sum();
        movable.push((sum as f64 / others[*at].len() as f64, i, *at));
    }
    movable.sort_unstable_by(|a, b| {
        let tie = if later_first { b.1.cmp(&a.1) } else { a.1.cmp(&b.1) };
        a.0.total_cmp(&b.0).then(tie)
    });
    let mut movable = movable.into_iter();
    for at in layer.iter_mut().filter(|at| !others[**at].is_empty()) {
        if let Some((.., next)) = movable.next() {
            *at = next;
        }
    }
}

/// Swaps things that are side by side wherever that leaves fewer crossings.
fn swap_neighbours(layers: &mut [Vec<usize>], others: [&[Vec<usize>]; 2], place: &mut [usize]) {
    // How many crossings two neighbours have with each other, less what they would have the other way around.
    let gain = |a: usize, b: usize, place: &[usize]| {
        let mut gain = 0;
        for others in others {
            for x in &others[a] {
                gain += others[b].iter().map(|y| (place[*x] as i64 - place[*y] as i64).signum()).sum::<i64>();
            }
        }
        gain
    };
    for _ in 0..4 {
        let mut swapped = false;
        for layer in layers.iter_mut() {
            for i in 1..layer.len() {
                let (a, b) = (layer[i - 1], layer[i]);
                if gain(a, b, place) > 0 {
                    layer.swap(i - 1, i);
                    (place[a], place[b]) = (i, i - 1);
                    swapped = true;
                }
            }
        }
        if !swapped {
            break;
        }
    }
}

/// How many arrows cross between a layer and the next, which has this many things in it.
fn crossings(layer: &[usize], next: usize, down: &[Vec<usize>], place: &[usize]) -> usize {
    // Counts, for each arrow, the earlier ones that end further along. Sums are kept in a Fenwick tree.
    let mut sums = vec![0; next + 1];
    let (mut crossings, mut arrows) = (0, 0);
    let mut ends: Vec<usize> = Vec::new();
    for at in layer {
        ends.clear();
        ends.extend(down[*at].iter().map(|to| place[*to]));
        ends.sort_unstable();
        for end in &ends {
            let (mut up_to, mut i) = (0, end + 1);
            while i > 0 {
                up_to += sums[i];
                i &= i - 1;
            }
            crossings += arrows - up_to;
            let mut i = end + 1;
            while i <= next {
                sums[i] += 1;
                i += i & i.wrapping_neg();
            }
            arrows += 1;
        }
    }
    crossings
}
