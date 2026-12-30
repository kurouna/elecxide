//! HTML を読んで `Document` にする。見た目の指示 (CSS) と、動くもの (JavaScript) は読まない。
//!
//! ```text
//! 本文 ──Tokens──▶ タグと文字 ──reader──▶ Document
//! ```
//!
//! 規則は、できる所はブラウザに合わせる (WHATWG HTML 13.2)。`Tokens` と `Phrase` は、Markdown に混じった HTML も使う。

mod element;
mod entity;
mod phrase;
mod reader;
mod stack;
mod table;
mod token;

use document::Document;

pub use phrase::{Open, Phrase};
pub use token::{Tag, Token, Tokens};

/// どんな文字でも失敗しない。
pub fn parse(source: String) -> Document {
    // 行の番号は `\n` だけで数える
    reader::read(&text::normalize_newlines(source))
}
