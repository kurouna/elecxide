//! 1 つの段落か見出しか欄の中の、飾りとリンクのある文字。

use document::{Content, Rich};
use style::Face;

use crate::html::{self, Piece};

/// まだ閉じていない飾り。
enum Open {
    Face(usize, Face),
    Link(usize, String),
    Image(usize, String),
}

/// 組み立てている途中の文字。
pub struct Inline {
    /// 元の本文の行。
    pub line: usize,
    rich: Rich,
    open: Vec<Open>,
    images: Vec<Image>,
}

struct Image {
    /// 本文の中の、代わりの文字。
    start: usize,
    end: usize,
    source: String,
}

impl Inline {
    pub fn new(line: usize) -> Self {
        Self { line, rich: Rich::default(), open: Vec::new(), images: Vec::new() }
    }

    pub fn text(&mut self, text: &str) {
        self.rich.text.push_str(text);
    }

    /// 前の文字と、空白で分けて足す。
    pub fn words(&mut self, words: &str) {
        if !self.rich.text.is_empty() {
            self.text(" ");
        }
        self.text(words);
    }

    pub fn code(&mut self, code: &str) {
        let start = self.rich.text.len();
        self.text(code);
        self.rich.spans.push((start..self.rich.text.len(), Face::Code));
    }

    pub fn link(&mut self, text: &str, to: String) {
        self.begin_link(to);
        self.text(text);
        self.end();
    }

    /// 書いた人が折っただけの所。日本語の間には、空白を入れない。
    pub fn soft_break(&mut self, next: Option<char>) {
        let before = self.rich.text.chars().next_back();
        let is_joined = [before, next].iter().all(|c| c.is_some_and(text::joins_without_space));
        if !is_joined {
            self.text(" ");
        }
    }

    pub fn hard_break(&mut self) {
        self.text("\n");
    }

    pub fn begin(&mut self, face: Face) {
        self.open.push(Open::Face(self.rich.text.len(), face));
    }

    pub fn begin_link(&mut self, to: String) {
        self.open.push(Open::Link(self.rich.text.len(), to));
    }

    pub fn begin_image(&mut self, source: String) {
        self.open.push(Open::Image(self.rich.text.len(), source));
    }

    /// 最後に始めた飾りを閉じる。
    pub fn end(&mut self) {
        let end = self.rich.text.len();
        match self.open.pop() {
            // 外側の飾りは後で閉じるので、内側より手前に来ないよう前に入れる
            Some(Open::Face(start, face)) if start < end => self.rich.spans.insert(0, (start..end, face)),
            Some(Open::Link(start, to)) if start < end => {
                self.rich.spans.insert(0, (start..end, Face::Link));
                self.rich.links.push((start..end, to));
            }
            Some(Open::Image(start, source)) => {
                if start == end {
                    self.text(&name_of(&source));
                }
                self.images.push(Image { start, end: self.rich.text.len(), source });
            }
            _ => {}
        }
    }

    pub fn html(&mut self, html: &str) {
        for piece in html::pieces(html) {
            match piece {
                Piece::Text(text) => self.text(&text),
                Piece::Break if html.trim_start().to_ascii_lowercase().starts_with("<br") => {
                    self.hard_break()
                }
                Piece::Break => {}
                Piece::Image { source, label } => {
                    self.begin_image(source);
                    self.text(&label);
                    self.end();
                }
            }
        }
    }

    /// 閉じ忘れを閉じた文字。画像は、代わりの文字にリンクを付ける。
    pub fn rich(mut self) -> Rich {
        while !self.open.is_empty() {
            self.end();
        }
        for image in self.images {
            let at = image.start..image.end;
            let is_linked =
                self.rich.links.iter().any(|(link, _)| link.start <= at.start && at.end <= link.end);
            if !is_linked {
                self.rich.spans.push((at.clone(), Face::Link));
                self.rich.links.push((at, image.source));
            }
        }
        self.rich.links.sort_by_key(|(at, _)| at.start);
        self.rich
    }

    /// 段落の中身。画像だけの段落なら、その画像。空なら何も無い。
    pub fn contents(self) -> Vec<Content> {
        let mut covered = 0;
        let mut is_only_images = !self.images.is_empty() && self.rich.links.is_empty();
        for image in &self.images {
            is_only_images &= self.rich.text[covered..image.start].trim().is_empty();
            covered = image.end;
        }
        if is_only_images && self.rich.text[covered..].trim().is_empty() {
            let figure = |image: &Image| Content::Figure {
                source: image.source.clone(),
                label: self.rich.text[image.start..image.end].to_owned(),
            };
            return self.images.iter().map(figure).collect();
        }
        let rich = self.rich();
        if rich.is_blank() { Vec::new() } else { vec![Content::Paragraph(rich)] }
    }
}

fn name_of(source: &str) -> String {
    source.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or("image").to_owned()
}
