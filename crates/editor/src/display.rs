//! 本文の位置と画面の段の対応。今は 1 行が 1 段。折り返しを入れるときは、ここだけを変える。

use std::ops::Range;

use constants::display::{HORIZONTAL_SCROLL_MARGIN, MAX_ROW_BYTES, OVERSCROLL};
use text::Text;

use crate::host::TextMeasure;
use crate::view::{Anchor, Goal, View};

/// 1 段に載せる範囲。長い行は `cursor` のある付近だけにする。
pub(crate) fn row_range(text: &Text, line: usize, cursor: Option<usize>) -> Range<usize> {
    let range = text.line_range(line);
    if range.len() <= MAX_ROW_BYTES {
        return range;
    }
    // 始まりを半分の単位でそろえ、カーソルが 1 文字動くたびに段の中身が変わらないようにする
    let step = MAX_ROW_BYTES / 2;
    let col = cursor.filter(|c| range.contains(c) || *c == range.end).map_or(0, |c| c - range.start);
    let start = text.floor(range.start + (col / step).saturating_sub(1) * step);
    start..text.floor((start + MAX_ROW_BYTES).min(range.end))
}

/// カーソルの横の位置 (段の左端から)。
pub(crate) fn cursor_x(text: &Text, cursor: usize, measure: &dyn TextMeasure) -> f32 {
    let row = row_range(text, text.line_of(cursor), Some(cursor));
    measure.x_at(&text.slice(row.clone()), cursor - row.start)
}

/// 縦に動く。横の位置は、続けて動く間は最初の位置を保つ。動けた段の数を返す。
pub(crate) fn move_rows(text: &Text, view: &mut View, rows: i64, measure: &dyn TextMeasure) -> usize {
    let line = text.line_of(view.cursor);
    let target = line.saturating_add_signed(rows as isize).min(text.line_count() - 1);
    if target == line {
        return 0;
    }
    let x = match view.goal {
        Some(goal) if goal.cursor == view.cursor => goal.x,
        _ => cursor_x(text, view.cursor, measure),
    };
    let row = row_range(text, target, None);
    view.cursor = text.floor(row.start + measure.byte_at(&text.slice(row.clone()), x));
    view.goal = Some(Goal { x, cursor: view.cursor });
    line.abs_diff(target)
}

/// 画面の上端 (行の番号 + 隠れている割合)。
pub(crate) fn top(text: &Text, view: &View) -> f64 {
    text.line_of(view.top.at) as f64 + view.top.hidden
}

/// いちばん下まで送ったときの上端。1 画面に収まるなら動かない。
pub(crate) fn max_top(text: &Text, rows: f32) -> f64 {
    let (lines, rows) = (text.line_count() as f64, f64::from(rows));
    if lines <= rows { 0. } else { lines - rows * (1. - OVERSCROLL) }
}

pub(crate) fn set_top(text: &Text, view: &mut View, top: f64, rows: f32) {
    let top = top.clamp(0., max_top(text, rows));
    view.top = Anchor { at: text.line_start(top as usize), hidden: top.fract() };
}

/// カーソルが見えるようにスクロールする。少し外れたら必要なだけ、1 画面より遠ければ中央に。
pub(crate) fn reveal_cursor(text: &Text, view: &mut View, rows: f32, width: f32, measure: &dyn TextMeasure) {
    let line = text.line_of(view.cursor) as f64;
    let from = top(text, view);
    let room = (f64::from(rows) - 1.).max(0.);
    let nearest = from.clamp((line - room).max(0.), line);
    let far = (nearest - from).abs() > f64::from(rows);
    if far {
        set_top(text, view, line - (room / 2.).floor(), rows);
    } else if nearest != from {
        view.top = Anchor { at: text.line_start(nearest as usize), hidden: nearest.fract() };
    }
    let x = cursor_x(text, view.cursor, measure);
    let margin = width * HORIZONTAL_SCROLL_MARGIN;
    let limit = (width - margin / 2.).max(1.);
    if x < limit {
        view.scroll_x = 0.;
    } else if x < view.scroll_x + margin / 2. || x > view.scroll_x + limit {
        view.scroll_x = x - (width - margin);
    }
}
