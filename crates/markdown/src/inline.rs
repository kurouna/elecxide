//! 1 つの段落か見出しか欄の中の、飾りとリンクのある文字。

use std::collections::HashMap;

use document::{Content, Rich};
use html::{Open, Phrase, Tag, Token, Tokens, face_of, mark_of};
use style::Face;

use crate::address;

/// 組み立てている途中の文字。飾りは、後に始めたものから閉じる。
pub struct Inline {
    phrase: Phrase,
    open: Vec<Open>,
    /// HTML で始めた飾りと、それが何番目か。要素の名前で引く。Markdown の飾りと、入れ子がずれていることがある。
    tags: HashMap<String, Vec<(usize, Open)>>,
    begun: usize,
    ids: Vec<String>,
}

impl Inline {
    pub fn new(line: usize) -> Self {
        Self { phrase: Phrase::new(line), open: Vec::new(), tags: HashMap::new(), begun: 0, ids: Vec::new() }
    }

    /// 元の本文の行。
    pub fn line(&self) -> usize {
        self.phrase.line
    }

    pub fn text(&mut self, text: &str) {
        self.phrase.text(text);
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
        for token in Tokens::new(html) {
            match token {
                Token::Text(text) => self.text(&text),
                // 閉じない `<` は、ただの文字
                Token::Unfinished(text) => self.text(text),
                Token::Start(tag) => self.start_tag(&tag),
                Token::End(name) => {
                    if let Some((_, open)) = self.tags.get_mut(&*name).and_then(Vec::pop) {
                        self.phrase.end(open);
                    }
                }
                Token::Raw(_) => {}
            }
        }
    }

    fn start_tag(&mut self, tag: &Tag<'_>) {
        let named = |key| tag.get(key).filter(|value| !value.trim().is_empty());
        let name = named("name").filter(|_| tag.name == "a");
        self.ids.extend(named("id").into_iter().chain(name));
        let open = match &*tag.name {
            "br" => return self.hard_break(),
            "img" => {
                let label = tag.get("alt").unwrap_or_default();
                return match tag.source() {
                    Some(source) => self.phrase.image(source, &label),
                    None => self.phrase.flow(&label),
                };
            }
            "a" => named("href").map(|to| self.phrase.begin_link(to.trim().to_owned())),
            name => {
                mark_of(name).into_iter().for_each(|mark| self.text(mark));
                face_of(name).map(|face| self.phrase.begin(face))
            }
        };
        if let Some(open) = open {
            self.begun += 1;
            self.tags.entry(tag.name.clone().into_owned()).or_default().push((self.begun, open));
        }
    }

    /// 文書の中のリンクが指す名前。
    pub fn take_ids(&mut self) -> Vec<String> {
        std::mem::take(&mut self.ids)
    }

    /// 閉じ忘れを閉じる。
    fn closed(mut self) -> Phrase {
        while !self.open.is_empty() {
            self.end();
        }
        let mut left: Vec<_> = self.tags.drain().flat_map(|(_, open)| open).collect();
        left.sort_unstable_by_key(|(nth, _)| *nth);
        left.into_iter().for_each(|(_, open)| self.phrase.end(open));
        self.phrase
    }

    /// 見出しの、画像を除いた文字と、見せる文字。
    pub fn heading(self) -> (String, Rich) {
        let phrase = self.closed();
        (phrase.words(), linked(phrase.rich()))
    }

    pub fn rich(self) -> Rich {
        linked(self.closed().rich())
    }

    pub fn contents(self) -> Option<Content> {
        self.closed().contents().map(|content| match content {
            Content::Paragraph(text) => Content::Paragraph(linked(text)),
            other => other,
        })
    }
}

fn linked(mut text: Rich) -> Rich {
    address::link(&mut text);
    text
}
