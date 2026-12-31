//! 画面の上端と、全体の中の位置。

use super::{Rows, VisualRow};
use crate::model::marks::blocks::{Part, RowKey};
use crate::model::view::Anchor;

impl Rows<'_> {
    /// `row` を上端に置く。
    pub fn anchor(&self, row: &VisualRow) -> Anchor {
        let line = self.line(row.line());
        let (at, part) = match row.key.part {
            Part::Text(start) => {
                let at = line.to_text(start);
                (at, Part::Text(start - line.before(at)))
            }
            part => (line.start, part),
        };
        Anchor { at, part, hidden: 0. }
    }

    /// 上端にある段。本文や差し込みが変わっていれば、いちばん近い段。
    pub fn top(&self, top: &Anchor) -> VisualRow {
        let number = self.text.line_of(top.at);
        let line = self.line(number);
        let part = match top.part {
            Part::Text(within) => Part::Text(line.before(top.at) + within.min(line.inserted(top.at))),
            part => part,
        };
        self.row(RowKey { line: number, part })
    }

    /// `a` が `b` より下にある。
    pub fn is_below(&self, a: &Anchor, b: &Anchor) -> bool {
        (self.top(a).key, a.hidden) > (self.top(b).key, b.hidden)
    }

    /// 上端を段の数だけ動かす。先頭と、最後の段より先へは行かない。
    pub fn step(&self, top: &Anchor, delta: f64) -> Anchor {
        let to = top.hidden + delta;
        let n = to.floor();
        let (row, moved) = self.walk(&self.top(top), n as i64);
        let hidden = if moved == n as i64 { to - n } else { 0. };
        Anchor { hidden, ..self.anchor(&row) }
    }

    /// 最後の段の下に `space` 段分の空きを残して末尾を出す上端。1 画面に収まるなら先頭。
    pub fn bottom(&self, space: f64) -> Anchor {
        let rows = f64::from(self.screen.rows);
        if self.above_last(rows as usize).is_none() {
            return self.anchor(&self.first());
        }
        let up = (rows - 1. - space).max(0.);
        let row = self.above_last(up.ceil() as usize).unwrap_or_else(|| self.last());
        Anchor { hidden: up.ceil() - up, ..self.anchor(&row) }
    }

    /// 全体の大きさ。`position` の上限。
    pub fn len(&self) -> f64 {
        (self.text.line_count() + self.blocks.len()) as f64
    }

    /// 全体のどこか。行を 1、足した段も 1 と数え、行の中は割合で足す。折り返した段を数えないので、
    /// どこでも同じ手間で求まる。
    pub fn position(&self, top: &Anchor) -> f64 {
        let row = self.top(top);
        let within = match row.key.part {
            // 表の行では、段の始まりが本文の順に並ばない
            Part::Text(_) if let Some((turn, count)) = row.turn => (turn as f64 + top.hidden) / count as f64,
            Part::Text(start) => (start as f64 + top.hidden * row.weight()) / (row.len + 1) as f64,
            _ => top.hidden,
        };
        self.blocks.index(row.key) as f64 + within
    }

    /// `position` の逆。
    pub fn at_position(&self, position: f64) -> Anchor {
        let position = position.clamp(0., self.len());
        let index = (position as usize).min(self.len() as usize - 1);
        let within = (position - index as f64).min(1.);
        let key = self.blocks.key(index);
        let whole = |hidden: f64| if hidden < 1. { hidden } else { 0. };
        if !matches!(key.part, Part::Text(_)) {
            return Anchor { hidden: whole(within), ..self.anchor(&self.row(key)) };
        }
        let line = self.line(key.line);
        if let Some(folds) = self.folds(key.line, &line) {
            let count = folds.iter().map(|f| f.starts.len()).max().unwrap_or(1);
            let within = within * count as f64;
            let row = self.table_row(key.line, &folds, within as usize, line.len());
            return Anchor { hidden: whole(within.fract()), ..self.anchor(&row) };
        }
        let within = within * (line.len() + 1) as f64;
        let row = self.text_row(key.line, line.floor(within as usize));
        let hidden = ((within - row.range.start as f64) / row.weight()).clamp(0., 1.);
        Anchor { hidden: whole(hidden), ..self.anchor(&row) }
    }
}
