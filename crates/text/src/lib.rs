//! 本文を持ち、位置を数え、探す。ファイルも画面も知らない。
//!
//! 位置は UTF-8 のバイト数、行と桁は 0 始まり (桁もバイト数)。

mod letters;
mod newline;
mod search;
mod store;
mod wrap;

pub use letters::boundary::{grapheme_end, grapheme_start};
pub use letters::kana::{hiragana, katakana, narrow};
pub use letters::sentence::sentence_ranges;
pub use letters::shorten;
pub use letters::width::{byte_at_column, char_width, column_at_byte, display_width};
pub use newline::{LineEnding, normalize_newlines};
pub use search::{Direction, Match, Pattern, PatternError, is_case_sensitive};
pub use store::change_log::ChangeLog;
pub use store::difference::Difference;
pub use store::patch::{Bias, Change, Patch};
pub use store::text::{LineCol, Text};
pub use wrap::{SPACES, Wrap, is_wrap_prohibited, joins_without_space, wrap_breaks};
