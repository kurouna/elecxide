//! 今書いている文字。段落か見出し、または書かれたとおりに見せるもの。

use std::rc::Rc;

use document::Content;
use style::Face;

use crate::element::LASTING;
use crate::phrase::{Open, Phrase, is_space};

const FACES: [Face; 4] = [Face::Strong, Face::Emphasis, Face::Strike, Face::Code];

/// 今の所の文字に付く飾り。
#[derive(Clone, Default)]
pub struct Look {
    /// `LASTING` ごとの、開いている数。
    lasting: [usize; LASTING.len()],
    /// `FACES` ごとの、開いている要素の数。
    held: [usize; FACES.len()],
    link: Option<Rc<str>>,
}

impl Look {
    fn has(&self, face: usize) -> bool {
        let is_lasting = |((_, f), count): (&(&str, Face), &usize)| *f == FACES[face] && *count > 0;
        self.held[face] > 0 || LASTING.iter().zip(&self.lasting).any(is_lasting)
    }
}

/// 書いている途中の `Phrase` で始めてある飾り。
#[derive(Default)]
struct Opened {
    faces: [Option<Open>; FACES.len()],
    link: Option<Open>,
}

/// 書かれたとおりに見せるもの。
struct Raw {
    line: usize,
    language: String,
    text: String,
    /// まだ何も読んでいない。
    is_fresh: bool,
}

pub struct Words {
    look: Look,
    /// 開いている見出しの段階。
    headings: Vec<usize>,
    phrase: Option<Phrase>,
    opened: Opened,
    /// 始まったがまだ文字の無い、段落か見出しの行。
    begun: Option<usize>,
    code: Option<Raw>,
    /// 段落をまたぐリンクの行き先を、あと何バイト写してよいか。ふつうの文書は、元の大きさを超えない。
    link_bytes: usize,
}

impl Words {
    pub fn new(link_bytes: usize) -> Self {
        Self {
            look: Look::default(),
            headings: Vec::new(),
            phrase: None,
            opened: Opened::default(),
            begun: None,
            code: None,
            link_bytes,
        }
    }

    /// 開いた要素の残したものが無い。閉じ忘れた `LASTING` とリンクは、残ってよい。
    pub fn is_closed(&self) -> bool {
        self.is_empty() && self.headings.is_empty() && self.look.held.iter().all(|count| *count == 0)
    }

    pub fn is_code(&self) -> bool {
        self.code.is_some()
    }

    /// 書いている途中の文字が無い。
    pub fn is_empty(&self) -> bool {
        self.phrase.is_none() && self.code.is_none()
    }

    // --- 文字を足す ---

    /// 本文に書かれた文字。
    pub fn text(&mut self, text: &str, line: usize) {
        if let Some(code) = &mut self.code {
            // 始まりのタグの直後の改行は、書く人が折っただけのもの
            let text = if code.is_fresh { text.strip_prefix('\n').unwrap_or(text) } else { text };
            code.is_fresh = false;
            code.text.push_str(text);
        } else if text.chars().all(is_space) {
            self.phrase.iter_mut().for_each(|phrase| phrase.flow(text));
        } else {
            self.decorated(line).flow(text);
        }
    }

    /// 書かれていない文字を足す。
    pub fn say(&mut self, words: &str, line: usize) {
        match &mut self.code {
            Some(code) => code.text.push_str(words),
            None => self.decorated(line).flow(words),
        }
    }

    pub fn space(&mut self) {
        match &mut self.code {
            Some(code) => code.text.push(' '),
            None => self.phrase.iter_mut().for_each(|phrase| phrase.space(false)),
        }
    }

    pub fn break_line(&mut self) {
        match &mut self.code {
            Some(code) => code.text.push('\n'),
            None => self.phrase.iter_mut().for_each(Phrase::break_line),
        }
    }

    pub fn image(&mut self, source: Option<String>, label: &str, line: usize) {
        match source {
            Some(source) if self.code.is_none() => self.decorated(line).image(source, label),
            _ if !label.trim().is_empty() => self.say(label, line),
            _ => {}
        }
    }

    /// 書いている途中の文字。今の飾りを始めてある。
    fn decorated(&mut self, line: usize) -> &mut Phrase {
        let line = self.begun.take().unwrap_or(line);
        let phrase = self.phrase.get_or_insert_with(|| Phrase::new(line));
        if let Some(to) = &self.look.link
            && self.opened.link.is_none()
            && let Some(left) = self.link_bytes.checked_sub(to.len())
        {
            self.link_bytes = left;
            self.opened.link = Some(phrase.begin_link(to.to_string()));
        }
        for (i, open) in self.opened.faces.iter_mut().enumerate() {
            if open.is_none() && self.look.has(i) {
                *open = Some(phrase.begin(FACES[i]));
            }
        }
        phrase
    }

    // --- 飾り ---

    /// 付かなくなった飾りを終える。
    fn undecorate(&mut self) {
        let Some(phrase) = &mut self.phrase else { return };
        for (i, open) in self.opened.faces.iter_mut().enumerate() {
            if !self.look.has(i) {
                open.take().into_iter().for_each(|open| phrase.end(open));
            }
        }
    }

    /// 飾る要素が、1 つ始まったか終わった。
    pub fn hold(&mut self, face: Face, is_start: bool) {
        for (_, held) in FACES.iter().zip(&mut self.look.held).filter(|(f, _)| **f == face) {
            step(held, is_start);
        }
        self.undecorate();
    }

    /// `LASTING` の要素が、1 つ始まったか終わった。
    pub fn last(&mut self, lasting: usize, is_start: bool) {
        step(&mut self.look.lasting[lasting], is_start);
        self.undecorate();
    }

    pub fn is_lasting(&self, lasting: usize) -> bool {
        self.look.lasting[lasting] > 0
    }

    pub fn link(&mut self, link: Option<Rc<str>>) {
        if let Some((phrase, open)) = self.phrase.as_mut().zip(self.opened.link.take()) {
            phrase.end(open);
        }
        self.look.link = link;
    }

    pub fn is_in_link(&self) -> bool {
        self.look.link.is_some()
    }

    pub fn look(&self) -> Look {
        self.look.clone()
    }

    /// 途中の文字が無いときに、前の飾りへ戻す。
    pub fn restore(&mut self, look: Look) {
        self.look = look;
    }

    // --- 始まりと終わり ---

    pub fn begin_paragraph(&mut self, line: usize) {
        self.begun = Some(line);
    }

    pub fn begin_heading(&mut self, level: usize, line: usize) {
        self.begun = Some(line);
        self.headings.push(level);
    }

    pub fn end_heading(&mut self) {
        self.headings.pop();
    }

    /// もう始まっていれば、何もせず `false`。
    pub fn begin_code(&mut self, line: usize) -> bool {
        let is_new = self.code.is_none();
        let new = || Raw { line, language: String::new(), text: String::new(), is_fresh: true };
        self.code.get_or_insert_with(new);
        is_new
    }

    /// まだ言語の分からないコードなら、尋ねて決める。
    pub fn name_code(&mut self, language: impl FnOnce() -> String) {
        if let Some(code) = self.code.as_mut().filter(|code| code.language.is_empty()) {
            code.language = language();
        }
    }

    pub fn end_code(&mut self) -> Option<(usize, Content)> {
        let Raw { line, language, mut text, .. } = self.code.take()?;
        if text.ends_with('\n') {
            text.pop();
        }
        (!text.trim().is_empty()).then_some((line, Content::Code { language, text, spans: Vec::new() }))
    }

    /// 段落の終わり。書いていた文字を、段落か見出しにする。
    pub fn end_paragraph(&mut self) -> Option<(usize, Content)> {
        self.begun = None;
        if let Some(code) = &mut self.code {
            if !code.text.is_empty() && !code.text.ends_with('\n') {
                code.text.push('\n');
            }
            return None;
        }
        let mut phrase = self.phrase.take()?;
        let Opened { faces, link } = std::mem::take(&mut self.opened);
        faces.into_iter().chain([link]).flatten().for_each(|open| phrase.end(open));
        let line = phrase.line;
        let content = match (phrase.contents()?, self.headings.last()) {
            (Content::Paragraph(text), Some(level)) => Content::Heading { level: *level, text },
            (content, _) => content,
        };
        Some((line, content))
    }
}

fn step(count: &mut usize, is_start: bool) {
    *count = if is_start { *count + 1 } else { count.saturating_sub(1) };
}
