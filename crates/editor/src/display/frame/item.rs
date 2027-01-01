//! 一覧の項目としての段。描く側が、文字を読み解かずに飾れるようにする。

use std::ops::Range;

use crate::display::frame::Row;
use crate::model::listing::{INDENT, Item, LEAF, Role};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowItem {
    pub role: Role,
    /// `Row::tail` は件数。
    pub is_count: bool,
}

impl RowItem {
    pub(super) fn of(item: &Item) -> Self {
        Self { role: item.role(), is_count: item.has_count() }
    }
}

impl Row {
    /// 上の段それぞれの、開け閉めの印のある所。段の文字の中の位置。
    pub fn marks_above(&self) -> impl Iterator<Item = usize> + use<> {
        (0..self.depth).map(|depth| depth * INDENT.len())
    }

    /// 開け閉めの印の代わりに空けてある所。下に行を持てる項目では、印がある。
    pub fn blank(&self) -> Range<usize> {
        let start = self.depth * INDENT.len();
        start..start + LEAF.len()
    }
}
