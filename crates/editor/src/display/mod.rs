//! 本文の位置と画面の段の対応。
//!
//! 折り返しの有無にも本文の大きさにもよらず、同じ道を通る。段の数や高さの合計は数えず、見えている所の
//! 前後だけを歩く。

pub(crate) mod arrange;
pub(crate) mod fold;
pub(crate) mod form;
pub(crate) mod frame;
mod line;
pub(crate) mod mode_line;
pub(crate) mod place;
mod rows;
mod scroll;

pub(crate) use line::{Inline, Piece};
pub(crate) use rows::{Layout, Rows, Screen, Shown, VisualRow};
pub(crate) use scroll::{
    clamp, field_room, field_scroll, is_cursor_visible, is_visible, move_rows, page, pull_cursor,
    reveal_cursor, reveal_lines, scroll_state, set_progress,
};
