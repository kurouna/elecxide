//! 語と、その確かめ。

use constants::lexicon::MAX_BYTES;
use text::hiragana;

use crate::part::PARTS;

/// 登録する語。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub reading: String,
    pub word: String,
    /// `PARTS` の番号。
    pub part: usize,
    pub comment: String,
}

impl Word {
    /// よみをそろえ、Mozc が受けるものかを確かめる。
    pub fn checked(self) -> Result<Self, String> {
        let trimmed = |s: String| s.trim().to_owned();
        let reading = normalize_reading(&self.reading)?;
        let new = Self { reading, word: trimmed(self.word), part: self.part, comment: trimmed(self.comment) };
        if new.word.is_empty() {
            return Err("The word is empty".into());
        }
        for (name, text) in [("word", &new.word), ("comment", &new.comment)] {
            if text.chars().any(|c| c.is_ascii_control()) {
                return Err(format!("The {name} contains a tab, a line break or a control character"));
            }
            if text.len() > MAX_BYTES {
                return Err(format!("The {name} is too long"));
            }
        }
        if new.part >= PARTS.len() {
            return Err("Unknown part of speech".into());
        }
        Ok(new)
    }

    /// よみと語と品詞が同じなら、同じ語とみなす。
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        self.identity() == other.identity()
    }

    pub(crate) fn identity(&self) -> (&str, &str, usize) {
        (&self.reading, &self.word, self.part)
    }
}

/// カタカナはひらがなに、全角の英数字と記号は半角にそろえる。Mozc が受けないよみは、わけを返す。
pub fn normalize_reading(typed: &str) -> Result<String, String> {
    let narrow = |c: char| match c {
        '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        _ => hiragana(c),
    };
    let reading: String = typed.trim().chars().map(narrow).collect();
    let is_known = |c: char| {
        c.is_ascii_graphic()
            || matches!(c, 'ぁ'..='ゖ' | '゛' | '゜' | '・' | 'ー' | '、' | '。' | '「'..='』' | '〜')
    };
    if reading.is_empty() {
        return Err("The reading is empty".into());
    }
    if !reading.chars().all(is_known) {
        return Err("The reading must be hiragana (or ASCII letters and symbols)".into());
    }
    if reading.len() > MAX_BYTES {
        return Err("The reading is too long".into());
    }
    Ok(reading)
}
