//! 画面の上端とカーソルの動かし方。

use constants::display::{HORIZONTAL_SCROLL_MARGIN, OVERSCROLL};

use super::rows::Rows;
use crate::model::view::{Anchor, Goal, View};

/// カーソルの横の位置 (段の左端から)。
fn cursor_x(rows: &Rows<'_>, cursor: usize) -> f32 {
    let row = rows.shown(&rows.row_at(cursor), Some(cursor));
    rows.measure.x_at(&rows.text.slice(row.clone()), cursor - row.start)
}

/// 縦に動く。横の位置は、続けて動く間は最初の位置を保つ。動けた段の数を返す。
pub(crate) fn move_rows(rows: &Rows<'_>, view: &mut View, n: i64) -> usize {
    let from = rows.row_at(view.cursor);
    let (to, moved) = rows.walk(&from, n);
    if moved == 0 {
        return 0;
    }
    let x = match view.goal {
        Some(goal) if goal.cursor == view.cursor => goal.x,
        _ => cursor_x(rows, view.cursor),
    };
    view.cursor = rows.byte_at(&to, None, x);
    view.goal = Some(Goal { x, cursor: view.cursor });
    moved.unsigned_abs() as usize
}

/// 上端を、末尾を出しきる所までに抑える。
pub(crate) fn clamp(rows: &Rows<'_>, top: Anchor) -> Anchor {
    let end = clamp_end(rows);
    if (top.at, top.hidden) > (end.at, end.hidden) { end } else { top }
}

/// 画面に収まる量と、進み具合 (0〜1)。1 画面に収まるなら `None`。
pub(crate) fn scroll_state(rows: &Rows<'_>, view: &View) -> Option<(f64, f64)> {
    let end = rows.position(clamp_end(rows));
    if end <= 0. {
        return None;
    }
    let page = rows.text.line_count() as f64 - rows.position(rows.bottom(0.));
    Some((page / (end + page), (rows.position(view.top) / end).min(1.)))
}

pub(crate) fn set_progress(rows: &Rows<'_>, view: &mut View, progress: f64) {
    let end = clamp_end(rows);
    view.top =
        if progress >= 1. { end } else { clamp(rows, rows.at_position(progress * rows.position(end))) };
}

fn clamp_end(rows: &Rows<'_>) -> Anchor {
    rows.bottom(f64::from(rows.screen.rows) * OVERSCROLL)
}

/// 見える範囲から外れたカーソルを、いちばん近い段へ連れて来る。
pub(crate) fn pull_cursor(rows: &Rows<'_>, view: &mut View) {
    let top = rows.row_at(view.top.at);
    let first = if view.top.hidden > 0. { rows.walk(&top, 1).0 } else { top };
    let room = (rows.screen.rows as usize).saturating_sub(1);
    let cursor = rows.row_at(view.cursor);
    if cursor.range.start < first.range.start {
        view.cursor = first.range.start;
    } else if rows.distance(&first, &cursor, room).is_none() {
        view.cursor = rows.walk(&first, room as i64).0.range.start;
    }
}

/// カーソルの段が、一部でも見えている。
pub(crate) fn is_cursor_visible(rows: &Rows<'_>, view: &View) -> bool {
    let limit = (view.top.hidden + f64::from(rows.screen.rows)).ceil() as usize - 1;
    rows.distance(&rows.row_at(view.top.at), &rows.row_at(view.cursor), limit).is_some()
}

/// カーソルが見えるようにスクロールする。少し外れたら必要なだけ、1 画面より遠ければ中央に。
/// `below` は、カーソルの段の下にも見せたい段の数。
pub(crate) fn reveal_cursor(rows: &Rows<'_>, view: &mut View, below: usize) {
    let page = f64::from(rows.screen.rows);
    let room = (page - 1. - below as f64).max(0.);
    let limit = page.ceil() as usize + 1;
    let (top, cursor) = (rows.row_at(view.top.at), rows.row_at(view.cursor));
    let at_cursor = Rows::anchor(&cursor);
    let nearest = if cursor.range.start < top.range.start {
        rows.distance(&cursor, &top, limit).filter(|n| *n as f64 + view.top.hidden <= page).map(|_| at_cursor)
    } else {
        match rows.distance(&top, &cursor, limit * 2) {
            Some(0) if view.top.hidden > 0. => Some(at_cursor),
            Some(n) if n as f64 - view.top.hidden <= room => Some(view.top),
            Some(n) if n as f64 - view.top.hidden - room <= page => Some(rows.step(at_cursor, -room)),
            _ => None,
        }
    };
    view.top = match nearest {
        Some(top) => top,
        None => clamp(rows, rows.step(at_cursor, -(room / 2.).floor())),
    };
    if rows.is_wrapping() {
        view.scroll_x = 0.;
        return;
    }
    let width = rows.screen.width;
    let x = cursor_x(rows, view.cursor);
    let margin = width * HORIZONTAL_SCROLL_MARGIN;
    let limit = (width - margin / 2.).max(1.);
    if x < limit {
        view.scroll_x = 0.;
    } else if x < view.scroll_x + margin / 2. || x > view.scroll_x + limit {
        view.scroll_x = x - (width - margin);
    }
}
