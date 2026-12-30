//! 開いている要素。どこまで深くても、開いているかはすぐに分かる。

use std::borrow::Cow;
use std::collections::HashMap;

use crate::element::Role;

pub struct Element<'a> {
    /// `Role::key` の名前。
    pub key: Cow<'a, str>,
    pub role: Role,
    /// 自分か、囲むものが、見せないもの。
    pub is_hidden: bool,
    /// 開いたときに `Reader::levels` に足した数。
    pub levels: usize,
    /// 範囲ごとの、いちばん近い壁の位置。自分も含む。
    walls: [usize; Reach::COUNT],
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
}

impl Reach {
    const ALL: [Self; 6] =
        [Self::Block, Self::Paragraph, Self::Item, Self::NextItem, Self::Table, Self::Inline];
    const COUNT: usize = Self::ALL.len();

    fn is_wall(self, name: &str, role: Role) -> bool {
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
        }
    }
}

#[derive(Default)]
pub struct Stack<'a> {
    elements: Vec<Element<'a>>,
    /// 名前ごとの、開いている位置。
    places: HashMap<Cow<'a, str>, Vec<usize>>,
}

impl<'a> Stack<'a> {
    pub fn len(&self) -> usize {
        self.elements.len()
    }

    pub fn is_hidden(&self) -> bool {
        self.elements.last().is_some_and(|e| e.is_hidden)
    }

    pub fn top_is(&self, keys: &[&str]) -> bool {
        self.elements.last().is_some_and(|e| keys.contains(&&*e.key))
    }

    pub fn push(&mut self, name: Cow<'a, str>, role: Role, is_hidden: bool, levels: usize) {
        let at = self.elements.len();
        let mut walls = self.elements.last().map_or([0; Reach::COUNT], |e| e.walls);
        for (wall, reach) in walls.iter_mut().zip(Reach::ALL) {
            if reach.is_wall(&name, role) {
                *wall = at;
            }
        }
        let key = role.key(name);
        match self.places.get_mut(&key) {
            Some(places) => places.push(at),
            None => _ = self.places.insert(key.clone(), vec![at]),
        }
        self.elements.push(Element { key, role, is_hidden, levels, walls });
    }

    pub fn pop(&mut self) -> Option<Element<'a>> {
        let element = self.elements.pop()?;
        self.places.get_mut(&element.key).and_then(Vec::pop);
        Some(element)
    }

    /// `reach` の中で開いている、いちばん内側の `key` の位置。
    pub fn find(&self, key: &str, reach: Reach) -> Option<usize> {
        let at = *self.places.get(key)?.last()?;
        (at >= self.elements.last()?.walls[reach as usize]).then_some(at)
    }
}
