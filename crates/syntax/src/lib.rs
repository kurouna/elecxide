//! 構文木から、本文の色の意味 (`Face`) を求める。スレッドも編集器の状態も知らない。

mod grammar;

use std::cmp::Reverse;
use std::ops::{ControlFlow, Range};

use constants::syntax::MATCH_LIMIT;
use editor::Face;
use text::{Change, LineCol, Text};
use tree_sitter::{
    InputEdit, Node, ParseOptions, Parser, Point, QueryCursor, StreamingIterator, TextProvider, Tree,
};

pub use grammar::NAMES as LANGUAGES;
use grammar::{Grammar, Precedence};

/// 1 つの本文の構文木。編集に合わせて差分だけを解析し直す。
pub struct Document {
    parser: Parser,
    grammar: &'static Grammar,
    tree: Option<Tree>,
    text: Text,
}

impl Document {
    /// 色分けできない言語なら `None`。
    pub fn new(language: &str) -> Option<Self> {
        let grammar = grammar::find(language)?;
        let mut parser = Parser::new();
        parser.set_language(&grammar.language).ok()?;
        Some(Self { parser, grammar, tree: None, text: Text::default() })
    }

    /// 本文を新しくする。`changes` は前に渡した本文からの変更で、分からなければ `None` (全部を解析し直す)。
    /// `cancelled` が真を返したら途中でやめて `false`。次に渡す `changes` は、やめた回の続きでよい。
    pub fn update(&mut self, text: Text, changes: Option<&[Change]>, cancelled: &dyn Fn() -> bool) -> bool {
        match (&mut self.tree, changes) {
            (Some(tree), Some(changes)) => changes.iter().for_each(|c| tree.edit(&input_edit(c))),
            _ => self.tree = None,
        }
        self.text = text;
        let mut stop = |_: &tree_sitter::ParseState| {
            if cancelled() { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
        };
        let options = ParseOptions::new().progress_callback(&mut stop);
        let text = &self.text;
        let mut read =
            |at: usize, _: Point| text.chunk_at(at).map_or("", |(chunk, start)| &chunk[at - start..]);
        let parsed = self.parser.parse_with_options(&mut read, self.tree.as_ref(), Some(options));
        match parsed {
            Some(tree) => self.tree = Some(tree),
            None => self.parser.reset(),
        }
        !cancelled()
    }

    /// `range` にかかる色。後のものほど手前。
    pub fn faces(&self, range: Range<usize>) -> Vec<(Range<usize>, Face)> {
        let Some(tree) = &self.tree else { return Vec::new() };
        let mut cursor = QueryCursor::new();
        cursor.set_match_limit(MATCH_LIMIT);
        cursor.set_byte_range(range);
        let mut captures = cursor.captures(&self.grammar.query, tree.root_node(), Source(&self.text));
        let mut faces = Vec::new();
        while let Some((m, index)) = captures.next() {
            let capture = m.captures()[*index];
            if let Some(face) = self.grammar.faces[capture.index as usize] {
                faces.push((capture.node.byte_range(), m.pattern_index, face));
            }
        }
        if self.grammar.precedence == Precedence::First {
            faces.sort_by_key(|(r, pattern, _)| (r.start, Reverse(r.end), Reverse(*pattern)));
        }
        faces.into_iter().map(|(r, _, face)| (r, face)).collect()
    }
}

fn point(at: LineCol) -> Point {
    Point { row: at.line, column: at.col }
}

fn input_edit(c: &Change) -> InputEdit {
    InputEdit {
        start_byte: c.start,
        old_end_byte: c.start + c.old_len,
        new_end_byte: c.start + c.new_len,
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
