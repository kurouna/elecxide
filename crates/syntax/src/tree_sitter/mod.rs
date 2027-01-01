//! tree-sitter の構文木から、色と見出しを求める。
//!
//! `languages` に言語ごとの文法と問い合わせの表、`colors` に文法の付けていない問い合わせを置く。

mod grammar;
mod inner;
mod languages;
mod outline;

use std::cmp::Reverse;
use std::ops::{ControlFlow, Range};

use ::tree_sitter::{
    InputEdit, Node, ParseOptions, ParseState, Parser, Point, QueryCursor, StreamingIterator, TextProvider,
    Tree,
};
use constants::syntax::MATCH_LIMIT;
use style::Face;
use text::{Change, LineCol, Text};

use crate::Symbol;
use crate::component::Component;
use grammar::{Grammar, Precedence};
pub use languages::{has_colors, has_outline, languages};

/// 1 つの本文の構文木。編集に合わせて差分だけを解析し直す。
pub struct Document {
    parser: Parser,
    grammar: &'static Grammar,
    tree: Option<Tree>,
    text: Text,
    component: Component,
}

impl Document {
    /// 色分けできない言語なら `None`。
    pub fn new(language: &str) -> Option<Self> {
        let grammar = languages::find(language).filter(|_| has_colors(language))?;
        let mut parser = Parser::new();
        parser.set_language(&grammar.language).ok()?;
        Some(Self { parser, grammar, tree: None, text: Text::default(), component: Component::default() })
    }

    /// 本文を新しくする。`changes` は前に渡した本文からの変更で、分からなければ `None` (全部を解析し直す)。
    /// `cancelled` が真を返したら途中でやめて `false`。次に渡す `changes` は、やめた回の続きでよい。
    pub fn update(&mut self, text: Text, changes: Option<&[Change]>, cancelled: &dyn Fn() -> bool) -> bool {
        match (&mut self.tree, changes) {
            (Some(tree), Some(changes)) => changes.iter().for_each(|c| tree.edit(&input_edit(c))),
            _ => self.tree = None,
        }
        self.text = text;
        if let Some(framework) = self.grammar.framework {
            self.component = Component::of(&self.text.slice(0..self.text.len()), framework);
            let seen = inner::without(&self.text, &self.component.hidden);
            if self.parser.set_included_ranges(&seen).is_err() {
                return false;
            }
        }
        let mut stop = |_: &ParseState| {
            if cancelled() { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
        };
        let options = ParseOptions::new().progress_callback(&mut stop);
        let mut read = reader(&self.text);
        match self.parser.parse_with_options(&mut read, self.tree.as_ref(), Some(options)) {
            Some(tree) => self.tree = Some(tree),
            None => self.parser.reset(),
        }
        !cancelled()
    }

    /// `range` にかかる色。始まりの順で、後のものほど手前。
    pub fn faces(&self, range: Range<usize>) -> Vec<(Range<usize>, Face)> {
        let Some(tree) = &self.tree else { return Vec::new() };
        let mut faces = faces(self.grammar, tree, &self.text, range.clone());
        inner::faces(self.grammar, tree, &self.text, range.clone(), &mut faces);
        inner::component_faces(&self.component, &self.text, range, &mut faces);
        faces
    }

    /// 本文全体の見出し。`cancelled` が真を返したら途中でやめて `None`。
    pub fn outline(&self, cancelled: &dyn Fn() -> bool) -> Option<Vec<Symbol>> {
        outline::outline(self.grammar, self.tree.as_ref()?.root_node(), &self.text, cancelled)
    }
}

/// `tree` のうち、`range` にかかる所の色。
fn faces(grammar: &Grammar, tree: &Tree, text: &Text, range: Range<usize>) -> Vec<(Range<usize>, Face)> {
    let mut cursor = QueryCursor::new();
    cursor.set_match_limit(MATCH_LIMIT);
    cursor.set_byte_range(range);
    let mut captures = cursor.captures(&grammar.query, tree.root_node(), Source(text));
    let mut faces = Vec::new();
    while let Some((m, index)) = captures.next() {
        let capture = m.captures()[*index];
        if let Some(face) = grammar.faces[capture.index as usize] {
            faces.push((capture.node.byte_range(), m.pattern_index, face));
        }
    }
    if grammar.precedence == Precedence::First {
        faces.sort_by_key(|(r, pattern, _)| (r.start, Reverse(r.end), Reverse(*pattern)));
    }
    faces.into_iter().map(|(r, _, face)| (r, face)).collect()
}

/// 解析器に、`at` から続く所を渡す。
fn reader<'a>(text: &'a Text) -> impl FnMut(usize, Point) -> &'a str {
    move |at, _| text.chunk_at(at).map_or("", |(chunk, start)| &chunk[at - start..])
}

fn point(at: LineCol) -> Point {
    Point { row: at.line, column: at.col }
}

fn input_edit(c: &Change) -> InputEdit {
    InputEdit {
        start_byte: c.start,
        old_end_byte: c.old_end,
        new_end_byte: c.new_end,
        start_position: point(c.start_at),
        old_end_position: point(c.old_end_at),
        new_end_position: point(c.new_end_at),
    }
}

/// 問い合わせの条件 (`#match?` など) に、節の文字を渡す。
struct Source<'a>(&'a Text);

impl TextProvider<Vec<u8>> for Source<'_> {
    type I = std::iter::Once<Vec<u8>>;

    fn text(&mut self, node: Node<'_>) -> Self::I {
        std::iter::once(self.0.slice(node.byte_range()).into_owned().into_bytes())
    }
}
