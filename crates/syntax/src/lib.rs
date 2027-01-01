//! 本文から、色の意味 (`Face`) と見出しを求める。スレッドも編集器の状態も知らない。
//!
//! 構文の解析は `tree_sitter` フォルダだけが行う。ほかの解析器に替えるときは、そこを替える。

mod component;
mod outline;
mod tree_sitter;

use text::Text;

pub use outline::Symbol;
pub use tree_sitter::{Document, has_colors, languages};

const MARKDOWN: &str = "Markdown";

/// 見出しを求められる言語か。
pub fn has_outline(language: &str) -> bool {
    reads_lines(language) || tree_sitter::has_outline(language)
}

/// 見出しに木が要らず、行だけで分かる言語か。大きい本文でも求められる。
pub fn reads_lines(language: &str) -> bool {
    language == MARKDOWN
}

/// 行だけから求めた見出し。木の要る言語か、`cancelled` が真を返して途中でやめたら `None`。
pub fn outline_of_lines(language: &str, text: &Text, cancelled: &dyn Fn() -> bool) -> Option<Vec<Symbol>> {
    if reads_lines(language) { outline::markdown::outline(text, cancelled) } else { None }
}
