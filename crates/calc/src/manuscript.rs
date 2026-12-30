//! 原稿の分量。

use constants::calc::{CHARS_PER_MINUTE, CHARS_PER_SHEET, WORDS_PER_MINUTE};

use crate::format::{counted, grouped};

/// 日本語と見なす、日本語の文字の割合。
const JAPANESE_SHARE: f64 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Manuscript {
    /// 空白と改行を除いた文字の数。
    pub characters: usize,
    /// 空いた行で分けた段落。
    pub paragraphs: usize,
    pub sheets: usize,
    /// 読むのに掛かる時間。日本語は字数、英語は語の数で見積もる。
    pub minutes: usize,
    pub is_japanese: bool,
}

pub fn manuscript(text: &str) -> Manuscript {
    let (mut characters, mut japanese) = (0usize, 0);
    for c in text.chars().filter(|c| !c.is_whitespace()) {
        characters += 1;
        japanese += usize::from(is_japanese(c));
    }
    let is_japanese = japanese as f64 > characters as f64 * JAPANESE_SHARE;
    let mut after_blank = true;
    let mut paragraphs = 0;
    for line in text.lines() {
        let is_blank = line.trim().is_empty();
        paragraphs += usize::from(after_blank && !is_blank);
        after_blank = is_blank;
    }
    let minutes = if is_japanese {
        characters.div_ceil(CHARS_PER_MINUTE)
    } else {
        text.split_whitespace().count().div_ceil(WORDS_PER_MINUTE)
    };
    Manuscript { characters, paragraphs, sheets: characters.div_ceil(CHARS_PER_SHEET), minutes, is_japanese }
}

/// 仮名、漢字、和文の記号、全角の英数字。
fn is_japanese(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ff60}' | '\u{20000}'..='\u{3ffff}')
}

impl std::fmt::Display for Manuscript {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let characters = grouped(self.characters as f64);
        let (sheets, paragraphs) = (counted(self.sheets, "sheet"), counted(self.paragraphs, "paragraph"));
        let (minutes, basis) = (self.minutes, if self.is_japanese { "japanese" } else { "english" });
        write!(
            f,
            "Manuscript: {characters} chars, {sheets} of {CHARS_PER_SHEET}, {paragraphs}, \
             about {} min to read ({basis})",
            grouped(minutes as f64)
        )
    }
}
