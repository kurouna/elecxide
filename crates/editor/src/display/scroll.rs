//! 画面の上端とカーソルの動かし方。

use std::ops::Range;

use constants::display::{HORIZONTAL_SCROLL_MARGIN, OVERSCROLL, PROMPT_MARGIN, REVEAL_CONTEXT};

use super::rows::{Rows, VisualRow};
use crate::model::view::{Anchor, Goal, View};

/// カーソルの横の位置 (段の左端から)。
fn cursor_x(rows: &Rows<'_>, cursor: usize) -> f32 {
    let row = rows.row_at(cursor);
    let shown = rows.shown(&row, cursor);
    let text = rows.slice(&row, &shown);
    let at = rows.caret_in(&row, &shown, cursor);
    rows.arrange(&row, &shown, &text).x_at(&text, at, &*rows.measure)
}

/// カーソルを `to` の段へ。横の位置は、続けて動く間は最初の位置を保つ。
fn put_cursor(rows: &Rows<'_>, view: &mut View, to: &VisualRow) {
    let x = match view.goal {
        Some(goal) if goal.cursor == view.cursor => goal.x,
        _ => cursor_x(rows, view.cursor),
    };
    view.cursor = rows.byte_at(to, view.cursor, x);
    view.goal = Some(Goal { x, cursor: view.cursor });
}

/// 縦に動く。動けた段の数を返す。
pub(crate) fn move_rows(rows: &Rows<'_>, view: &mut View, n: i64) -> usize {
    let (to, moved) = rows.walk_text(&rows.row_at(view.cursor), n);
    if moved != 0 {
        put_cursor(rows, view, &to);
    }
    moved.unsigned_abs() as usize
}

/// 画面を `n` 段送り、カーソルを画面の中の同じ高さに置く。もう先が無ければ `false`。
///
/// 送るのは画面で、カーソルは付いて行く。カーソルを本文の段で数えて送ると、絵や差分の空きを見せずに飛ばす。
pub(crate) fn page(rows: &Rows<'_>, view: &mut View, n: i64) -> bool {
    let cursor = rows.row_at(view.cursor);
    if rows.walk_text(&cursor, n.signum()).1 == 0 {
        return false;
    }
    let (from, was_whole) = (rows.top(&view.top), view.top.hidden == 0.);
    let wanted = rows.walk(&cursor, n).0;
    let to = clamp(rows, rows.step(&view.top, n as f64));
    view.top = beside_picture(rows, &view.top, &to).unwrap_or(to);
    let to = whole_row(rows, &view.top, &wanted).unwrap_or_else(|| {
        // 大きな絵の途中になった。絵は 1 画面に収まるので、次の絵の頭まで送れば、飛ばす所は無い
        let next = match n > 0 {
            true => rows.walk_text(&from, 1).0,
            false if from.is_text() && was_whole => rows.walk_text(&from, -1).0,
            false => rows.row_at(rows.start_of(&from)),
        };
        view.top = rows.anchor(&next);
        next
    });
    put_cursor(rows, view, &to);
    true
}

/// 上端を `from` から `to` へ送ると、切れて見えていた絵がまた切れるとき、全体が見える上端。
fn beside_picture(rows: &Rows<'_>, from: &Anchor, to: &Anchor) -> Option<Anchor> {
    let (old, new) = (rows.top(from), rows.top(to));
    let page = f64::from(rows.screen.rows);
    let start = |line: usize| rows.anchor(&rows.row_at(rows.text.line_start(line)));
    if rows.is_below(to, from) {
        // 下の端で切れていた絵は、頭から
        let is_cut = !new.is_text() && new.line() > old.line();
        return (is_cut && rows.picture(new.line()).is_some()).then(|| start(new.line()));
    }
    // 上の端で切れていた絵は、下の端まで
    let picture = rows.picture(old.line()).filter(|_| !old.is_text() || from.hidden > 0.)?;
    let top = start(old.line());
    let above = rows.distance(&new, &rows.top(&top), rows.screen.rows as usize)? as f64 - to.hidden;
    let span = picture.rows as f64;
    (above + span > page).then(|| rows.step(&top, span - page))
}

/// 画面に全体が見えている本文の段のうち、`wanted` にいちばん近いもの。
fn whole_row(rows: &Rows<'_>, top: &Anchor, wanted: &VisualRow) -> Option<VisualRow> {
    let end = top.hidden + f64::from(rows.screen.rows);
    let first = rows.top(top);
    let is_above = wanted.line() < first.line();
    let mut best = None;
    let shown = std::iter::successors(Some(first), |row| rows.next(row));
    for (n, row) in shown.enumerate().take_while(|(n, _)| *n as f64 + 1. <= end) {
        let is_wanted = row.key == wanted.key;
        if row.is_text() && n as f64 >= top.hidden && (n + row_span(rows, &row)) as f64 <= end {
            best = Some(row);
        }
        if best.is_some() && (is_wanted || is_above) {
            break;
        }
    }
    best
}

/// 本文の段が、付いている絵も含めて使う段の数。
fn row_span(rows: &Rows<'_>, row: &VisualRow) -> usize {
    rows.picture(row.line()).map_or(1, |picture| picture.rows)
}

/// 上端を、末尾を出しきる所までに抑える。
pub(crate) fn clamp(rows: &Rows<'_>, top: Anchor) -> Anchor {
    let end = clamp_end(rows);
    if rows.is_below(&top, &end) { end } else { top }
}

/// 画面に収まる量と、進み具合 (0〜1)。1 画面に収まるなら `None`。
pub(crate) fn scroll_state(rows: &Rows<'_>, view: &View) -> Option<(f64, f64)> {
    let end = rows.position(&clamp_end(rows));
    if end <= 0. {
        return None;
    }
    let page = rows.len() - rows.position(&rows.bottom(0.));
    Some((page / (end + page), (rows.position(&view.top) / end).min(1.)))
}

pub(crate) fn set_progress(rows: &Rows<'_>, view: &mut View, progress: f64) {
    let end = clamp_end(rows);
    view.top =
        if progress >= 1. { end } else { clamp(rows, rows.at_position(progress * rows.position(&end))) };
}

fn clamp_end(rows: &Rows<'_>) -> Anchor {
    rows.bottom(f64::from(rows.screen.rows) * OVERSCROLL)
}

/// 見える範囲から外れたカーソルを、いちばん近い段へ連れて来る。
pub(crate) fn pull_cursor(rows: &Rows<'_>, view: &mut View) {
    let top = rows.top(&view.top);
    let first = if view.top.hidden > 0. { rows.walk(&top, 1).0 } else { top };
    let room = (rows.screen.rows as usize).saturating_sub(1);
    let cursor = rows.row_at(view.cursor);
    if cursor.key < first.key {
        view.cursor = rows.start_of(&first);
    } else if rows.distance(&first, &cursor, room).is_none() {
        view.cursor = rows.start_of(&rows.walk(&first, room as i64).0);
    }
}

/// 続いた行を、足した段も含めて見せる。収まるなら真ん中に、収まらなければ始まりを上に。
pub(crate) fn reveal_lines(rows: &Rows<'_>, view: &mut View, lines: Range<usize>) {
    let count = rows.text.line_count();
    let row_of = |line: usize| rows.position(&rows.anchor(&rows.row_at(rows.text.line_start(line))));
    // 前後の行から測ると、間に足した段も入る
    let start = lines.start.checked_sub(1).map_or(0., |before| row_of(before) + 1.);
    let end = if lines.end < count { row_of(lines.end) } else { rows.len() };
    let (top, page) = (rows.position(&view.top), f64::from(rows.screen.rows));
    if start < top || end > top + page {
        let above = ((page - (end - start)) / 2.).max(REVEAL_CONTEXT.min(page / 2.)).floor();
        view.top = clamp(rows, rows.at_position((start - above).max(0.)));
    }
}

/// カーソルの段が、一部でも見えている。
pub(crate) fn is_cursor_visible(rows: &Rows<'_>, view: &View) -> bool {
    is_visible(rows, view, view.cursor)
}

pub(crate) fn is_visible(rows: &Rows<'_>, view: &View, at: usize) -> bool {
    let limit = (view.top.hidden + f64::from(rows.screen.rows)).ceil() as usize;
    rows.distance(&rows.top(&view.top), &rows.row_at(at), limit.saturating_sub(1)).is_some()
}

/// カーソルが見えるようにスクロールする。少し外れたら必要なだけ、1 画面より遠ければ中央に。
/// 変換中の文字や絵で段が伸びていれば、その下の端も見せる。
///
/// `taken` は、カーソルの段の右の端で、ほかのものが使っている幅。`covered` は、画面の下で、候補の並びに隠れている段の数。
pub(crate) fn reveal_cursor(rows: &Rows<'_>, view: &mut View, taken: f32, covered: f32) {
    let page = f64::from((rows.screen.rows - covered).max(1.));
    let room = (page - 1. - rows.tail(view.cursor) as f64).max(0.);
    let limit = page.ceil() as usize + 1;
    let (top, cursor) = (rows.top(&view.top), rows.row_at(view.cursor));
    let at_cursor = rows.anchor(&cursor);
    let nearest = if cursor.key < top.key {
        rows.distance(&cursor, &top, limit).filter(|n| *n as f64 + view.top.hidden <= page).map(|_| at_cursor)
    } else {
        match rows.distance(&top, &cursor, limit * 2) {
            Some(0) if view.top.hidden > 0. => Some(at_cursor),
            Some(n) if n as f64 - view.top.hidden <= room => Some(view.top),
            Some(n) if n as f64 - view.top.hidden - room <= page => Some(rows.step(&at_cursor, -room)),
            _ => None,
        }
    };
    view.top = match nearest {
        Some(top) => top,
        None => {
            let middle = rows.step(&at_cursor, -(room / 2.).floor());
            // 末尾の行も、隠れない高さまで上げる
            if covered > 0. { middle } else { clamp(rows, middle) }
        }
    };
    if rows.is_wrapping() {
        view.scroll_x = 0.;
        return;
    }
    let width = (rows.screen.width - taken).max(1.);
    let x = cursor_x(rows, view.cursor);
    let margin = width * HORIZONTAL_SCROLL_MARGIN;
    let limit = (width - margin / 2.).max(1.);
    if x < limit {
        view.scroll_x = 0.;
    } else if x < view.scroll_x + margin / 2. || x > view.scroll_x + limit {
        view.scroll_x = x - (width - margin);
    }
}

/// 入力欄で、カーソルを置ける幅。右の端には、四角いカーソルの入る 1 桁を残す。
pub(crate) fn field_room(field: &Rows<'_>) -> f32 {
    (field.screen.width - field.measure.advance("0")).max(1.)
}

/// 入力欄を横に送る幅。カーソルが隠れたときだけ動かす。見えているのに動かすと、押した文字がポインタの下から逃げる。
pub(crate) fn field_scroll(field: &Rows<'_>, view: &View) -> f32 {
    let width = field_room(field);
    let row = field.row_at(view.cursor);
    let (x, end) = (cursor_x(field, view.cursor), field.width_of(&row, view.cursor));
    if end <= width && x <= width {
        return 0.;
    }
    let room = width * (1. - PROMPT_MARGIN);
    let is_seen = (view.scroll_x..=view.scroll_x + width).contains(&x);
    let scroll = if is_seen { view.scroll_x } else { x - room };
    // 短くなったら、右を空けたままにしない
    scroll.min(end - room).max(0.)
}
