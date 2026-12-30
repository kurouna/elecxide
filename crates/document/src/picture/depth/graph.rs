//! 要素から要素への矢印をたどり、深さと、描かれる要素の数を足す。

use constants::preview::{MAX_DRAWING_ELEMENTS, MAX_DRAWING_LEVELS};

use super::css::Way;

/// 要素の番号。文書に現れる順。
pub(super) type Element = u32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    /// 内側の要素。
    Child,
    /// 内側に書いてあるが、そこでは描かれない要素。
    Aside,
    /// `<use>` が写すもの。写したものは、`<use>` の内側にあるものとして読まれる。
    Copy,
    Refer(Way),
}

pub(super) struct Arrow {
    pub from: Element,
    pub to: Element,
    pub kind: Kind,
}

/// 1 つの要素の、参照の先の描かれ方を決めるもの。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Shape {
    /// 受け継いだ色や印を使う。
    pub is_painted: bool,
    /// 印を置く角の数の上限。
    pub corners: u32,
    pub inherits: bool,
    pub borrows: bool,
    pub is_copy: bool,
}

#[derive(Default)]
pub(super) struct Graph {
    pub shapes: Vec<Shape>,
    pub arrows: Vec<Arrow>,
}

/// ある要素とその下にある、上から受け継ぐ要素。
#[derive(Clone, Copy, Default)]
struct Heirs {
    painted: u64,
    corners: u64,
    named: u64,
    /// いちばん深いものまでの段の数。
    height: usize,
}

/// 色を借りる要素が描かれる回数と、いちばん深いものまでの段の数。
#[derive(Clone, Copy, Default)]
struct Borrowers {
    count: u64,
    height: usize,
}

impl Borrowers {
    fn add(&mut self, below: Self, (each, height): (u64, usize)) {
        if below.count > 0 {
            self.count = self.count.saturating_add(below.count.saturating_mul(each));
            self.height = self.height.max(below.height + height + 1);
        }
    }
}

/// ある要素の下にあって、上から来る値を使うもの。
#[derive(Clone, Copy, Default)]
struct Below {
    heirs: Heirs,
    /// この要素の色を借りるもの。
    lent: Borrowers,
    /// この要素より上の色を借りるかもしれないもの。
    borrowers: Borrowers,
}

/// 要素ごとの矢印の並び。
struct Outgoing {
    starts: Vec<usize>,
    order: Vec<u32>,
}

impl Graph {
    /// 描く側が再帰する深さ。輪があるか、深すぎるか、描くものが多すぎれば `None`。
    pub fn levels(&self) -> Option<usize> {
        let outgoing = self.outgoing();
        let order = self.order(&outgoing)?;
        let mut below = vec![Below::default(); order.len()];
        for &at in order.iter().rev() {
            below[at] = self.below(at, &outgoing, &below);
        }

        let mut places = vec![(1usize, None::<u64>); order.len()];
        let (mut deepest, mut drawn) = (0, 0u64);
        for &at in &order {
            let (level, times) = places[at];
            // どこからも指されないもの
            let times = times.unwrap_or(1);
            deepest = deepest.max(level);
            drawn = drawn.saturating_add(times);
            if deepest > MAX_DRAWING_LEVELS || drawn > MAX_DRAWING_ELEMENTS as u64 {
                return None;
            }
            for arrow in self.from(at, &outgoing) {
                let (each, height) = self.weight(at, arrow.kind, &below[at]);
                let to = &mut places[arrow.to as usize];
                to.0 = to.0.max(level + height + 1);
                to.1 = Some(to.1.unwrap_or(0).saturating_add(times.saturating_mul(each)));
            }
        }
        Some(deepest)
    }

    fn outgoing(&self) -> Outgoing {
        let mut starts = vec![0; self.shapes.len() + 1];
        self.arrows.iter().for_each(|arrow| starts[arrow.from as usize + 1] += 1);
        for i in 1..starts.len() {
            starts[i] += starts[i - 1];
        }
        let (mut next, mut order) = (starts.clone(), vec![0; self.arrows.len()]);
        for (i, arrow) in self.arrows.iter().enumerate() {
            let at = &mut next[arrow.from as usize];
            order[*at] = i as u32;
            *at += 1;
        }
        Outgoing { starts, order }
    }

    fn from<'a>(&'a self, at: usize, outgoing: &'a Outgoing) -> impl Iterator<Item = &'a Arrow> {
        let own = &outgoing.order[outgoing.starts[at]..outgoing.starts[at + 1]];
        own.iter().map(|i| &self.arrows[*i as usize])
    }

    /// 指すものが、指されるものより先に来る並び。輪があると、並べ終わらない。
    fn order(&self, outgoing: &Outgoing) -> Option<Vec<usize>> {
        let mut waits = vec![0u32; self.shapes.len()];
        self.arrows.iter().for_each(|arrow| waits[arrow.to as usize] += 1);
        let mut order: Vec<usize> = (0..waits.len()).filter(|at| waits[*at] == 0).collect();
        let mut seen = 0;
        while let Some(&at) = order.get(seen) {
            seen += 1;
            for arrow in self.from(at, outgoing) {
                let left = &mut waits[arrow.to as usize];
                *left -= 1;
                if *left == 0 {
                    order.push(arrow.to as usize);
                }
            }
        }
        (order.len() == waits.len()).then_some(order)
    }

    fn below(&self, at: usize, outgoing: &Outgoing, below: &[Below]) -> Below {
        let shape = self.shapes[at];
        // `<use>` そのものは描かれず、写したものへ渡すだけ
        let painted = u64::from(shape.is_painted && !shape.is_copy);
        let corners = painted * u64::from(shape.corners.max(1));
        let mut heirs = Heirs { painted, corners, named: u64::from(shape.inherits), height: 0 };
        for arrow in self.from(at, outgoing).filter(|arrow| matches!(arrow.kind, Kind::Child | Kind::Copy)) {
            let Heirs { painted, corners, named, height } = below[arrow.to as usize].heirs;
            if painted + named > 0 {
                heirs.painted = heirs.painted.saturating_add(painted);
                heirs.corners = heirs.corners.saturating_add(corners);
                heirs.named = heirs.named.saturating_add(named);
                heirs.height = heirs.height.max(height + 1);
            }
        }

        let own = match shape.is_copy {
            true => Borrowers { count: heirs.painted, height: heirs.height },
            false => Borrowers { count: painted, height: 0 },
        };
        let borrowers = if shape.borrows { own } else { Borrowers::default() };
        let mut all = Below { heirs, lent: borrowers, borrowers };
        // 自分の塗りは、色を貸す前に読まれる
        let is_paint = |arrow: &&Arrow| arrow.kind == Kind::Refer(Way::Paint);
        for arrow in self.from(at, outgoing).filter(|arrow| !is_paint(arrow) && arrow.kind != Kind::Aside) {
            all.lent.add(below[arrow.to as usize].borrowers, self.weight(at, arrow.kind, &all));
        }
        all.borrowers = all.lent;
        for arrow in self.from(at, outgoing).filter(is_paint) {
            all.borrowers.add(below[arrow.to as usize].borrowers, self.weight(at, arrow.kind, &all));
        }
        all
    }

    /// 矢印の先が描かれる回数と、間に挟まる段の数。写しに書かれた参照は、写したものが使う。
    fn weight(&self, at: usize, kind: Kind, below: &Below) -> (u64, usize) {
        let Kind::Refer(way) = kind else { return (u64::from(kind != Kind::Aside), 0) };
        let shape = self.shapes[at];
        let heirs = match shape.is_copy {
            true => below.heirs,
            false => Heirs { painted: 1, corners: u64::from(shape.corners), named: 1, height: 0 },
        };
        let (lent, each) = match way {
            Way::Own => (Borrowers::default(), heirs.named),
            Way::End => (Borrowers::default(), heirs.painted),
            Way::Corner => (Borrowers::default(), heirs.corners),
            Way::Paint => (below.lent, heirs.painted),
            Way::Unknown => (below.lent, heirs.corners),
        };
        (each.max(1).saturating_add(lent.count), heirs.height.max(lent.height))
    }
}
