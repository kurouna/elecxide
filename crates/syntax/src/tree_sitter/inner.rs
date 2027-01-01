//! 本文の中の、別の言語の所の色。Markdown の文、HTML の `<script>` と `<style>`。
//!
//! 色を求める範囲にかかる所だけを、そのつど解析する。木を持たないので、編集に合わせて直すものが無い。

use std::ops::Range;

use ::tree_sitter::{Parser, Point, Query, QueryCursor, StreamingIterator, Tree};
use constants::syntax::{INNER_BYTES, MATCH_LIMIT};
use style::Face;
use text::Text;

use super::grammar::Grammar;
use super::{Source, languages, reader};
use crate::component::{Component, Kind};

/// `places` の問い合わせで受けた節を、`language` の文法で読む。
pub struct Inner {
    pub language: &'static str,
    pub places: &'static str,
}

/// `range` にかかる、中の言語の色を `faces` に足す。
pub fn faces(
    grammar: &Grammar,
    tree: &Tree,
    text: &Text,
    range: Range<usize>,
    faces: &mut Vec<(Range<usize>, Face)>,
) {
    let before = faces.len();
    let mut parser = Parser::new();
    for (inner, query) in &grammar.inner {
        let Some(grammar) = languages::find(inner.language) else { continue };
        each_place(query, tree, text, range.clone(), |place, holes| {
            place_faces(&mut parser, grammar, text, place, holes, &range, faces);
        });
    }
    if faces.len() > before {
        // 同じ所から始まるなら、中の色が手前
        faces.sort_by_key(|(range, _)| range.start);
    }
}

/// `range` にかかる、コンポーネントの式とスクリプトの色を `faces` に足す。
pub fn component_faces(
    component: &Component,
    text: &Text,
    range: Range<usize>,
    faces: &mut Vec<(Range<usize>, Face)>,
) {
    let before = faces.len();
    let mut parser = Parser::new();
    let first = component.parts.partition_point(|(part, _)| part.end <= range.start);
    for (part, kind) in component.parts[first..].iter().take_while(|(part, _)| part.start < range.end) {
        match kind {
            Kind::Brace => faces.push((part.clone(), Face::Punctuation)),
            Kind::Keyword => faces.push((part.clone(), Face::Keyword)),
            Kind::Code(_) if part.len() > INNER_BYTES => {}
            Kind::Code(language) => {
                let Some(grammar) = languages::find(language) else { continue };
                place_faces(&mut parser, grammar, text, place(text, part.clone()), &[], &range, faces);
            }
        }
    }
    if faces.len() > before {
        faces.sort_by_key(|(range, _)| range.start);
    }
}

fn place(text: &Text, range: Range<usize>) -> ::tree_sitter::Range {
    let at = |at: usize| super::point(text.line_col(at));
    ::tree_sitter::Range {
        start_byte: range.start,
        end_byte: range.end,
        start_point: at(range.start),
        end_point: at(range.end),
    }
}

/// `hidden` を除いた本文。除くものが無ければ空 (全部を読む)。
pub fn without(text: &Text, hidden: &[Range<usize>]) -> Vec<::tree_sitter::Range> {
    if hidden.is_empty() {
        return Vec::new();
    }
    let starts = std::iter::once(0).chain(hidden.iter().map(|hole| hole.end));
    let ends = hidden.iter().map(|hole| hole.start);
    let mut seen: Vec<_> = starts.zip(ends).map(|(start, end)| place(text, start..end)).collect();
    let last = hidden[hidden.len() - 1].end;
    // 本文の終わりで切ると、終わりの字を足すたびに、読む範囲が変わったことになる
    let end = Point::new(usize::MAX, usize::MAX);
    seen.push(::tree_sitter::Range { end_byte: usize::MAX, end_point: end, ..place(text, last..last) });
    seen
}

/// `place` を `grammar` で読んで、`range` にかかる色を足す。
fn place_faces(
    parser: &mut Parser,
    grammar: &Grammar,
    text: &Text,
    place: ::tree_sitter::Range,
    holes: &[::tree_sitter::Range],
    range: &Range<usize>,
    faces: &mut Vec<(Range<usize>, Face)>,
) {
    if let Some(tree) = parsed(parser, grammar, text, place, holes) {
        let start = range.start.max(place.start_byte);
        faces.extend(super::faces(grammar, &tree, text, start..range.end.min(place.end_byte)));
    }
}

/// 中の言語の所と、その中で読み飛ばす所 (引用の 2 行目からの `>` など) を渡す。大きすぎる所には色を付けない。
fn each_place(
    query: &Query,
    tree: &Tree,
    text: &Text,
    range: Range<usize>,
    mut give: impl FnMut(::tree_sitter::Range, &[::tree_sitter::Range]),
) {
    let mut cursor = QueryCursor::new();
    cursor.set_match_limit(MATCH_LIMIT);
    cursor.set_byte_range(range);
    let mut matches = cursor.matches(query, tree.root_node(), Source(text));
    while let Some(m) = matches.next() {
        for capture in m.captures() {
            let node = capture.node;
            if node.byte_range().len() <= INNER_BYTES {
                // 名前の無い子は、記号の 1 つ 1 つ。それは中の言語のもの
                let holes: Vec<_> =
                    node.named_children(&mut node.walk()).map(|child| child.range()).collect();
                give(node.range(), &holes);
            }
        }
    }
}

fn parsed(
    parser: &mut Parser,
    grammar: &Grammar,
    text: &Text,
    place: ::tree_sitter::Range,
    holes: &[::tree_sitter::Range],
) -> Option<Tree> {
    parser.set_language(&grammar.language).ok()?;
    let (mut parts, mut rest) = (Vec::new(), place);
    for hole in holes {
        let part = ::tree_sitter::Range { end_byte: hole.start_byte, end_point: hole.start_point, ..rest };
        parts.extend((part.start_byte < part.end_byte).then_some(part));
        rest = ::tree_sitter::Range { start_byte: hole.end_byte, start_point: hole.end_point, ..rest };
    }
    parts.extend((rest.start_byte < rest.end_byte).then_some(rest));
    parser.set_included_ranges(&parts).ok()?;
    // 何も無ければ、全部を読むことになってしまう
    (!parts.is_empty()).then(|| parser.parse_with_options(&mut reader(text), None, None))?
}
