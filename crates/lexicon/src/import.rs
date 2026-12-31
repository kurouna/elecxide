//! 1 行に 1 語を書いたファイル。Microsoft IME の「テキストファイルで出力」も読める。

use crate::part::{NOUN, Named, part_of};
use crate::word::Word;

/// 読んだもの。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub words: Vec<Word>,
    /// 知らない品詞。その語は名詞にした。
    pub unknown: Vec<String>,
    /// 読めなかった行の数。
    pub invalid: usize,
    /// Mozc に当たる品詞が無いので除いた数と、その品詞。
    pub skipped: usize,
    pub skipped_parts: Vec<String>,
}

/// 「よみ、語、品詞、コメント」をタブで区切った行を読む。品詞とコメントは無くてよい。
///
/// `!` の行は Microsoft IME の、`#` の行は Mozc の見出し。`#` の後がタブなら、`#` がよみの語。
pub fn import(text: &str) -> Imported {
    let mut read = Imported::default();
    let note = |names: &mut Vec<String>, name: &str| {
        if !names.iter().any(|n| n == name) {
            names.push(name.to_owned());
        }
    };
    for line in text.trim_start_matches('\u{feff}').split(['\n', '\r']) {
        let is_comment = line.starts_with('!') || line.starts_with('#') && !line.starts_with("#\t");
        if line.trim().is_empty() || is_comment {
            continue;
        }
        let mut columns = line.split('\t').map(|column| column.trim().to_owned());
        let mut next = || columns.next().unwrap_or_default();
        let (reading, word, name, comment) = (next(), next(), next(), next());
        let part = if name.is_empty() { Named::Part(NOUN) } else { part_of(&name) };
        let number = if let Named::Part(part) = part { part } else { NOUN };
        let Ok(word) = (Word { reading, word, part: number, comment }).checked() else {
            read.invalid += 1;
            continue;
        };
        match part {
            Named::Part(_) => {}
            Named::Unknown => note(&mut read.unknown, &name),
            Named::Missing => {
                read.skipped += 1;
                note(&mut read.skipped_parts, &name);
                continue;
            }
        }
        read.words.push(word);
    }
    read
}
