//! 文章に混じった HTML。組み方は読まず、文字と画像だけを取り出す。

use std::borrow::Cow;

use html::{Token, Tokens};

/// HTML の中身の 1 つ。
#[derive(Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    Text(Cow<'a, str>),
    /// `<br>`。同じ段落の中で行を替える。
    Line,
    /// 段落の替わる所。
    Block,
    Image {
        source: String,
        label: String,
    },
}

/// 前後で段落の替わる要素。
const BLOCKS: [&str; 11] = ["p", "div", "li", "tr", "h1", "h2", "h3", "h4", "h5", "h6", "summary"];

pub fn pieces(html: &str) -> impl Iterator<Item = Piece<'_>> {
    Tokens::new(html).filter_map(|token| match token {
        Token::Text(text) => Some(Piece::Text(text)),
        // 閉じない `<` は、ただの文字
        Token::Unfinished(text) => Some(Piece::Text(text.into())),
        Token::Start(tag) if tag.name == "img" => {
            let label = tag.get("alt").unwrap_or_default();
            Some(match tag.source() {
                Some(source) => Piece::Image { source, label },
                None => Piece::Text(label.into()),
            })
        }
        Token::Start(tag) => between(&tag.name),
        Token::End(name) => between(&name),
        Token::Raw(_) => None,
    })
}

fn between(name: &str) -> Option<Piece<'static>> {
    match name {
        "br" => Some(Piece::Line),
        name => BLOCKS.contains(&name).then_some(Piece::Block),
    }
}
