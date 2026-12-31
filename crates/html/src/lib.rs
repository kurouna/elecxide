//! HTML を読んで `Document` にする。見た目の指示 (CSS) と、動くもの (JavaScript) は読まない。
//!
//! ```text
//! 本文 ──Tokens──▶ タグと文字 ──reader──▶ Document
//!                                  ├ Stack  開いている要素。図や数式の中かも、これだけが知る
//!                                  ├ Words  今書いている文字
//!                                  └ Tree   組み立てている途中の木
//! ```
//!
//! 規則は、できる所はブラウザに合わせる (WHATWG HTML 13.2)。`Tokens` と `Phrase` は、Markdown に混じった HTML も使う。

mod element;
mod entity;
mod lines;
mod phrase;
mod reader;
mod space;
mod stack;
mod table;
mod token;
mod tree;
mod words;

use document::{Block, Document};
use style::Face;

use self::element::Role;
use self::space::Space;

pub use phrase::{Open, Phrase};
pub use token::{Tag, Token, Tokens};

/// どんな文字でも失敗しない。
pub fn parse(source: String) -> Document {
    // 行の番号は `\n` だけで数える
    let Part { mut blocks, ids } = reader::read(&text::normalize_newlines(source), 0, false);
    // 終わりに置いた目印は、最後のかたまりを指す
    blocks.last_mut().into_iter().for_each(|last| last.ids.extend_from_slice(&ids));
    Document { blocks }
}

/// ほかの書式の文書に混じった HTML。
#[derive(Debug, Default)]
pub struct Part {
    pub blocks: Vec<Block>,
    /// 後ろに付ける相手の無かった目印。次に続くものを指す。
    pub ids: Vec<String>,
}

/// `line` は、文書の中で始まる行。閉じない `<` は、ただの文字とみなす。
pub fn parse_part(source: &str, line: usize) -> Part {
    reader::read(source, line, true)
}

/// 要素の中の文字の飾り。
pub fn face_of(name: &str) -> Option<Face> {
    match Role::of(name, Space::Html) {
        Role::Face(face) => Some(face),
        Role::Lasting(i) => Some(element::LASTING[i].1),
        _ => None,
    }
}

/// 要素の頭に置く、書かれていない印。
pub fn mark_of(name: &str) -> Option<&'static str> {
    if let Role::Script(mark) = Role::of(name, Space::Html) { Some(mark) } else { None }
}
