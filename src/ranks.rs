//! Puts the things in a flow into ranks, and lines them up with each other across it.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use crate::arrange::LANE;
use crate::layers;

/// Closer than this to being in line looks like a mistake, so finish the job.
const NEARLY: f64 = 24.0;

/// An edge of the flow, between two of its blocks.
pub struct Link {
    pub from: usize,
    pub to: usize,
    /// Where it meets them, across the flow and relative to their anchors.
    pub from_at: f64,
    pub to_at: f64,
    /// The size of its label, along and across the flow.
    pub label_along: f64,
    pub label_across: f64,
}

/// Part of an edge, between neighbouring ranks.
pub struct Segment {
    /// Positions across the flow.
    pub start: f64,
    pub end: f64,
    /// Room that its label needs between the ranks.
    pub label: f64,
}

pub struct Ranked {
    /// For each block, its rank and its position across the flow.
    pub ranks: Vec<usize>,
    pub across: Vec<f64>,
    /// Positions of the lanes kept free for arrows that pass other ranks.
    pub lanes: Vec<f64>,
    /// For each rank, what runs from there to the next.
    pub segments: Vec<Vec<Segment>>,
    /// The first and last position in use.
    pub bounds: (f64, f64),
}

/// Something in a rank: a block, or the lane of an arrow that passes through.
#[derive(Clone, Copy)]
struct Item {
    rank: usize,
    /// How far it reaches to either side.
    before: f64,
    after: f64,
    lane: bool,
}

struct Step {
    link: usize,
    from: usize,
    to: usize,
    from_at: f64,
    to_at: f64,
    label: f64,
}

/// `reaches` is how far each block reaches to either side of its anchor, across the flow.
pub fn rank(reaches: &[(f64, f64)], links: &[Link], gap: f64) -> Ranked {
    let mut items: Vec<Item> =
        reaches.iter().map(|(before, after)| Item { rank: 0, before: *before, after: *after, lane: false }).collect();
    make_room_for_labels(links, &mut items);
    let (ranks, steps) = order(links, &mut items);
    let across = line_up(&items, &ranks, &steps, gap);

    let mut segments: Vec<Vec<Segment>> = ranks.iter().map(|_| Vec::new()).collect();
    for s in &steps {
        let (start, end) = (across[s.from] + s.from_at, across[s.to] + s.to_at);
        segments[items[s.from].rank].push(Segment { start, end, label: s.label });
    }
    let placed = || items.iter().zip(&across);
    Ranked {
        bounds: (
            placed().map(|(i, x)| x - i.before).fold(f64::INFINITY, f64::min),
            placed().map(|(i, x)| x + i.after).fold(f64::NEG_INFINITY, f64::max),
        ),
        lanes: placed().filter(|(i, _)| i.lane).map(|(_, x)| *x).collect(),
        ranks: items.iter().take(reaches.len()).map(|i| i.rank).collect(),
        across: across[..reaches.len()].to_vec(),
        segments,
    }
}

/// A label sits next to whichever end of its arrow has no others.
fn make_room_for_labels(links: &[Link], items: &mut [Item]) {
    let (mut into, mut out) = (vec![0; items.len()], vec![0; items.len()]);
    for l in links {
        out[l.from] += 1;
        into[l.to] += 1;
    }
    let mut pairs = std::collections::HashSet::new();
    for l in links {
        if !pairs.insert((l.from.min(l.to), l.from.max(l.to))) {
            // A second arrow between the same two goes around the side.
            items[l.to].after += LANE * 2.0 + l.label_across;
        } else if l.label_across > 0.0 {
            let at_start = into[l.to] > 1 && out[l.from] == 1;
            let (end, port) = if at_start { (l.from, l.from_at) } else { (l.to, l.to_at) };
            let half = l.label_across / 2.0 + 4.0;
            items[end].before = items[end].before.max(half - port);
            items[end].after = items[end].after.max(half + port);
        }
    }
}

/// Puts every item in a rank, and the ranks in order. Adds an item for every lane.
fn order(links: &[Link], items: &mut Vec<Item>) -> (Vec<Vec<usize>>, Vec<Step>) {
    let arrows: Vec<(usize, usize)> = links.iter().map(|l| (l.from, l.to)).collect();
    let ranks = layers::ranks(items.len(), &arrows);
    for (item, rank) in items.iter_mut().zip(ranks) {
        item.rank = rank;
    }

    let mut steps = Vec::new();
    for (i, l) in links.iter().enumerate() {
        let mut ends = [(l.from, l.from_at), (l.to, l.to_at)];
        if items[l.from].rank > items[l.to].rank {
            ends.reverse();
        }
        let (first, last) = (items[ends[0].0].rank, items[ends[1].0].rank);
        let mut path = vec![ends[0]];
        for rank in first + 1..last {
            let labelled = l.label_across > 0.0 && rank == (first + last) / 2;
            let half = if labelled { l.label_across / 2.0 + 4.0 } else { LANE / 2.0 };
            path.push((items.len(), 0.0));
            items.push(Item { rank, before: half, after: half, lane: true });
        }
        path.push(ends[1]);
        let label = if path.len() == 2 { l.label_along } else { 0.0 };
        steps.extend(path.windows(2).map(|pair| {
            let [(from, from_at), (to, to_at)] = [pair[0], pair[1]];
            Step { link: i, from, to, from_at, to_at, label }
        }));
    }
    let ranks: Vec<usize> = items.iter().map(|i| i.rank).collect();
    let arrows: Vec<(usize, usize)> = steps.iter().map(|s| (s.from, s.to)).collect();
    (layers::order(&ranks, &arrows), steps)
}

/// Positions for every item. Chains of items get the very same one, so their arrows are straight; parents are
/// centred over their children where there is no one chain to follow.
fn line_up(items: &[Item], ranks: &[Vec<usize>], steps: &[Step], gap: f64) -> Vec<f64> {
    let next = chain_up(items, ranks, steps);

    // Every chain moves as one. Offsets are relative to its first item.
    let mut chain_of = vec![usize::MAX; items.len()];
    let mut offsets = vec![0.0; items.len()];
    let mut count = 0;
    for first in ranks.iter().flatten() {
        if chain_of[*first] != usize::MAX {
            continue;
        }
        let mut at = *first;
        chain_of[at] = count;
        while let Some((following, shift)) = next[at] {
            offsets[following] = offsets[at] + shift;
            chain_of[following] = count;
            at = following;
        }
        count += 1;
    }

    // How far apart neighbouring chains have to stay.
    let mut apart: Vec<(usize, usize, f64)> = Vec::new();
    for pair in ranks.iter().flat_map(|rank| rank.windows(2)) {
        let (a, b) = (pair[0], pair[1]);
        let between = if items[a].lane || items[b].lane { gap.min(LANE * 1.5) } else { gap };
        let distance = items[a].after + between + items[b].before;
        apart.push((chain_of[a], chain_of[b], distance + offsets[a] - offsets[b]));
    }
    let sorted = sort_chains(count, &apart);
    let mut left_of: Vec<Vec<(usize, f64)>> = vec![Vec::new(); count];
    let mut right_of: Vec<Vec<(usize, f64)>> = vec![Vec::new(); count];
    for (a, b, distance) in &apart {
        left_of[*b].push((*a, *distance));
        right_of[*a].push((*b, *distance));
    }
    // What arrows out and arrows in pull each chain towards: some distance from another chain.
    let mut pulls: Vec<[Vec<(usize, f64)>; 2]> = vec![Default::default(); count];
    for s in steps {
        let (a, b) = (chain_of[s.from], chain_of[s.to]);
        if a != b {
            let distance = (offsets[s.from] + s.from_at) - (offsets[s.to] + s.to_at);
            pulls[a][0].push((b, -distance));
            pulls[b][1].push((a, distance));
        }
    }

    let families = families(steps, &next, &chain_of, &offsets);

    let mut x = vec![0.0; count];
    for c in &sorted {
        x[*c] = left_of[*c].iter().map(|(a, d)| x[*a] + d).fold(0.0, f64::max);
    }
    // Arrows pull on both ends alike, ever more gently, and overlaps push both sides away alike.
    for round in 0..300 {
        let strength = (0.5 * (1.0 - f64::from(round) / 200.0)).max(0.0);
        for c in 0..count {
            for (target, distance) in &pulls[c][0] {
                let by = (x[*target] + distance - x[c]) * strength / 2.0;
                x[c] += by;
                x[*target] -= by;
            }
        }
        for Family { parent, children } in &families {
            // The smallest moves that centre it. Anything larger could make families push each other ever further.
            let by = off_centre(&x, *parent, children) / (children.len() + 1) as f64;
            x[*parent] -= by * children.len() as f64;
            children.iter().for_each(|(c, _)| x[*c] += by);
        }
        for (a, b, distance) in &apart {
            let by = (x[*a] + distance - x[*b]).max(0.0) / 2.0;
            x[*a] -= by;
            x[*b] += by;
        }
    }
    // What overlap is left can be solved by pushing right or by pushing left, and so also by the average of those.
    let (mut right, mut left) = (x.clone(), x);
    for c in &sorted {
        right[*c] = left_of[*c].iter().map(|(a, d)| right[*a] + d).fold(right[*c], f64::max);
    }
    for c in sorted.iter().rev() {
        left[*c] = right_of[*c].iter().map(|(b, d)| left[*b] - d).fold(left[*c], f64::min);
    }
    let mut x: Vec<f64> = right.iter().zip(&left).map(|(r, l)| (r + l) / 2.0).collect();

    for Family { parent, children } in &families {
        let by = off_centre(&x, *parent, children);
        let own = |c: &usize| children.iter().any(|(child, _)| child == c);
        let free = children.iter().all(|(c, _)| {
            left_of[*c].iter().all(|(a, d)| own(a) || x[*a] + d <= x[*c] + by + 0.01)
                && right_of[*c].iter().all(|(b, d)| own(b) || x[*c] + by + d <= x[*b] + 0.01)
        });
        if free {
            children.iter().for_each(|(c, _)| x[*c] += by);
        }
    }
    let in_family = |c: usize| families.iter().any(|f| f.children.iter().any(|(child, _)| *child == c));

    let mut blocks_in: Vec<Vec<f64>> = vec![Vec::new(); count];
    for (i, _) in items.iter().enumerate().filter(|(_, item)| !item.lane) {
        blocks_in[chain_of[i]].push(offsets[i]);
    }
    for c in 0..count {
        // What is centred on something, or over several others, stays there.
        if pulls[c].iter().any(|side| side.len() > 1) || in_family(c) {
            continue;
        }
        let pulled = pulls[c].iter().flatten().map(|(other, d)| x[*other] + d - x[c]);
        let columns = (0..count).filter(|other| *other != c).flat_map(|other| {
            let (x, own) = (&x, &blocks_in[c]);
            blocks_in[other].iter().flat_map(move |a| own.iter().map(move |b| x[other] + a - x[c] - b))
        });
        let free = |by: &f64| {
            left_of[c].iter().all(|(a, d)| x[*a] + d <= x[c] + by + 0.01)
                && right_of[c].iter().all(|(b, d)| x[c] + by + d <= x[*b] + 0.01)
        };
        let nearest = pulled
            .chain(columns)
            .filter(|by| by.abs() < NEARLY)
            .filter(free)
            .min_by(|a, b| a.abs().total_cmp(&b.abs()));
        x[c] += nearest.unwrap_or(0.0);
    }
    (0..items.len()).map(|i| x[chain_of[i]] + offsets[i]).collect()
}

/// Chains that belong evenly around the one that they all connect to, and how far from it they connect.
struct Family {
    parent: usize,
    children: Vec<(usize, f64)>,
}

/// How far the parent is beyond the middle of its children.
fn off_centre(x: &[f64], parent: usize, children: &[(usize, f64)]) -> f64 {
    children.iter().map(|(c, distance)| x[parent] + distance - x[*c]).sum::<f64>() / children.len() as f64
}

fn families(steps: &[Step], next: &[Option<(usize, f64)>], chain_of: &[usize], offsets: &[f64]) -> Vec<Family> {
    // Both ways: children below one parent, and parents above one child.
    let mut around: BTreeMap<(bool, usize), Vec<(usize, f64)>> = BTreeMap::new();
    for s in steps {
        let distance = (offsets[s.from] + s.from_at) - (offsets[s.to] + s.to_at);
        around.entry((true, s.from)).or_default().push((s.to, distance));
        around.entry((false, s.to)).or_default().push((s.from, -distance));
    }
    let mut families = Vec::new();
    for ((below, parent), others) in &around {
        let only_here = |other: usize| around[&(!below, other)].iter().all(|(p, _)| p == parent);
        let in_line = |other: usize| match below {
            true => next[*parent].is_some_and(|(n, _)| n == other),
            false => next[other].is_some_and(|(n, _)| n == *parent),
        };
        if !others.iter().all(|(other, _)| only_here(*other)) {
            continue;
        }
        let mut children: Vec<(usize, f64)> =
            others.iter().filter(|(other, _)| !in_line(*other)).map(|(other, d)| (chain_of[*other], *d)).collect();
        children.dedup_by_key(|(c, _)| *c);
        let mut chains: Vec<usize> = children.iter().map(|(c, _)| *c).chain([chain_of[*parent]]).collect();
        chains.sort_unstable();
        if chains.windows(2).any(|pair| pair[0] == pair[1]) {
            continue;
        }
        if children.len() == others.len() || (children.len() >= 2 && children.len().is_multiple_of(2)) {
            families.push(Family { parent: chain_of[*parent], children });
        }
    }
    families
}

/// For each item, the one in the next rank that goes in line with it, and how much further along its anchor is.
fn chain_up(items: &[Item], ranks: &[Vec<usize>], steps: &[Step]) -> Vec<Option<(usize, f64)>> {
    let order: HashMap<usize, usize> =
        ranks.iter().flat_map(|rank| rank.iter().enumerate().map(|(i, item)| (*item, i))).collect();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); items.len()];
    let mut parents: Vec<Vec<usize>> = vec![Vec::new(); items.len()];
    for s in steps {
        children[s.from].push(s.to);
        parents[s.to].push(s.from);
    }
    for list in children.iter_mut().chain(&mut parents) {
        list.sort_by_key(|i| order[i]);
        list.dedup();
    }
    // How long the path is that still follows, and the one that came before.
    let block = |i: usize| i32::from(!items[i].lane);
    let mut ahead = vec![0; items.len()];
    for i in ranks.iter().rev().flatten() {
        ahead[*i] = children[*i].iter().map(|c| ahead[*c] + block(*c)).max().unwrap_or(0);
    }
    let mut behind = vec![0; items.len()];
    for i in ranks.iter().flatten() {
        behind[*i] = parents[*i].iter().map(|p| behind[*p] + block(*p)).max().unwrap_or(0);
    }
    let main = |list: &[usize], length: &[i32]| {
        // Lanes can bend, so blocks come first.
        let blocks: Vec<usize> = list.iter().copied().filter(|i| !items[*i].lane).collect();
        match if blocks.is_empty() { list } else { &blocks } {
            [a, b] if length[*a] != length[*b] => Some(if length[*a] > length[*b] { *a } else { *b }),
            list if list.len() % 2 == 1 => Some(list[list.len() / 2]),
            _ => None,
        }
    };
    // Between the same two there may be several arrows, to different places inside a group.
    let mut shifts: HashMap<(usize, usize), Vec<f64>> = HashMap::new();
    for s in steps {
        shifts.entry((s.from, s.to)).or_default().push(s.from_at - s.to_at);
    }
    let middle = |s: &Step| {
        let mut all = shifts[&(s.from, s.to)].clone();
        all.sort_by(f64::total_cmp);
        (all[(all.len() - 1) / 2] + all[all.len() / 2]) / 2.0
    };

    let mut wanted: Vec<&Step> = steps
        .iter()
        .filter(|s| main(&children[s.from], &ahead) == Some(s.to) && main(&parents[s.to], &behind) == Some(s.from))
        .collect();
    let in_lane = |s: &Step| items[s.from].lane && items[s.to].lane;
    wanted.sort_by_key(|s| (!in_lane(s), Reverse(behind[s.from] + ahead[s.to]), s.link));
    let mut next = vec![None; items.len()];
    let mut accepted: Vec<Vec<(usize, usize)>> = vec![Vec::new(); ranks.len()];
    for s in wanted {
        let (a, b) = (order[&s.from], order[&s.to]);
        let rank = &mut accepted[items[s.from].rank];
        // Chains can't cross or share items.
        if rank.iter().all(|(c, d)| (*c < a && *d < b) || (*c > a && *d > b)) {
            rank.push((a, b));
            next[s.from] = Some((s.to, middle(s)));
        }
    }
    next
}

/// Left before right. Chains that don't cross always have such an order.
fn sort_chains(count: usize, apart: &[(usize, usize, f64)]) -> Vec<usize> {
    let mut waiting_for = vec![0; count];
    let mut after: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (a, b, _) in apart {
        waiting_for[*b] += 1;
        after[*a].push(*b);
    }
    let mut sorted: Vec<usize> = (0..count).filter(|c| waiting_for[*c] == 0).collect();
    let mut at = 0;
    while at < sorted.len() {
        for b in &after[sorted[at]] {
            waiting_for[*b] -= 1;
            if waiting_for[*b] == 0 {
                sorted.push(*b);
            }
        }
        at += 1;
    }
    debug_assert_eq!(sorted.len(), count);
    sorted
}
