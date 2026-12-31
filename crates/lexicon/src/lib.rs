//! Mozc のユーザー辞書 (`user_dictionary.db`)。中身を読み、足し、消す。ファイルにも変換エンジンにも触らない。
//!
//! 知らない項目は、読んだまま書き戻す。Mozc の版が上がって項目が増えても、壊さない。

mod import;
mod part;
mod proto;
mod storage;
mod word;

use std::path::PathBuf;

pub use import::{Imported, import};
pub use part::{NOUN, Named, PARTS, part_named, part_of};
pub use proto::Broken;
pub use storage::{Entry, Storage};
pub use word::{Word, normalize_reading};

/// 辞書にしてほしいこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    List,
    Add(Word),
    /// 同じ辞書の中で書き換える。
    Replace(Entry, Word),
    Delete(Entry),
    /// 1 行に 1 語を書いたファイルから取り込む。
    Import(PathBuf),
}

/// したこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    Listed,
    /// もうあれば、足していない。
    Added {
        word: Word,
        is_new: bool,
    },
    /// 前と同じなら、変えていない。
    Replaced {
        old: Entry,
        new: Word,
        is_new: bool,
    },
    /// もう無ければ、消していない。
    Deleted {
        entry: Entry,
        was_there: bool,
    },
    Imported {
        added: usize,
        /// もうあったので、足さなかった数。
        existing: usize,
        /// 読めなかった行の数。
        invalid: usize,
        /// Mozc の知らない品詞。名詞として足した。
        unknown: Vec<String>,
        /// Mozc に当たる品詞が無いので、足さなかった数と、その品詞。
        skipped: usize,
        skipped_parts: Vec<String>,
    },
}

impl Done {
    /// 辞書が変わった。
    pub fn is_change(&self) -> bool {
        match self {
            Self::Listed => false,
            Self::Added { is_new, .. } | Self::Replaced { is_new, .. } => *is_new,
            Self::Deleted { was_there, .. } => *was_there,
            Self::Imported { added, .. } => *added > 0,
        }
    }
}

/// 頼みの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub done: Done,
    /// 済んだ後の、すべての語。
    pub entries: Vec<Entry>,
}

impl Storage {
    /// 頼まれたことをする。`read` は、取り込むファイルを読む。断るときは、何も変えていない。
    pub fn carry_out(
        &mut self,
        order: Order,
        read: impl FnOnce(PathBuf) -> Result<String, String>,
    ) -> Result<Done, String> {
        Ok(match order {
            Order::List => Done::Listed,
            Order::Add(word) => {
                let word = word.checked()?;
                Done::Added { is_new: self.add([word.clone()], None)? > 0, word }
            }
            Order::Replace(old, new) => {
                let new = new.checked()?;
                Done::Replaced { is_new: self.replace(&old, new.clone())?, old, new }
            }
            Order::Delete(entry) => Done::Deleted { was_there: self.delete(&entry), entry },
            Order::Import(path) => {
                let shown = path.display().to_string();
                let read = import(&read(path)?);
                let Imported { words, unknown, invalid, skipped, skipped_parts } = read;
                if words.is_empty() {
                    let why = match skipped {
                        0 => String::new(),
                        n => format!(" ({n} with a part of speech Mozc does not have)"),
                    };
                    return Err(format!("No words to import in {shown}{why}"));
                }
                let all = words.len();
                let added = self.add(words, None)?;
                Done::Imported { added, existing: all - added, invalid, unknown, skipped, skipped_parts }
            }
        })
    }
}
