//! 1 つの段落か見出しか欄の中の、飾りとリンクのある文字。

use document::{Content, Rich};
use html::{Open, Phrase};
use style::Face;

use crate::mixed::{self, Piece};

/// 組み立てている途中の文字。飾りは、後に始めたものから閉じる。
pub struct Inline {
    phrase: Phrase,
    open: Vec<Open>,
}

impl Inline {
    pub fn new(line: usize) -> Self {
        Self { phrase: Phrase::new(line), open: Vec::new() }
    }

    /// 元の本文の行。
    pub fn line(&self) -> usize {
        self.phrase.line
    }

    /// `&#13;` のように番号で書くと、本文の改行をそろえた後にも CR が出てくる。
    pub fn text(&mut self, text: &str) {
        if text.contains('\r') {
            self.phrase.text(&text::normalize_newlines(text.to_owned()));
        } else {
            self.phrase.text(text);
        }
    }

    pub fn code(&mut self, code: &str) {
        self.begin(Face::Code);
        self.text(code);
        self.end();
    }

    pub fn link(&mut self, text: &str, to: String) {
        self.begin_link(to);
        self.text(text);
        self.end();
    }

    /// 書いた人が折っただけの所。日本語の間には、空白を入れない。
    pub fn soft_break(&mut self) {
        self.phrase.space(true);
    }

    pub fn hard_break(&mut self) {
        self.phrase.break_line();
    }

    pub fn begin(&mut self, face: Face) {
        let open = self.phrase.begin(face);
        self.open.push(open);
    }

    pub fn begin_link(&mut self, to: String) {
        let open = self.phrase.begin_link(to);
        self.open.push(open);
    }

    pub fn begin_image(&mut self, source: String) {
        let open = self.phrase.begin_image(source);
        self.open.push(open);
    }

    /// 最後に始めた飾りを閉じる。
    pub fn end(&mut self) {
        if let Some(open) = self.open.pop() {
            self.phrase.end(open);
        }
    }

    /// 文の途中の HTML。段落は分けない。
    pub fn html(&mut self, html: &str) {
        for piece in mixed::pieces(html) {
            match piece {
                Piece::Text(text) => self.text(&text),
                piece => self.piece(piece),
            }
        }
    }

    /// HTML のかたまりの中身。
    pub fn piece(&mut self, piece: Piece<'_>) {
        match piece {
            Piece::Text(text) => self.phrase.flow(&text),
            Piece::Line => self.hard_break(),
            Piece::Image { source, label } => self.phrase.image(source, &label),
            Piece::Block => {}
        }
    }

    /// 閉じ忘れを閉じる。
    fn closed(mut self) -> Phrase {
        while !self.open.is_empty() {
            self.end();
        }
        self.phrase
    }

    /// 見出しの、画像を除いた文字と、見せる文字。
    pub fn heading(self) -> (String, Rich) {
        let phrase = self.closed();
        (phrase.words(), phrase.rich())
    }

    pub fn rich(self) -> Rich {
        self.closed().rich()
    }

    pub fn contents(self) -> Option<Content> {
        self.closed().contents()
    }
}
