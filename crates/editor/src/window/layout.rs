//! 画面分割の木。中身を知らず、形だけを扱う。更新はどれも新しい木を返す。

use constants::display::{MAX_WINDOW_WEIGHT, MIN_WINDOW_WEIGHT};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// 左右に並べる。
    Row,
    /// 上下に並べる。
    Column,
}

impl Axis {
    fn other(self) -> Self {
        if self == Self::Row { Self::Column } else { Self::Row }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Window(WindowId),
    Split(Axis, Vec<Layout>),
}

/// 兄弟の中での大きさの比。0 や、足すと溢れる値があると、大きさが数でなくなるので、この型の外では作れない。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weight(f32);

impl Default for Weight {
    fn default() -> Self {
        Self(1.)
    }
}

impl Weight {
    /// 正の数でなければ、標準の大きさ。
    pub fn new(value: f32) -> Self {
        if value.is_finite() && value > 0. {
            Self(value.clamp(MIN_WINDOW_WEIGHT, MAX_WINDOW_WEIGHT))
        } else {
            Self::default()
        }
    }

    pub fn get(self) -> f32 {
        self.0
    }
}

/// 木の節。
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub weight: Weight,
    pub content: Content,
}

/// 全体の並べ替え。`swap` は縦横の入れ替え、`reverse` は並びを逆にする向き。
#[derive(Clone, Copy)]
pub(crate) struct Rearrange {
    pub swap: bool,
    pub reverse: Option<Axis>,
}

impl Layout {
    pub fn window(id: WindowId) -> Self {
        Self { weight: Weight::default(), content: Content::Window(id) }
    }

    /// 左上から順のペイン。`C-x o` の巡る順。
    pub fn windows(&self) -> Vec<WindowId> {
        match &self.content {
            Content::Window(id) => vec![*id],
            Content::Split(_, children) => children.iter().flat_map(Self::windows).collect(),
        }
    }

    fn contains(&self, id: WindowId) -> bool {
        self.windows().contains(&id)
    }

    /// `id` を 2 つに分け、新しいペインを後ろ (右か下) に置く。
    pub fn split(&self, id: WindowId, axis: Axis, new: WindowId) -> Self {
        match &self.content {
            Content::Window(w) if *w == id => Self {
                weight: self.weight,
                content: Content::Split(axis, vec![Self::window(id), Self::window(new)]),
            },
            Content::Window(_) => self.clone(),
            Content::Split(a, children) => {
                self.with(Content::Split(*a, children.iter().map(|c| c.split(id, axis, new)).collect()))
            }
        }
    }

    /// ペインの名前を付け替える。
    pub(crate) fn renamed(&self, name: &impl Fn(WindowId) -> WindowId) -> Self {
        self.with(match &self.content {
            Content::Window(id) => Content::Window(name(*id)),
            Content::Split(axis, children) => {
                Content::Split(*axis, children.iter().map(|c| c.renamed(name)).collect())
            }
        })
    }

    fn with(&self, content: Content) -> Self {
        Self { weight: self.weight, content }
    }

    /// 全体の、`axis` の向きの終わりに足す。前からあるものどうしの大きさの比は変えない。
    pub(crate) fn append(self, axis: Axis, new: Self) -> Self {
        let mut children = match self.content {
            Content::Split(a, children) if a == axis => children,
            content => vec![Self { content, ..self }],
        };
        children.push(new);
        Self { weight: Weight::default(), content: Content::Split(axis, children) }
    }

    /// `id` を取り除く。1 つだけ残った分割は畳む。全部無くなれば `None`。
    pub fn remove(&self, id: WindowId) -> Option<Self> {
        match &self.content {
            Content::Window(w) => (*w != id).then(|| self.clone()),
            Content::Split(axis, children) => {
                let mut rest: Vec<_> = children.iter().filter_map(|c| c.remove(id)).collect();
                match rest.len() {
                    0 => None,
                    1 => rest.pop().map(|only| Self { weight: self.weight, ..only }),
                    _ => Some(self.with(Content::Split(*axis, rest))),
                }
            }
        }
    }

    /// `id` を含むいちばん内側の `axis` の分割で、隣と境目を動かす。動かせなければ `None`。
    pub fn resize(&self, id: WindowId, axis: Axis, delta: f32) -> Option<Self> {
        let Content::Split(a, children) = &self.content else { return None };
        let at = children.iter().position(|c| c.contains(id))?;
        let mut children = children.clone();
        if let Some(inner) = children[at].resize(id, axis, delta) {
            children[at] = inner;
        } else {
            let neighbor = if at + 1 < children.len() { at + 1 } else { at.checked_sub(1)? };
            if *a != axis {
                return None;
            }
            let (own, next) = (children[at].weight.get(), children[neighbor].weight.get());
            let delta = delta.clamp(MIN_WINDOW_WEIGHT - own, next - MIN_WINDOW_WEIGHT);
            if delta.abs() < 1e-3 {
                return None;
            }
            children[at].weight = Weight::new(own + delta);
            children[neighbor].weight = Weight::new(next - delta);
        }
        Some(self.with(Content::Split(*a, children)))
    }

    /// 境目。道は、ここから分割をたどる番号で、最後が境目の手前の子。
    pub(crate) fn borders(&self, area: Rect) -> Vec<(Vec<usize>, Axis, Rect)> {
        let Content::Split(axis, children) = &self.content else { return Vec::new() };
        let areas = Self::shares(*axis, children, area);
        let mut all = Vec::new();
        for (n, (child, area)) in children.iter().zip(&areas).enumerate() {
            if let Some(next) = areas.get(n + 1) {
                let line = match axis {
                    Axis::Row => Rect { width: 0., ..*next },
                    Axis::Column => Rect { height: 0., ..*next },
                };
                all.push((vec![n], *axis, line));
            }
            let inner = child.borders(*area).into_iter();
            all.extend(inner.map(|(path, axis, line)| ([&[n], &path[..]].concat(), axis, line)));
        }
        all
    }

    /// 境目を `at` へ動かす。`None` なら、両側を同じ大きさにする。
    pub(crate) fn with_border(&self, path: &[usize], area: Rect, at: Option<f32>) -> Self {
        let (Content::Split(axis, children), Some((&n, inner))) = (&self.content, path.split_first()) else {
            return self.clone();
        };
        let mut children = children.clone();
        let areas = Self::shares(*axis, &children, area);
        if n + 1 >= children.len() && inner.is_empty() || n >= children.len() {
            return self.clone();
        }
        if !inner.is_empty() {
            children[n] = children[n].with_border(inner, areas[n], at);
            return self.with(Content::Split(*axis, children));
        }
        let both = children[n].weight.get() + children[n + 1].weight.get();
        let (start, extent) = match axis {
            Axis::Row => (areas[n].x, areas[n].width + areas[n + 1].width),
            Axis::Column => (areas[n].y, areas[n].height + areas[n + 1].height),
        };
        let before = at.map_or(both / 2., |at| (at - start) / extent.max(1.) * both);
        let before = before.clamp(MIN_WINDOW_WEIGHT, both - MIN_WINDOW_WEIGHT);
        (children[n].weight, children[n + 1].weight) = (Weight::new(before), Weight::new(both - before));
        self.with(Content::Split(*axis, children))
    }

    /// 子それぞれの範囲。
    fn shares(axis: Axis, children: &[Self], area: Rect) -> Vec<Rect> {
        let total: f32 = children.iter().map(|c| c.weight.get()).sum();
        let mut before = 0.;
        let share = |child: &Self| {
            let (from, size) = (before / total, child.weight.get() / total);
            before += child.weight.get();
            match axis {
                Axis::Row => Rect { x: area.x + area.width * from, width: area.width * size, ..area },
                Axis::Column => Rect { y: area.y + area.height * from, height: area.height * size, ..area },
            }
        };
        children.iter().map(share).collect()
    }

    /// 重みをすべて 1 に戻す。
    pub fn balanced(&self) -> Self {
        let content = match &self.content {
            Content::Window(id) => Content::Window(*id),
            Content::Split(axis, children) => {
                Content::Split(*axis, children.iter().map(Self::balanced).collect())
            }
        };
        Self { weight: Weight::default(), content }
    }

    pub(crate) fn rearranged(&self, rule: Rearrange) -> Self {
        let Content::Split(axis, children) = &self.content else { return self.clone() };
        let mut children: Vec<_> = children.iter().map(|c| c.rearranged(rule)).collect();
        if rule.reverse == Some(*axis) {
            children.reverse();
        }
        self.with(Content::Split(if rule.swap { axis.other() } else { *axis }, children))
    }

    pub fn rects(&self, area: Rect) -> Vec<(WindowId, Rect)> {
        match &self.content {
            Content::Window(id) => vec![(*id, area)],
            Content::Split(axis, children) => {
                let areas = Self::shares(*axis, children, area);
                children.iter().zip(areas).flat_map(|(child, area)| child.rects(area)).collect()
            }
        }
    }

    /// 重みを除いた形が同じか。
    pub fn same_shape(&self, other: &Self) -> bool {
        self.balanced() == other.balanced()
    }
}
