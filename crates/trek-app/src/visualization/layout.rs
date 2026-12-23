//! Geometry for the visualizations, kept apart from drawing so it can be tested: "nice" axis
//! scales, squarified treemaps, layered flow diagrams and timeline lanes.

/// Under it a number is drawn as zero: a tick's step, or one over the range, would be too small or
/// too large to hold.
const LEAST: f64 = 1e-290;

/// A linear axis rounded out to "nice" 1-2-5 steps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scale {
    pub lo: f64,
    pub hi: f64,
    pub step: f64,
}

impl Scale {
    /// `min..max` widened to whole steps of about `target` ticks. A flat range still gets an
    /// axis: around zero when it is zero, else from zero to it.
    pub fn nice(min: f64, max: f64, target: usize) -> Scale {
        let (mut min, mut max) = (min.min(max), max.max(min));
        let most = min.abs().max(max.abs());
        if most < LEAST {
            (min, max) = (0.0, 1.0);
        } else if max - min <= most * 1e-14 {
            if max > 0.0 {
                min = 0.0;
            } else {
                max = 0.0;
            }
        }
        let step = nice_round((max - min) / target.max(1) as f64);
        let lo = (min / step).floor() * step;
        let hi = (max / step).ceil() * step;
        Scale { lo, hi, step }
    }

    /// The tick values from `lo` to `hi`, inclusive.
    pub fn ticks(&self) -> Vec<f64> {
        let n = ((self.hi - self.lo) / self.step).round() as usize;
        (0..=n.min(64))
            .map(|i| self.lo + i as f64 * self.step)
            .map(|v| if v.abs() < self.step * 1e-9 { 0.0 } else { v })
            .collect()
    }

    /// Where `value` falls on the axis, 0 at `lo` to 1 at `hi`.
    pub fn frac(&self, value: f64) -> f32 {
        if self.hi > self.lo {
            ((value - self.lo) / (self.hi - self.lo)) as f32
        } else {
            0.0
        }
    }
}

/// The 1, 2 or 5 × 10ⁿ nearest `raw` (Heckbert's "nice numbers"): a scale's step, so the
/// tick count lands near the one asked for rather than always under it.
fn nice_round(raw: f64) -> f64 {
    if !raw.is_finite() || raw <= 0.0 {
        return 1.0;
    }
    let magnitude = 10f64.powf(raw.log10().floor());
    let normalized = raw / magnitude;
    let nice = if normalized < 1.5 {
        1.0
    } else if normalized < 3.0 {
        2.0
    } else if normalized < 7.0 {
        5.0
    } else {
        10.0
    };
    nice * magnitude
}

/// A rectangle in whatever units the caller lays out in.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Squarified treemap (Bruls, Huizing & van Wijk): tiles of area proportional to `weights`
/// filling `bounds`, kept as close to square as the order allows. Returned in input order.
pub fn squarify(weights: &[f64], bounds: Rect) -> Vec<Rect> {
    let mut out = vec![Rect::default(); weights.len()];
    let total: f64 = weights.iter().filter(|w| **w > 0.0).sum();
    if total <= 0.0 || bounds.w <= 0.0 || bounds.h <= 0.0 {
        return out;
    }
    let whole = (bounds.w * bounds.h) as f64;
    let mut order: Vec<usize> = (0..weights.len()).filter(|i| weights[*i] > 0.0).collect();
    order.sort_by(|a, b| weights[*b].total_cmp(&weights[*a]));
    let area = |i: usize| (weights[i] / total * whole) as f32;
    // The worst aspect ratio in a row of `sum` total area along a side of `side`.
    let worst = |row: &[usize], side: f32| -> f32 {
        let sum: f32 = row.iter().map(|i| area(*i)).sum();
        let (lo, hi) = row
            .iter()
            .map(|i| area(*i))
            .fold((f32::MAX, 0f32), |(lo, hi), a| (lo.min(a), hi.max(a)));
        let (s2, side2) = (sum * sum, side * side);
        (side2 * hi / s2).max(s2 / (side2 * lo.max(f32::EPSILON)))
    };
    let mut rect = bounds;
    let mut row: Vec<usize> = Vec::new();
    let place = |row: &[usize], rect: &mut Rect, out: &mut Vec<Rect>| {
        let sum: f32 = row.iter().map(|i| area(*i)).sum();
        if rect.w >= rect.h {
            // A column down the left edge.
            let thick = if rect.h > 0.0 { sum / rect.h } else { 0.0 };
            let mut y = rect.y;
            for i in row {
                let h = if thick > 0.0 { area(*i) / thick } else { 0.0 };
                out[*i] = Rect {
                    x: rect.x,
                    y,
                    w: thick,
                    h,
                };
                y += h;
            }
            rect.x += thick;
            rect.w = (rect.w - thick).max(0.0);
        } else {
            // A row along the top edge.
            let thick = if rect.w > 0.0 { sum / rect.w } else { 0.0 };
            let mut x = rect.x;
            for i in row {
                let w = if thick > 0.0 { area(*i) / thick } else { 0.0 };
                out[*i] = Rect {
                    x,
                    y: rect.y,
                    w,
                    h: thick,
                };
                x += w;
            }
            rect.y += thick;
            rect.h = (rect.h - thick).max(0.0);
        }
    };
    for i in order {
        let side = rect.w.min(rect.h);
        let mut grown = row.clone();
        grown.push(i);
        if row.is_empty() || worst(&grown, side) <= worst(&row, side) {
            row = grown;
        } else {
            place(&row, &mut rect, &mut out);
            row = vec![i];
        }
    }
    if !row.is_empty() {
        place(&row, &mut rect, &mut out);
    }
    out
}

/// A layered (Sugiyama-style) layout of a directed graph, ranks running top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct FlowLayout {
    /// Each node's rank (row), 0 at the top.
    pub rank: Vec<usize>,
    /// Each node's centre across, in slots (0.0 is the middle of the first slot).
    pub x: Vec<f32>,
    /// Slots across: the widest rank.
    pub slots: usize,
    pub ranks: usize,
    /// Edges that point back up a rank (a cycle) — drawn around the side.
    pub back: Vec<bool>,
    /// Where each edge crosses the ranks between its ends: (rank, x in slots), top down.
    pub routes: Vec<Vec<(usize, f32)>>,
}

/// Rank by longest path from the sources (cycles broken where a depth-first walk meets them),
/// order each rank by group then by the barycentre of its neighbours to cut crossings, and
/// place nodes over their parents where the order allows.
pub fn flow_layout(nodes: usize, edges: &[(usize, usize)], groups: &[Option<usize>]) -> FlowLayout {
    let n = nodes;
    // Back edges: the ones a depth-first walk finds pointing at a node still on its stack.
    let mut back = vec![false; edges.len()];
    let mut state = vec![0u8; n]; // 0 new, 1 on stack, 2 done
    let out: Vec<Vec<(usize, usize)>> = (0..n)
        .map(|v| {
            edges
                .iter()
                .enumerate()
                .filter(|(_, e)| e.0 == v)
                .map(|(i, e)| (i, e.1))
                .collect()
        })
        .collect();
    for root in 0..n {
        if state[root] != 0 {
            continue;
        }
        let mut stack = vec![(root, 0usize)];
        state[root] = 1;
        while let Some(&mut (v, ref mut next)) = stack.last_mut() {
            if let Some(&(edge, w)) = out[v].get(*next) {
                *next += 1;
                match state[w] {
                    0 => {
                        state[w] = 1;
                        stack.push((w, 0));
                    }
                    1 => back[edge] = true,
                    _ => {}
                }
            } else {
                state[v] = 2;
                stack.pop();
            }
        }
    }
    let forward: Vec<(usize, usize)> = edges
        .iter()
        .zip(&back)
        .filter(|(_, b)| !**b)
        .map(|(e, _)| *e)
        .collect();
    // Longest path: relax in topological order (Kahn's).
    let mut indegree = vec![0usize; n];
    for (_, to) in &forward {
        indegree[*to] += 1;
    }
    let mut queue: std::collections::VecDeque<usize> =
        (0..n).filter(|v| indegree[*v] == 0).collect();
    let mut rank = vec![0usize; n];
    while let Some(v) = queue.pop_front() {
        for (from, to) in forward.iter().filter(|(from, _)| *from == v) {
            rank[*to] = rank[*to].max(rank[*from] + 1);
            indegree[*to] -= 1;
            if indegree[*to] == 0 {
                queue.push_back(*to);
            }
        }
    }
    let ranks = rank.iter().max().map_or(0, |r| r + 1);
    // An edge across several ranks passes through a virtual node in each one between, so it
    // takes a slot of its own there instead of running through the nodes in its way.
    let real = n;
    let mut groups: Vec<Option<usize>> = (0..n).map(|v| groups.get(v).copied().flatten()).collect();
    let mut chains: Vec<Vec<usize>> = vec![Vec::new(); edges.len()];
    let mut through: Vec<(usize, usize)> = Vec::new();
    for (e, (from, to)) in edges.iter().enumerate() {
        if back[e] {
            continue;
        }
        let mut prev = *from;
        for r in rank[*from] + 1..rank[*to] {
            let v = rank.len();
            rank.push(r);
            groups.push(groups[*from]);
            chains[e].push(v);
            through.push((prev, v));
            prev = v;
        }
        through.push((prev, *to));
    }
    let forward = through;
    let n = rank.len();
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); ranks];
    for v in 0..n {
        rows[rank[v]].push(v);
    }
    let group_key = |v: usize| groups.get(v).copied().flatten().unwrap_or(usize::MAX);
    let position = |rows: &[Vec<usize>]| {
        let mut pos = vec![0f32; n];
        for row in rows {
            for (i, v) in row.iter().enumerate() {
                pos[*v] = i as f32 - (row.len() as f32 - 1.0) / 2.0;
            }
        }
        pos
    };
    for row in rows.iter_mut() {
        row.sort_by_key(|v| group_key(*v));
    }
    // A few sweeps down and up, sorting by group, then the mean position of the neighbours in
    // the rank just placed.
    for sweep in 0..4 {
        let pos = position(&rows);
        let down = sweep % 2 == 0;
        let order: Vec<usize> = if down {
            (1..ranks).collect()
        } else {
            (0..ranks.saturating_sub(1)).rev().collect()
        };
        let mut pos = pos;
        for r in order {
            let mut keyed: Vec<(usize, f32, usize)> = rows[r]
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let near: Vec<f32> = forward
                        .iter()
                        .filter_map(|(a, b)| {
                            if down && *b == *v {
                                Some(pos[*a])
                            } else if !down && *a == *v {
                                Some(pos[*b])
                            } else {
                                None
                            }
                        })
                        .collect();
                    let bary = if near.is_empty() {
                        pos[*v]
                    } else {
                        near.iter().sum::<f32>() / near.len() as f32
                    };
                    (group_key(*v), bary, i)
                })
                .collect();
            keyed.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
            rows[r] = keyed.iter().map(|k| rows[r][k.2]).collect();
            for (i, v) in rows[r].iter().enumerate() {
                pos[*v] = i as f32 - (rows[r].len() as f32 - 1.0) / 2.0;
            }
        }
    }
    // Coordinates in slots: each rank over the mean of its parents, a slot apart, inside the
    // widest rank.
    let slots = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    let max_x = (slots - 1) as f32;
    let mut x = vec![0f32; n];
    let settle = |row: &[usize], want: &[f32]| -> Vec<f32> {
        let mut at: Vec<f32> = want.to_vec();
        for i in 0..at.len() {
            at[i] = at[i].clamp(0.0, max_x);
            if i > 0 {
                at[i] = at[i].max(at[i - 1] + 1.0);
            }
        }
        for i in (0..at.len()).rev() {
            let cap = if i + 1 < at.len() {
                at[i + 1] - 1.0
            } else {
                max_x
            };
            at[i] = at[i].min(cap);
        }
        debug_assert_eq!(at.len(), row.len());
        at
    };
    for (r, row) in rows.iter().enumerate() {
        let centred = |i: usize| i as f32 + (slots - row.len()) as f32 / 2.0;
        let want: Vec<f32> = row
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let parents: Vec<f32> = forward
                    .iter()
                    .filter(|(a, b)| *b == *v && rank[*a] < r)
                    .map(|(a, _)| x[*a])
                    .collect();
                if parents.is_empty() {
                    centred(i)
                } else {
                    parents.iter().sum::<f32>() / parents.len() as f32
                }
            })
            .collect();
        for (v, at) in row.iter().zip(settle(row, &want)) {
            x[*v] = at;
        }
    }
    // Then once back up: a parent moves toward the middle of its children where it can.
    for row in rows.iter().rev() {
        let want: Vec<f32> = row
            .iter()
            .map(|v| {
                let kids: Vec<f32> = forward
                    .iter()
                    .filter(|(a, _)| *a == *v)
                    .map(|(_, b)| x[*b])
                    .collect();
                if kids.is_empty() {
                    x[*v]
                } else {
                    (x[*v] + kids.iter().sum::<f32>() / kids.len() as f32) / 2.0
                }
            })
            .collect();
        for (v, at) in row.iter().zip(settle(row, &want)) {
            x[*v] = at;
        }
    }
    let routes = chains
        .iter()
        .map(|chain| chain.iter().map(|v| (rank[*v], x[*v])).collect())
        .collect();
    rank.truncate(real);
    x.truncate(real);
    FlowLayout {
        rank,
        x,
        slots,
        ranks: ranks.max(1),
        back,
        routes,
    }
}

/// `want` moved as little as keeps its members `gap` apart and between `lo` and `hi`: where names
/// stand beside what they name. In the order given; when they can't all fit they overlap evenly.
pub fn spread(want: &[f32], gap: f32, lo: f32, hi: f32) -> Vec<f32> {
    let n = want.len();
    if n == 0 {
        return Vec::new();
    }
    let gap = if n > 1 {
        gap.min((hi - lo).max(0.) / (n - 1) as f32)
    } else {
        gap
    };
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| want[*a].total_cmp(&want[*b]).then(a.cmp(b)));
    // Runs of names that touch move as one, to the mean of where they'd stand (each measured as
    // though it were the first of its run).
    let mut runs: Vec<(f32, usize)> = Vec::new();
    for i in &order {
        let mut run = (want[*i], 1);
        while let Some((at, count)) = runs.last().copied() {
            if at + count as f32 * gap <= run.0 {
                break;
            }
            runs.pop();
            let joined = count + run.1;
            let sum = at * count as f32 + (run.0 - count as f32 * gap) * run.1 as f32;
            run = (sum / joined as f32, joined);
        }
        runs.push(run);
    }
    let mut placed: Vec<f32> = runs
        .iter()
        .flat_map(|(at, count)| (0..*count).map(move |k| at + k as f32 * gap))
        .collect();
    for k in 0..n {
        let floor = if k == 0 { lo } else { placed[k - 1] + gap };
        placed[k] = placed[k].max(floor);
    }
    for k in (0..n).rev() {
        let ceiling = if k + 1 == n { hi } else { placed[k + 1] - gap };
        placed[k] = placed[k].min(ceiling);
    }
    let mut out = vec![0.; n];
    for (k, i) in order.iter().enumerate() {
        out[*i] = placed[k];
    }
    out
}

/// Words on a line down from `from` to `to` (both across), out of rank `rank`, `wide` when whole.
pub struct LineWords {
    pub rank: usize,
    pub from: f32,
    pub to: f32,
    pub wide: f32,
}

/// Where each of `words` stands on its line, as (across, how far down, how wide): on the first of
/// `rows` (each a share of the way down) where it's clear of the ones before it, else where the
/// most of it shows.
pub fn on_lines(words: &[LineWords], rows: &[f32]) -> Vec<(f32, f32, f32)> {
    /// Between two that stand side by side.
    const APART: f32 = 6.;
    let mut placed: Vec<(f32, f32, f32)> = Vec::new();
    for word in words {
        let mut best = (0., 0., f32::MIN);
        for row in rows {
            let x = word.from + (word.to - word.from) * across(*row);
            let room = (placed.iter().zip(words))
                .filter(|((_, down, _), other)| down == row && other.rank == word.rank)
                .map(|((at, _, wide), _)| ((at - x).abs() - APART) * 2. - wide)
                .fold(word.wide, f32::min);
            if room > best.2 {
                best = (x, *row, room);
            }
            if room >= word.wide {
                break;
            }
        }
        placed.push((best.0, best.1, best.2.max(28.)));
    }
    placed
}

/// How far across a flow's line is once it's `down` of the way (it leaves and arrives upright: a
/// cubic with its handles half way).
fn across(down: f32) -> f32 {
    let (mut lo, mut hi) = (0f32, 1f32);
    for _ in 0..16 {
        let t = (lo + hi) / 2.;
        if 1.5 * t * (1. - t) + t * t * t < down {
            lo = t;
        } else {
            hi = t;
        }
    }
    lo * lo * (3. - 2. * lo)
}

/// Each value's share of a turn: every part that is there takes at least a sliver that shows, and
/// the others give it up between them.
pub fn slices(values: &[f64]) -> Vec<f32> {
    const LEAST: f64 = 0.008;
    let total: f64 = values.iter().filter(|v| **v > 0.).sum();
    if total <= 0. {
        return vec![0.; values.len()];
    }
    let small = |v: f64| v > 0. && v / total < LEAST;
    let slivers = values.iter().filter(|v| small(**v)).count() as f64 * LEAST;
    let rest: f64 = values.iter().filter(|v| **v > 0. && !small(**v)).sum();
    values
        .iter()
        .map(|v| {
            if *v <= 0. {
                0.
            } else if small(*v) {
                LEAST as f32
            } else {
                (v / rest * (1. - slivers)) as f32
            }
        })
        .collect()
}

/// Rows for spans `(start, end)` so that none overlap within a row: each takes the first row
/// free by its start. `gap` keeps touching spans apart.
pub fn pack(spans: &[(f64, f64)], gap: f64) -> Vec<usize> {
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by(|a, b| spans[*a].0.total_cmp(&spans[*b].0).then(a.cmp(b)));
    let mut ends: Vec<f64> = Vec::new();
    let mut row = vec![0; spans.len()];
    for i in order {
        let (start, end) = spans[i];
        match ends.iter().position(|e| *e + gap <= start) {
            Some(r) => {
                ends[r] = end;
                row[i] = r;
            }
            None => {
                row[i] = ends.len();
                ends.push(end);
            }
        }
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nice_scales_land_on_one_two_five() {
        assert_eq!(nice_round(0.8), 1.0);
        assert_eq!(nice_round(1.3), 1.0);
        assert_eq!(nice_round(2.4), 2.0);
        assert_eq!(nice_round(3.0), 5.0);
        assert_eq!(nice_round(7.0), 10.0);
        assert_eq!(nice_round(230.0), 200.0);
        let s = Scale::nice(0.0, 940.0, 4);
        assert_eq!((s.lo, s.hi, s.step), (0.0, 1000.0, 200.0));
        assert_eq!(s.ticks(), vec![0.0, 200.0, 400.0, 600.0, 800.0, 1000.0]);
        let s = Scale::nice(-18.0, 42.0, 4);
        assert_eq!((s.lo, s.hi, s.step), (-20.0, 60.0, 20.0));
        assert_eq!(s.frac(0.0), 0.25);
        // Flat data still has an axis.
        assert_eq!(Scale::nice(0.0, 0.0, 4).hi, 1.0);
        assert_eq!(Scale::nice(5.0, 5.0, 4).lo, 0.0);
        assert_eq!(Scale::nice(-5.0, -5.0, 4).hi, 0.0);
        // The smallest numbers there are, alone and beside large ones.
        for values in [
            [1e-300, 2e-300],
            [5e-324, 5e-324],
            [1e-323, 2e-323],
            [1e-300, 1e15],
            [-5e-324, -2e-323],
            [-1e-300, 1e-300],
            [-1e15, -1e-300],
            [100.0, 100.00000000000003],
        ] {
            for target in [1, 3, 4, 6] {
                let s = Scale::nice(values[0], values[1], target);
                let ticks = s.ticks();
                assert!(s.step > 0.0 && s.hi > s.lo, "{values:?}: {s:?}");
                assert!((2..=12).contains(&ticks.len()), "{values:?}: {ticks:?}");
                assert!(ticks.iter().all(|t| t.is_finite()), "{values:?}");
                for v in values {
                    assert!((-1e-6..=1.0 + 1e-6).contains(&s.frac(v)), "{v}: {s:?}");
                }
            }
        }
        let small = Scale::nice(0.0, 2e-200, 3);
        assert!(small.frac(2e-200) > 0.6 && small.frac(1e-200) > 0.3);
        // Ticks don't drift into -0 or 0.30000000000000004.
        assert!(
            Scale::nice(0.0, 0.9, 3)
                .ticks()
                .iter()
                .all(|t| (t * 10.0).fract().abs() < 1e-9 || (t * 10.0).fract().abs() > 1.0 - 1e-9)
        );
    }

    #[test]
    fn treemaps_fill_their_box_with_proportional_near_square_tiles() {
        let weights = [6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0];
        let bounds = Rect {
            x: 0.0,
            y: 0.0,
            w: 6.0,
            h: 4.0,
        };
        let tiles = squarify(&weights, bounds);
        let total: f64 = weights.iter().sum();
        for (tile, weight) in tiles.iter().zip(weights) {
            let area = tile.w * tile.h;
            assert!(
                (area as f64 - weight / total * 24.0).abs() < 1e-3,
                "{tile:?} for {weight}"
            );
            assert!(
                tile.x >= -1e-4
                    && tile.y >= -1e-4
                    && tile.x + tile.w <= 6.0 + 1e-3
                    && tile.y + tile.h <= 4.0 + 1e-3
            );
            // Squarified: nothing degenerates into a sliver.
            assert!(tile.w.max(tile.h) / tile.w.min(tile.h) < 4.0, "{tile:?}");
        }
        // No two tiles overlap.
        for (i, a) in tiles.iter().enumerate() {
            for b in &tiles[i + 1..] {
                let overlap = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
                let overlap_y = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
                assert!(overlap <= 1e-3 || overlap_y <= 1e-3, "{a:?} {b:?}");
            }
        }
        assert_eq!(squarify(&[1.0], bounds), vec![bounds]);
        let tiny = squarify(&[2e-323, 1e-323], bounds);
        assert!(
            (tiny[0].w * tiny[0].h - 16.0).abs() < 1e-3,
            "their shares are the same: {tiny:?}"
        );
    }

    #[test]
    fn flows_rank_by_longest_path_and_keep_chains_straight() {
        // a → b → d, a → c → d, d → e; plus a long edge a → e.
        let edges = [(0, 1), (0, 2), (1, 3), (2, 3), (3, 4), (0, 4)];
        let layout = flow_layout(5, &edges, &[None; 5]);
        assert_eq!(layout.rank, vec![0, 1, 1, 2, 3]);
        assert_eq!(layout.ranks, 4);
        assert!(layout.back.iter().all(|b| !b));
        assert!(layout.x[1] != layout.x[2]);
        // The long edge a → e crosses ranks 1 and 2 in slots of its own, clear of b, c and d.
        assert_eq!(
            layout.routes[5].iter().map(|(r, _)| *r).collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert_eq!(layout.slots, 3);
        for (r, x) in &layout.routes[5] {
            assert!(
                (0..5).all(|v| layout.rank[v] != *r || (layout.x[v] - x).abs() >= 1.0),
                "{layout:?}"
            );
        }
        assert!(layout.routes[..5].iter().all(Vec::is_empty));
        // A cycle is broken, not looped forever, and its closing edge is marked.
        let cyclic = flow_layout(3, &[(0, 1), (1, 2), (2, 0)], &[None; 3]);
        assert_eq!(cyclic.rank, vec![0, 1, 2]);
        assert_eq!(cyclic.back, vec![false, false, true]);
    }

    #[test]
    fn flows_order_ranks_to_avoid_crossings_and_keep_groups_together() {
        // Parents a, b; children listed crossed: y under b, x under a.
        let edges = [(0, 3), (1, 2)];
        let layout = flow_layout(4, &edges, &[None; 4]);
        assert!(layout.x[0] < layout.x[1]);
        assert!(
            layout.x[3] < layout.x[2],
            "children follow their parents: {:?}",
            layout.x
        );
        // Groups stay contiguous within a rank.
        let groups = [Some(0), Some(1), Some(0), Some(1)];
        let layout = flow_layout(4, &[], &groups);
        let mut by_x: Vec<usize> = (0..4).collect();
        by_x.sort_by(|a, b| layout.x[*a].total_cmp(&layout.x[*b]));
        assert_eq!(
            by_x.iter().map(|v| groups[*v]).collect::<Vec<_>>(),
            vec![Some(0), Some(0), Some(1), Some(1)]
        );
        // Every node stays inside the slots, a slot apart from its rank's others.
        for v in 0..4 {
            assert!(layout.x[v] >= 0.0 && layout.x[v] <= (layout.slots - 1) as f32);
        }
    }

    #[test]
    fn lanes_pack_spans_without_overlap() {
        let rows = pack(
            &[(0.0, 2.0), (1.0, 3.0), (2.5, 4.0), (3.5, 5.0), (3.0, 5.0)],
            0.25,
        );
        assert_eq!(rows, vec![0, 1, 0, 1, 2]);
        assert_eq!(pack(&[(0.0, 1.0), (1.0, 2.0)], 0.0), vec![0, 0]);
    }

    #[test]
    fn names_at_the_ends_of_lines_keep_apart() {
        // Far enough apart already: where they wanted to be.
        assert_eq!(spread(&[10., 50., 90.], 20., 0., 100.), [10., 50., 90.]);
        // Two at one place part evenly, and the order given is the order returned.
        assert_eq!(spread(&[50., 50.], 20., 0., 100.), [40., 60.]);
        assert_eq!(spread(&[90., 10.], 20., 0., 100.), [90., 10.]);
        // At an edge they stack inward, and none leaves.
        let at = spread(&[100., 99., 98.], 20., 0., 100.);
        assert_eq!(at, [100., 80., 60.]);
        // No room for all: evenly, inside.
        assert_eq!(spread(&[5., 5., 5.], 80., 0., 100.), [0., 50., 100.]);
        assert!(spread(&[], 20., 0., 100.).is_empty());
    }

    #[test]
    fn a_sliver_still_shows_and_the_turn_is_whole() {
        let turns = slices(&[4181., 3., 12., 0.]);
        assert!(turns[1] >= 0.008 && turns[2] >= 0.008 && turns[3] == 0.);
        assert!((turns.iter().sum::<f32>() - 1.).abs() < 1e-4);
        assert_eq!(slices(&[1., 1.]), [0.5, 0.5]);
        assert_eq!(slices(&[0., 0.]), [0., 0.]);
        assert_eq!(slices(&[7.]), [1.]);
    }

    #[test]
    fn words_on_crossing_lines_stand_clear_of_each_other() {
        assert!((across(0.5) - 0.5).abs() < 0.001);
        assert!(across(0.2) < 0.15 && across(0.8) > 0.85);
        // Two boxes over two, each with a line to both.
        let words: Vec<LineWords> = [(100., 100.), (100., 300.), (300., 100.), (300., 300.)]
            .map(|(from, to)| LineWords {
                rank: 0,
                from,
                to,
                wide: 90.,
            })
            .into();
        assert!(on_lines(&words, &[0.5]).iter().any(|w| w.2 < 90.));
        let placed = on_lines(&words, &[0.5, 0.2, 0.8]);
        assert!(placed.iter().all(|w| w.2 >= 90.), "{placed:?}");
        for (i, a) in placed.iter().enumerate() {
            for b in &placed[..i] {
                assert!(a.1 != b.1 || (a.0 - b.0).abs() >= 90., "{placed:?}");
            }
        }
    }
}
