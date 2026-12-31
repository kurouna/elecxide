//! 構文木から求める見出し。問い合わせは、全体を種類の名前 (`KINDS`) で、名前になる所を `name` で受ける。
//! 名前の節が無ければ、中身の始まりを `until` で、括弧に入った名前を `inside` で受ける。`_` で始まる名前は、条件のためだけのもの。
//! 種類が `h1` から `h6` なら、次の、同じか上の段までをその中とみなす。

pub mod code;
pub mod data;

use std::ops::{ControlFlow, Range};

use ::tree_sitter::{Node, QueryCursor, QueryCursorOptions, QueryCursorState, StreamingIterator};
use constants::syntax::MATCH_LIMIT;
use style::Face;
use text::Text;

use super::Source;
use super::grammar::Grammar;
use crate::outline::{HEADINGS, Symbol, headings, nested, shown_name};

const NAME: &str = "name";
/// これより前の全体が、名前になる。
const UNTIL: &str = "until";
/// 両端の括弧を除いた中が、名前になる。
const INSIDE: &str = "inside";
/// 1 つの宣言を、場合ごとに分けて書くもの (`#set!` で付ける)。続く同じ名前は 1 つにまとめる。
const CLAUSE: &str = "clause";
/// HTML の見出し。中の印 (`<em>` など) を除いた文字が名前になる。
const HEADING: &str = "heading";
/// 1 つの名前が 2 つの部分から成るとき (`impl A for B`)、その間に置く語。
const BETWEEN: &str = " for ";

pub fn outline(
    grammar: &Grammar,
    root: Node<'_>,
    text: &Text,
    cancelled: &dyn Fn() -> bool,
) -> Option<Vec<Symbol>> {
    let query = grammar.outline()?;
    let mut stop = |_: &QueryCursorState| {
        if cancelled() { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    };
    let options = QueryCursorOptions::new().progress_callback(&mut stop);
    let mut cursor = QueryCursor::new();
    cursor.set_match_limit(MATCH_LIMIT);
    let mut matches = cursor.matches_with_options(query, root, Source(text), options);
    let (mut symbols, mut headed) = (Vec::new(), Vec::new());
    while let Some(m) = matches.next() {
        let (mut names, mut item) = (Vec::new(), None);
        for capture in m.captures() {
            match query.capture_names()[capture.index as usize] {
                NAME => names.push(capture.node.byte_range()),
                UNTIL => names.push(m.captures()[0].node.start_byte()..capture.node.start_byte()),
                INSIDE => names.extend(inside(capture.node)),
                word if word.starts_with('_') => {}
                kind => item = Some((kind, capture.node)),
            }
        }
        let Some((kind, node)) = item else { continue };
        if kind == HEADING {
            headed.extend(heading(node, text));
            continue;
        }
        let parts: Vec<_> = names.into_iter().map(|range| text.slice(range)).collect();
        let name = shown_name(&parts.join(BETWEEN));
        if let Some(at) = HEADINGS.iter().position(|heading| *heading == kind) {
            headed.push((at + 1, node.start_byte(), name));
            continue;
        }
        let Some((kind, face)) = KINDS.iter().find(|(known, _)| *known == kind) else { continue };
        let is_clause = query.property_settings(m.pattern_index).iter().any(|p| &*p.key == CLAUSE);
        match symbols.last_mut() {
            Some(Symbol { name: last, kind: same, range, .. })
                if is_clause && *last == name && same == kind =>
            {
                range.end = node.end_byte();
            }
            _ => symbols.push(Symbol { name, kind, face: *face, range: node.byte_range(), depth: 0 }),
        }
    }
    drop(matches);
    symbols.extend(headings(&headed, text.len()));
    (!cancelled()).then(|| nested(symbols))
}

/// 開く括弧と閉じる括弧の間。閉じていなければ、括弧は長さの無い節になる。
fn inside(node: Node<'_>) -> Option<Range<usize>> {
    let last = node.child(node.child_count().checked_sub(1)?)?;
    let range = node.child(0)?.end_byte()..last.start_byte();
    (range.start <= range.end).then_some(range)
}

/// `<h1>` から `<h6>` と `<title>` の、段・始まり・名前。閉じていないものや、ほかの見出しの中のものは数えない。
fn heading(element: Node<'_>, text: &Text) -> Option<(usize, usize, String)> {
    let level = |element: Node<'_>| {
        let tag = element.child(0)?.named_child(0)?;
        let tag = text.slice(tag.byte_range()).to_ascii_lowercase();
        let level = HEADINGS.iter().position(|kind| *kind == tag).map(|i| i + 1);
        level.or((tag == "title").then_some(1))
    };
    let own = level(element)?;
    let end = element.child(element.child_count().checked_sub(1)?)?;
    let is_inside = std::iter::successors(element.parent(), Node::parent).any(|e| level(e).is_some());
    if end.kind() != "end_tag" || is_inside {
        return None;
    }
    // 印と印の間の文字だけをつなぐ
    let (mut name, mut at) = (String::new(), element.start_byte());
    let mut next: Vec<_> = vec![element];
    while let Some(node) = next.pop() {
        match node.kind() {
            "start_tag" | "end_tag" | "self_closing_tag" | "comment" | "script_element" | "style_element" => {
                name += &text.slice(at..node.start_byte());
                at = node.end_byte();
            }
            _ => next.extend((0..node.child_count()).rev().filter_map(|i| node.child(i))),
        }
    }
    let name = shown_name(&name);
    let name = if name.is_empty() { format!("(Empty {})", HEADINGS[own - 1]) } else { name };
    Some((own, element.start_byte(), name))
}

/// 種類と、名前の色。
const KINDS: &[(&str, Face)] = &[
    ("fn", Face::Function),
    ("macro", Face::Function),
    ("struct", Face::Type),
    ("enum", Face::Type),
    ("union", Face::Type),
    ("trait", Face::Type),
    ("impl", Face::Type),
    ("type", Face::Type),
    ("class", Face::Type),
    ("interface", Face::Type),
    ("mod", Face::Keyword),
    ("const", Face::Constant),
    ("key", Face::Property),
    ("object", Face::Type),
    ("service", Face::Type),
    ("table", Face::Type),
    ("view", Face::Type),
    ("entity", Face::Type),
    ("rule", Face::Tag),
    ("target", Face::Function),
    ("stage", Face::Type),
    ("file", Face::String),
    ("part", Face::Heading),
    ("chapter", Face::Heading),
    ("section", Face::Heading),
];
