//! 溶け合う玉の輪郭 (メタボール)。
//!
//! どの玉からも離れるほど弱くなる力を足し合わせ、力が 1 になる所をつなぐ。升目の角の力から、升ごとの切り口を求め (マーチングスクエア)、
//! 端どうしをつないで輪にする。

use std::collections::HashMap;

use crate::shape::Point;

/// 升の大きさと、1 辺の升の数の上限。大きく伸びたら、升のほうを粗くする。
const CELL: f32 = 1.9;
const CELLS_MAX: f32 = 320.;
/// 力の届く所。半径の何倍か。
const REACH: f32 = 2.;

/// 升の辺。左上の角の番号と、縦の辺か。
type Edge = (usize, usize, bool);

/// 玉の輪郭。離れた玉は別の輪になる。
pub fn around(balls: &[(Point, f32)], unit: f32) -> Vec<Vec<Point>> {
    let balls: Vec<_> = balls.iter().filter(|(_, radius)| *radius > 0.3).collect();
    let (mut low, mut high) = (Point::new(f32::MAX, f32::MAX), Point::new(f32::MIN, f32::MIN));
    for (at, radius) in &balls {
        let reach = radius * REACH;
        (low.x, low.y) = (low.x.min(at.x - reach), low.y.min(at.y - reach));
        (high.x, high.y) = (high.x.max(at.x + reach), high.y.max(at.y + reach));
    }
    if balls.is_empty() {
        return Vec::new();
    }
    let size = high - low;
    let cell = (CELL * unit).max(size.x.max(size.y) / CELLS_MAX);
    let (columns, rows) = ((size.x / cell) as usize + 2, (size.y / cell) as usize + 2);
    let corner = |x: usize, y: usize| low + Point::new(x as f32, y as f32) * cell;
    // 玉ごとに、届く所の角にだけ足す。段ごとの届いた範囲を覚え、輪郭もその中だけで探す
    let mut forces = vec![0_f32; rows * columns];
    let mut spans = vec![(columns, 0); rows];
    for (at, radius) in &balls {
        let reach = radius * REACH;
        let cells = |middle: f32, most: usize| {
            let first = ((middle - reach) / cell).ceil().max(0.) as usize;
            first..=(((middle + reach) / cell) as usize).min(most - 1)
        };
        let middle = *at - low;
        for y in cells(middle.y, rows) {
            let across = cells(middle.x, columns);
            spans[y] = (spans[y].0.min(*across.start()), spans[y].1.max(*across.end()));
            for x in across {
                let far = (corner(x, y) - *at).length() / reach;
                forces[y * columns + x] += (1. - far * far).max(0.).powi(2) * FULL;
            }
        }
    }
    let at = |x: usize, y: usize| forces[y * columns + x];
    // 辺の上の、力がちょうど 1 になる所
    let cut = |(x, y, is_down): Edge| {
        let (to_x, to_y) = if is_down { (x, y + 1) } else { (x + 1, y) };
        let (a, b) = (at(x, y), at(to_x, to_y));
        corner(x, y) + (corner(to_x, to_y) - corner(x, y)) * ((1. - a) / (b - a)).clamp(0., 1.)
    };
    // 内側を右に見て進む向きにそろえるので、切り口の終わりは、必ず隣の升の始まりになる
    let mut next: HashMap<Edge, Edge> = HashMap::new();
    for y in 0..rows - 1 {
        // 段に届いた角の、左隣の升から
        let (first, last) = (spans[y].0.min(spans[y + 1].0), spans[y].1.max(spans[y + 1].1));
        for x in first.saturating_sub(1)..(last + 1).min(columns - 1) {
            let is_in = |x, y| at(x, y) >= 1.;
            let inside = [is_in(x, y), is_in(x + 1, y), is_in(x + 1, y + 1), is_in(x, y + 1)];
            let sides = [(x, y, false), (x + 1, y, true), (x, y + 1, false), (x, y, true)];
            // 時計回りに見て、外から中へ入る辺と、中から外へ出る辺
            let enters = (0..4).filter(|&n| !inside[n] && inside[(n + 1) % 4]);
            for enter in enters {
                let leave = (1..4).map(|n| (enter + n) % 4).find(|&n| inside[n] && !inside[(n + 1) % 4]);
                if let Some(leave) = leave {
                    next.insert(sides[leave], sides[enter]);
                }
            }
        }
    }
    let mut starts: Vec<_> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut loops = Vec::new();
    for start in starts {
        let (mut edge, mut points) = (start, Vec::new());
        while let Some(to) = next.remove(&edge) {
            points.push(cut(edge));
            edge = to;
        }
        if points.len() > 2 {
            loops.push(rounded(&points));
        }
    }
    loops
}

/// 玉が 1 つだけのときに、輪郭が半径と同じになる強さ。
const FULL: f32 = {
    let near = 1. - 1. / (REACH * REACH);
    1. / (near * near)
};

/// 角を落とす。
fn rounded(line: &[Point]) -> Vec<Point> {
    let next = |n: usize| line[(n + 1) % line.len()];
    (0..line.len()).flat_map(|n| [0.25, 0.75].map(|t| line[n] + (next(n) - line[n]) * t)).collect()
}
