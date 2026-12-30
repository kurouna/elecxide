//! 画面分割の木。中身を知らず、形だけを扱う。更新はどれも新しい木を返す。

use constants::display::MIN_WINDOW_WEIGHT;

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

/// 木の節。`weight` は兄弟の中での大きさの比。
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub weight: f32,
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
        Self { weight: 1., content: Content::Window(id) }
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

    fn with(&self, content: Content) -> Self {
        Self { weight: self.weight, content }
    }

    /// `axis` の向きの終わりに 1 つ足し、どれも同じ大きさにする。
    pub(crate) fn append(self, axis: Axis, new: WindowId) -> Self {
        let mut children = match self.content {
            Content::Split(a, children) if a == axis => children,
            content => vec![Self { weight: 1., content }],
        };
        children.push(Self::window(new));
        children.iter_mut().for_each(|c| c.weight = 1.);
        Self { weight: self.weight, content: Content::Split(axis, children) }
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
            let room = |w: f32| (w - MIN_WINDOW_WEIGHT).max(0.);
            let delta = delta.clamp(-room(children[at].weight), room(children[neighbor].weight));
            if delta.abs() < 1e-3 {
                return None;
            }
            children[at].weight += delta;
            children[neighbor].weight -= delta;
        }
        Some(self.with(Content::Split(*a, children)))
    }

    /// 重みをすべて 1 に戻す。
    pub fn balanced(&self) -> Self {
        let content = match &self.content {
            Content::Window(id) => Content::Window(*id),
            Content::Split(axis, children) => {
                Content::Split(*axis, children.iter().map(Self::balanced).collect())
            }
        };
        Self { weight: 1., content }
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
                let total: f32 = children.iter().map(|c| c.weight).sum();
                let mut before = 0.;
                let mut out = Vec::new();
                for child in children {
                    let (from, share) = (before / total, child.weight / total);
                    before += child.weight;
                    out.extend(child.rects(match axis {
                        Axis::Row => {
                            Rect { x: area.x + area.width * from, width: area.width * share, ..area }
                        }
                        Axis::Column => {
                            Rect { y: area.y + area.height * from, height: area.height * share, ..area }
                        }
                    }));
                }
                out
            }
        }
    }

    /// 重みを除いた形が同じか。
    pub fn same_shape(&self, other: &Self) -> bool {
        self.balanced() == other.balanced()
    }
}
