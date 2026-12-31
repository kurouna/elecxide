//! ビューが足した段。本文に付いて動く。

use std::cell::RefCell;
use std::rc::Rc;

use text::Change;

use crate::model::buffer::Buffer;
use crate::model::marks::Marker;
use crate::model::marks::blocks::{BlockRow, Blocks, Side};

#[derive(Clone, Debug)]
struct AddedBlock {
    /// 足した機能の名前。
    owner: &'static str,
    line: Marker,
    side: Side,
    rows: Rc<[BlockRow]>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Added {
    blocks: Vec<AddedBlock>,
    /// 行の番号に直したものと、その版。行の番号が変わるまで使い回すので、段がいくら多くても描画は遅くならない。
    placed: RefCell<Option<(u64, Rc<Blocks>)>>,
}

impl Added {
    /// `owner` が前に足したものと入れ替える。ほかの機能のものには触らない。
    pub fn replace(
        &mut self,
        owner: &'static str,
        blocks: impl IntoIterator<Item = (Marker, Side, Rc<[BlockRow]>)>,
    ) {
        self.blocks.retain(|b| b.owner != owner);
        self.blocks.extend(blocks.into_iter().map(|(line, side, rows)| AddedBlock {
            owner,
            line,
            side,
            rows,
        }));
        self.placed.take();
    }

    /// 今の行の番号に直した段。
    pub fn placed(&self, buffer: &Buffer) -> Rc<Blocks> {
        let seq = buffer.log().seq();
        let mut placed = self.placed.borrow_mut();
        if let Some((seen, blocks)) = placed.as_mut()
            && (*seen == seq || keeps_lines(buffer, *seen))
        {
            *seen = seq;
            return blocks.clone();
        }
        let line = |b: &AddedBlock| buffer.text().line_of(b.line.at());
        let blocks = self.blocks.iter().map(|b| (line(b), b.side, b.rows.clone()));
        let blocks = Rc::new(Blocks::new(blocks));
        *placed = Some((seq, blocks.clone()));
        blocks
    }
}

/// `since` より後の編集が、どれも 1 行の中で済んでいるか。
fn keeps_lines(buffer: &Buffer, since: u64) -> bool {
    let in_line = |c: &Change| c.start_at.line == c.old_end_at.line && c.start_at.line == c.new_end_at.line;
    buffer.log().since(since).is_some_and(|mut patches| patches.all(|p| p.changes().all(in_line)))
}
