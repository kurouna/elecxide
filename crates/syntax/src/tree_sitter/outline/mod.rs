//! 構文木から求める見出し。問い合わせは、全体を種類の名前 (`KINDS`) で、名前になる所を `name` で受ける。
//! 括弧に入った名前は `inside` で受ける。`_` で始まる名前は、条件のためだけのもの。
//! 種類が `h1` から `h6` なら、次の、同じか上の段までをその中とみなす。

pub mod code;
pub mod css;
pub mod data;
pub mod swift;

use std::ops::{ControlFlow, Range};

use ::tree_sitter::{Node, Query, QueryCursor, QueryCursorOptions, QueryCursorState, StreamingIterator};
use constants::syntax::{MATCH_LIMIT, STEPS_BETWEEN_CHECKS};
use style::Face;
use text::Text;

use super::Source;
use crate::outline::{HEADINGS, Symbol, headings, nested, shown_name};

const NAME: &str = "name";
/// 両端の括弧を除いた中が、名前になる。
const INSIDE: &str = "inside";
/// 1 つの宣言を、場合ごとに分けて書くもの (`#set!` で付ける)。すぐ隣に並ぶ同じ名前は 1 つにまとめる。
const CLAUSE: &str = "clause";
/// 宣言を包むだけの節。隣かどうかは、これの外側で見る。
const WRAPPERS: &[&str] = &["export_statement", "ambient_declaration"];
/// 注釈のほかに、場合と場合の間にあってよい節。Elixir の `@impl true` など。
const BETWEEN_CLAUSES: &[&str] = &["unary_operator"];
/// 受けた節の外にある本体の節の種類 (`#set!` で付ける)。本体の終わりまでを、その中とみなす。
const BODY: &str = "body";
/// 名前を、この欄の前で切る (`#set!` で付ける)。欄は `declarator` をたどって探す。名前だけの節が無い文法のためのもの。
const UNTIL: &str = "until";
/// 条件の指示 (`#if`) と型の引数を除いて、この種類の節のすぐ中にあるものだけ (`#set!` で付ける)。
const WITHIN: &str = "within";
/// HTML の見出し。中の印 (`<em>` など) を除いた文字が名前になる。
const HEADING: &str = "heading";
/// 1 つの名前が 2 つの部分から成るとき (`impl A for B`)、その間に置く語。
const BETWEEN: &str = " for ";
/// ほかの語を置くなら、それ (`#set!` で付ける)。
const JOIN: &str = "join";

/// 読み進めながら、ときどき取り消しを確かめる。1 行がとても長くても、途中でやめられる。
struct Pace<'a> {
    cancelled: &'a dyn Fn() -> bool,
    steps: usize,
}

impl<'a> Pace<'a> {
    fn new(cancelled: &'a dyn Fn() -> bool) -> Self {
        Self { cancelled, steps: 0 }
    }

    /// 少し進むたびに呼ぶ。
    fn is_cancelled(&mut self) -> bool {
        self.steps += 1;
        self.steps.is_multiple_of(STEPS_BETWEEN_CHECKS) && (self.cancelled)()
    }
}

pub fn outline(
    query: &Query,
    root: Node<'_>,
    text: &Text,
    cancelled: &dyn Fn() -> bool,
) -> Option<Vec<Symbol>> {
    let mut stop = |_: &QueryCursorState| {
        if cancelled() { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    };
    let options = QueryCursorOptions::new().progress_callback(&mut stop);
    let mut cursor = QueryCursor::new();
    cursor.set_match_limit(MATCH_LIMIT);
    let mut matches = cursor.matches_with_options(query, root, Source(text), options);
    let (mut symbols, mut headed) = (Vec::<Symbol>::new(), Vec::new());
    // 中に別の関数があってもよいよう、外側のものも覚えておく
    let mut clauses: Vec<(usize, Node<'_>)> = Vec::new();
    // これまでの見出しの要素の、いちばん後ろの終わり
    let mut heading_end = 0;
    while let Some(m) = matches.next() {
        let setting = |key| query.property_settings(m.pattern_index).iter().find(|p| &*p.key == key);
        let value = |key| setting(key).and_then(|p| p.value.as_deref());
        let (mut names, mut item) = (Vec::new(), None);
        for capture in m.captures() {
            match query.capture_names()[capture.index as usize] {
                NAME => names.push(name_range(capture.node, value(UNTIL))),
                INSIDE => names.extend(inside(capture.node)),
                word if word.starts_with('_') => {}
                kind => item = Some((kind, capture.node)),
            }
        }
        let Some((kind, node)) = item else { continue };
        if kind == HEADING {
            headed.extend(heading(node, text, &mut heading_end));
            continue;
        }
        if value(WITHIN).is_some_and(|kind| !is_within(node, kind)) {
            continue;
        }
        let parts: Vec<_> = names.into_iter().map(|range| text.slice(range)).collect();
        let name = shown_name(&parts.join(value(JOIN).unwrap_or(BETWEEN)));
        if let Some(at) = HEADINGS.iter().position(|heading| *heading == kind) {
            headed.push((at + 1, node.start_byte(), name));
            continue;
        }
        let Some((kind, face)) = KINDS.iter().find(|(known, _)| *known == kind) else { continue };
        let body = value(BODY).and_then(|kind| body_after(node, kind));
        let range = node.start_byte()..body.unwrap_or(node).end_byte();
        if setting(CLAUSE).is_some() {
            // 終わったもののうち、いちばん外側が、隣かもしれないもの
            let is_over = |(_, last): &mut (usize, Node<'_>)| last.end_byte() <= range.start;
            let last = std::iter::from_fn(|| clauses.pop_if(is_over)).last();
            let same = last.filter(|(i, last)| {
                let last_is = &symbols[*i];
                last_is.name == name && last_is.kind == *kind && follows(*last, node)
            });
            if let Some((i, _)) = same {
                symbols[i].range.end = range.end;
                clauses.push((i, node));
                continue;
            }
            clauses.push((symbols.len(), node));
        }
        symbols.push(Symbol { name, kind, face: *face, range, depth: 0 });
    }
    drop(matches);
    symbols.extend(headings(&headed, text.len()));
    (!cancelled()).then(|| nested(symbols))
}

/// `node` は、注釈などのほかに何もはさまず、`last` の次にあるか。
fn follows(last: Node<'_>, node: Node<'_>) -> bool {
    let is_wrapper = |node: &Node<'_>| WRAPPERS.contains(&node.kind());
    let [last, node] = [last, node].map(|node| {
        std::iter::successors(Some(node), |n| n.parent().filter(is_wrapper)).last().unwrap_or(node)
    });
    let mut after = std::iter::successors(last.next_named_sibling(), Node::next_named_sibling);
    let is_passed =
        |next: &Node<'_>| next.kind().ends_with("comment") || BETWEEN_CLAUSES.contains(&next.kind());
    after.find(|next| !is_passed(next)) == Some(node)
}

fn name_range<'t>(node: Node<'t>, until: Option<&str>) -> Range<usize> {
    let inner = |node: &Node<'t>| node.child_by_field_name("declarator").or_else(|| node.named_child(0));
    let end = until.and_then(|field| {
        std::iter::successors(Some(node), inner).find_map(|n| n.child_by_field_name(field))
    });
    node.start_byte()..end.map_or(node.end_byte(), |end| end.start_byte())
}

fn is_within(node: Node<'_>, kind: &str) -> bool {
    let is_passed = |kind: &str| kind.starts_with("preproc_") || kind == "template_declaration";
    let mut outer = std::iter::successors(node.parent(), Node::parent);
    outer.find(|outer| !is_passed(outer.kind())).is_some_and(|outer| outer.kind() == kind)
}

/// `node` か、それを包む節の、すぐ後に続く本体。
fn body_after<'t>(node: Node<'t>, kind: &str) -> Option<Node<'t>> {
    let places = std::iter::successors(Some(node), Node::parent).take(2);
    places.filter_map(|place| place.next_named_sibling()).find(|next| next.kind() == kind)
}

/// 開く括弧と閉じる括弧の間。閉じていなければ、括弧は長さの無い節になる。
fn inside(node: Node<'_>) -> Option<Range<usize>> {
    let last = node.child(node.child_count().checked_sub(1)?)?;
    let range = node.child(0)?.end_byte()..last.start_byte();
    (range.start <= range.end).then_some(range)
}

/// `<h1>` から `<h6>` と `<title>` の、段・始まり・名前。閉じていないものや、ほかの見出しの中のものは数えない。
///
/// 要素は前から順に渡す。`last` は、そのうち見出しだったものの、いちばん後ろの終わり。
fn heading(element: Node<'_>, text: &Text, last: &mut usize) -> Option<(usize, usize, String)> {
    let level = |element: Node<'_>| {
        let tag = element.child(0)?.named_child(0)?;
        let tag = text.slice(tag.byte_range()).to_ascii_lowercase();
        let level = HEADINGS.iter().position(|kind| *kind == tag).map(|i| i + 1);
        level.or((tag == "title").then_some(1))
    };
    let own = level(element)?;
    let end = element.child(element.child_count().checked_sub(1)?)?;
    // 閉じ忘れたものは、本文の終わりまで続いて見える
    if end.kind() != "end_tag" {
        return None;
    }
    let is_inside = element.start_byte() < *last;
    *last = element.end_byte().max(*last);
    if is_inside {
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
    ("property", Face::Property),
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
