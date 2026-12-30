//! 本文を持ち、位置を数え、探す。ファイルも画面も知らない。
//!
//! 位置は UTF-8 のバイト数、行と桁は 0 始まり (桁もバイト数)。

mod boundary;
mod change_log;
mod newline;
mod piece_tree;
mod search;
mod sentence;
mod text;
mod width;
mod word;

pub use change_log::{Change, ChangeLog};
pub use newline::{LineEnding, normalize_newlines};
pub use search::{Direction, Match, Pattern, PatternError, is_case_sensitive};
pub use sentence::sentence_ranges;
pub use text::{LineCol, Text};
pub use width::{byte_at_column, char_width, column_at_byte, display_width};
