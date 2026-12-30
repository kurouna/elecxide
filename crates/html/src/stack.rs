//! 開いている要素。どこまで深くても、開いているかはすぐに分かる。

use std::borrow::Cow;
use std::collections::HashMap;

use crate::element::Role;
use crate::space::Space;
use crate::words::Look;

pub struct Element<'a> {
    /// `Role::key` の名前。
    key: Cow<'a, str>,
    pub role: Role,
    /// 要素の中。
    space: Space,
    /// 自分か、囲むものが、見せないもの。
    pub is_hidden: bool,
    pub held: Held,
    /// 範囲ごとの、いちばん近い壁の位置。自分も含む。
    walls: [usize; Reach::COUNT],
}

/// 開いたときに変えたもの。閉じるときに戻す。要素と一緒に持つので、どちらかだけが残ることは無い。
#[derive(Default)]
#[must_use]
pub struct Held {
    /// `Tree` に足した段の数。
    pub levels: usize,
    /// 外の飾り。
    pub look: Option<Box<Look>>,
    /// 書かれたとおりに見せるものを始めた。
    pub is_code: bool,
}

/// 閉じる相手を探す範囲。壁になる要素より外は探さない。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// 表の欄などの中。
    Block,
    /// 段落の終わり。ボタンの中も。
    Paragraph,
    /// 項目の終わり。同じ並びの中。
    Item,
    /// 次の項目の始まり。段落と `div` のほかは越えない。
    NextItem,
    /// 表の部品。同じ表の中。
    Table,
    /// ほかの要素。どのかたまりも越えない。
    Inline,
    /// 図か数式の要素。同じ図か数式の中。
    Foreign,
    /// いちばん内側の図。中に開いたままの HTML があっても越える。
    Drawing,
}

impl Reach {
    const ALL: [Self; 8] = [
        Self::Block,
        Self::Paragraph,
        Self::Item,
        Self::NextItem,
        Self::Table,
        Self::Inline,
        Self::Foreign,
        Self::Drawing,
    ];
    const COUNT: usize = Self::ALL.len();

    /// 図か数式の要素を探す。
    fn is_foreign(self) -> bool {
        matches!(self, Self::Foreign | Self::Drawing)
    }

    fn is_wall(self, name: &str, role: Role, space: Space) -> bool {
        match (self, space) {
            (Self::Drawing, _) => return false,
            (Self::Foreign, _) => return space == Space::Html,
            (Self::Table, Space::Joint) | (_, Space::Drawing | Space::Formula) => return false,
            (_, Space::Joint) => return true,
            (_, Space::Html) => {}
        }
        let is_table = matches!(role, Role::Table) || name == "template";
        let is_part = matches!(role, Role::Cell { .. } | Role::Caption);
        let is_apart = is_table || is_part || matches!(name, "object" | "marquee" | "applet");
        let is_solid = is_apart || role.is_block() || matches!(role, Role::Hidden) || name == "button";
        match self {
            Self::Block => is_apart,
            Self::Paragraph => is_apart || name == "button",
            Self::Item => is_apart || matches!(role, Role::List { .. }),
            Self::NextItem => is_solid && !matches!(name, "p" | "div" | "address"),
            Self::Table => is_table,
            Self::Inline => is_solid,
            Self::Foreign | Self::Drawing => false,
        }
    }
}

#[derive(Default)]
pub struct Stack<'a> {
    elements: Vec<Element<'a>>,
    /// 名前ごとの、開いている位置。HTML のものと、図と数式のもの。
    places: [HashMap<Cow<'a, str>, Vec<usize>>; 2],
}

impl<'a> Stack<'a> {
    pub fn len(&self) -> usize {
        self.elements.len()
    }

    pub fn is_hidden(&self) -> bool {
        self.elements.last().is_some_and(|e| e.is_hidden)
    }

    /// いちばん内側の要素の中。
    pub fn space(&self) -> Space {
        self.elements.last().map_or(Space::Html, |e| e.space)
    }

    /// 図と数式の要素は数えない。
    pub fn top_is(&self, keys: &[&str]) -> bool {
        self.elements.last().is_some_and(|e| e.space == Space::Html && keys.contains(&&*e.key))
    }

    /// 見せない要素を開く。
    pub fn hide(&mut self, name: Cow<'a, str>, role: Role, space: Space) {
        self.add(name, role, space, true, Held::default());
    }

    pub fn push(&mut self, name: Cow<'a, str>, role: Role, space: Space, held: Held) {
        self.add(name, role, space, false, held);
    }

    fn add(&mut self, name: Cow<'a, str>, role: Role, space: Space, is_hidden: bool, held: Held) {
        let at = self.elements.len();
        let mut walls = self.elements.last().map_or([0; Reach::COUNT], |e| e.walls);
        for (wall, reach) in walls.iter_mut().zip(Reach::ALL) {
            if reach.is_wall(&name, role, space) {
                *wall = at;
            }
        }
        let key = role.key(name);
        let places = &mut self.places[usize::from(space != Space::Html)];
        match places.get_mut(&key) {
            Some(places) => places.push(at),
            None => _ = places.insert(key.clone(), vec![at]),
        }
        self.elements.push(Element { key, role, space, is_hidden, held, walls });
    }

    pub fn pop(&mut self) -> Option<Element<'a>> {
        let element = self.elements.pop()?;
        self.places[usize::from(element.space != Space::Html)].get_mut(&element.key).and_then(Vec::pop);
        Some(element)
    }

    /// `reach` の中で開いている、いちばん内側の `key` の位置。
    pub fn find(&self, key: &str, reach: Reach) -> Option<usize> {
        let at = *self.places[usize::from(reach.is_foreign())].get(key)?.last()?;
        (at >= self.elements.last()?.walls[reach as usize]).then_some(at)
    }
}
