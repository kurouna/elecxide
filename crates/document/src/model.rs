//! 文書の木。元が何の書式だったかは残らない。

use std::ops::Range;
use std::sync::Arc;

use constants::preview::ITEM_MARKS;
use style::Face;

use crate::Picture;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// 元の本文の、0 から始まる行。元の本文と一緒に送るのに使う。
    pub line: usize,
    /// 文書の中のリンクの行き先になる名前。1 つに限ると、2 つ目のために木を深くすることになる。
    pub ids: Vec<String>,
    pub content: Content,
}

impl Block {
    pub fn new(line: usize, content: Content) -> Self {
        Self { line, ids: Vec::new(), content }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Heading {
        /// 1 から 6。
        level: usize,
        text: Rich,
    },
    Paragraph(Rich),
    Code {
        /// 空なら、書いていない。
        language: String,
        /// 終わりの改行を除いたもの。
        text: String,
        spans: Vec<(Range<usize>, Face)>,
    },
    Quote(Vec<Block>),
    List {
        /// 番号を付けるなら、最初の番号。
        first: Option<u64>,
        /// 項目の間を空ける。
        is_loose: bool,
        items: Vec<Item>,
    },
    Table {
        columns: Vec<Align>,
        /// 先頭が見出し。
        rows: Vec<TableRow>,
    },
    /// 画像だけの段落。
    Figure {
        /// 書かれたままの、画像のある所。
        images: Vec<String>,
        /// 画像を見せられないときの文字。
        text: Rich,
    },
    Picture(Arc<Picture>),
    /// うまく見せられなかった理由。
    Notice(String),
    /// 1 つのものを分けて見せる。
    Group(Vec<Block>),
    Rule,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub line: usize,
    /// 済んだかを示す四角。
    pub check: Option<bool>,
    pub blocks: Vec<Block>,
}

impl Item {
    /// 項目の頭に置く印。後ろの空白まで。`number` は番号を付けるときの番号、`depth` は外にある並びの数。
    pub fn mark(&self, number: Option<u64>, depth: usize) -> String {
        match (self.check, number) {
            (Some(true), _) => "☑ ".into(),
            (Some(false), _) => "☐ ".into(),
            (None, Some(number)) => format!("{number}. "),
            (None, None) => format!("{} ", ITEM_MARKS[depth.min(ITEM_MARKS.len() - 1)]),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TableRow {
    pub line: usize,
    pub cells: Vec<Rich>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// 飾りとリンクのある文字。改行は、書いた人が折った所。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rich {
    pub text: String,
    /// 後のものほど手前。
    pub spans: Vec<(Range<usize>, Face)>,
    /// リンクと、その行き先。
    pub links: Vec<(Range<usize>, String)>,
}

impl Rich {
    pub fn plain(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }

    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// 後ろに続ける。
    pub fn append(&mut self, more: &Self) {
        let start = self.text.len();
        let shift = |at: &Range<usize>| start + at.start..start + at.end;
        self.text.push_str(&more.text);
        self.spans.extend(more.spans.iter().map(|(at, face)| (shift(at), *face)));
        self.links.extend(more.links.iter().map(|(at, to)| (shift(at), to.clone())));
    }
}

impl Document {
    /// どの深さのかたまりも、前から順に、中のものから渡す。
    pub fn each_block(&mut self, visit: &mut dyn FnMut(&mut Block)) {
        each(&mut self.blocks, visit);
    }
}

fn each(blocks: &mut [Block], visit: &mut dyn FnMut(&mut Block)) {
    for block in blocks {
        match &mut block.content {
            Content::Quote(blocks) | Content::Group(blocks) => each(blocks, visit),
            Content::List { items, .. } => items.iter_mut().for_each(|item| each(&mut item.blocks, visit)),
            Content::Heading { .. }
            | Content::Paragraph(_)
            | Content::Code { .. }
            | Content::Table { .. }
            | Content::Figure { .. }
            | Content::Picture(_)
            | Content::Notice(_)
            | Content::Rule => {}
        }
        visit(block);
    }
}
