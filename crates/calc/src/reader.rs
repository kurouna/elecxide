//! 全角で書かれた数や記号を、半角と同じに読む。元の文字列は変えないので、位置がずれない。

fn normalize(c: char) -> char {
    match c {
        '\u{ff01}'..='\u{ff5e}' => char::from((u32::from(c) - 0xff00 + 0x20) as u8),
        '\u{3000}' => ' ',
        '、' => ',',
        '×' | '・' => '*',
        '÷' => '/',
        // 長音 (ー) とダッシュ (―) は、文章に多いので負号と読まない
        '\u{2212}' => '-',
        _ => c,
    }
}

/// 前から 1 文字ずつ読む。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reader<'a> {
    text: &'a str,
    pub at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { text, at: 0 }
    }

    pub fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next().map(normalize)
    }

    /// すぐ前の文字から、頭へ向かって。
    pub fn before(&self) -> impl Iterator<Item = char> + use<'a> {
        self.text[..self.at].chars().rev().map(normalize)
    }

    pub fn bump(&mut self) -> Option<char> {
        let c = self.text[self.at..].chars().next()?;
        self.at += c.len_utf8();
        Some(normalize(c))
    }

    pub fn eat(&mut self, accepts: impl Fn(char) -> bool) -> Option<char> {
        self.peek().filter(|c| accepts(*c))?;
        self.bump()
    }

    /// 読み飛ばした文字の数。
    pub fn skip(&mut self, accepts: impl Fn(char) -> bool) -> usize {
        std::iter::from_fn(|| self.eat(&accepts)).count()
    }

    /// `start` から今の位置まで。
    pub fn since(&self, start: usize) -> String {
        self.text[start..self.at].chars().map(normalize).collect()
    }
}

pub(crate) fn normalized(text: &str) -> String {
    text.chars().map(normalize).collect()
}

/// 名前に使う文字。
pub(crate) fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// 名前の頭になる文字。
pub(crate) fn is_word_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

pub(crate) fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}
