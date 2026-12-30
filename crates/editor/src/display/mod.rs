//! 本文の位置と画面の段の対応。
//!
//! 折り返しの有無にも本文の大きさにもよらず、同じ道を通る。段の数や高さの合計は数えず、見えている所の
//! 前後だけを歩く。

pub(crate) mod face;
pub(crate) mod frame;
mod rows;
mod scroll;

pub(crate) use rows::{Rows, Screen, VisualRow};
pub(crate) use scroll::{
    clamp, is_cursor_visible, move_rows, pull_cursor, reveal_cursor, scroll_state, set_progress,
};
