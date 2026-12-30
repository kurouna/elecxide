//! 本文から編集を計算する関数。
//!
//! 本文を受け取り、変える所だけを `Edits` で返す。エディタもカーソルも知らないので、どれも単体で試せる。

mod align;
mod fill;
mod indent;
mod lines;
mod paragraph;
mod rectangle;

use std::ops::Range;

pub use align::align;
pub use fill::{Fill, break_line, fill, fill_prefix};
pub use indent::{Dialect, NewlineIndent, indentation, newline_indent, reindent, shift};
pub use lines::{
    Duplicates, Filter, LastNewline, duplicate_lines, filter_lines, remove_lines, sort_lines,
    trailing_whitespace,
};
pub use paragraph::{is_blank_line, paragraph_around, paragraph_before};
pub use rectangle::{Rectangle, insert_rectangle};

/// 前から順で、重ならない置き換え。
pub type Edits = Vec<(Range<usize>, String)>;

/// 作る文字が多すぎる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooLarge;

impl std::fmt::Display for TooLarge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Too long: over {} bytes at once", constants::editing::MAX_REPEAT_BYTES)
    }
}

impl std::error::Error for TooLarge {}

impl From<TooLarge> for String {
    fn from(e: TooLarge) -> Self {
        e.to_string()
    }
}
