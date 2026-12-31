//! 辞書のファイルの中身。
//!
//! Mozc の `user_dictionary_storage.proto` の `UserDictionaryStorage`。書き換えるのは触った辞書だけで、
//! ほかはバイト列のまま書き戻す。

use std::collections::HashSet;

use constants::APP_NAME;
use constants::lexicon::{MAX_DICTIONARIES, MAX_WORDS};

use crate::part::NOUN;
use crate::proto::{Broken, Field, decode, encode, number_of, text_of};
use crate::word::Word;

/// `UserDictionaryStorage` の項目の番号。
const DICTIONARY: u64 = 2;
/// `UserDictionary` の項目の番号。
const ID: u64 = 1;
const NAME: u64 = 3;
const ENTRY: u64 = 4;
/// `Entry` の項目の番号。
const READING: u64 = 1;
const WORD: u64 = 2;
const COMMENT: u64 = 4;
const PART: u64 = 5;

/// 辞書にある語。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 入っている辞書の名前。
    pub dictionary: String,
    pub word: Word,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Storage(Vec<Field>);

fn word_of(fields: &[Field]) -> Word {
    let part = number_of(fields, PART).and_then(|part| part.try_into().ok()).unwrap_or(NOUN);
    let [reading, word, comment] = [READING, WORD, COMMENT].map(|number| text_of(fields, number));
    Word { reading, word, part, comment }
}

fn fields_of(word: &Word) -> Vec<Field> {
    let mut fields = vec![Field::text(READING, &word.reading), Field::text(WORD, &word.word)];
    if !word.comment.is_empty() {
        fields.push(Field::text(COMMENT, &word.comment));
    }
    fields.push(Field::number(PART, word.part as u64));
    fields
}

fn words_in(dictionary: &[Field]) -> Result<Vec<Word>, Broken> {
    let entries = dictionary.iter().filter_map(|f| f.bytes(ENTRY));
    entries.map(|entry| Ok(word_of(&decode(entry)?))).collect()
}

/// 名前から決める、新しい辞書の番号。Mozc は、辞書どうしで違うことだけを求める。
fn id_of(name: &str, taken: &HashSet<u64>) -> u64 {
    // FNV-1a
    let hash = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    let first = name.bytes().fold(0xcbf2_9ce4_8422_2325, hash);
    (0..).map(|n| first.wrapping_add(n)).find(|id| *id != 0 && !taken.contains(id)).unwrap_or(first)
}

impl Storage {
    /// 空なら、語の無い辞書。中の辞書まで読めることを確かめる。
    pub fn read(bytes: &[u8]) -> Result<Self, Broken> {
        let storage = Self(decode(bytes)?);
        storage.entries()?;
        Ok(storage)
    }

    pub fn write(&self) -> Vec<u8> {
        encode(&self.0)
    }

    /// すべての辞書の語。
    pub fn entries(&self) -> Result<Vec<Entry>, Broken> {
        let mut all = Vec::new();
        for dictionary in self.0.iter().filter_map(|f| f.bytes(DICTIONARY)) {
            let fields = decode(dictionary)?;
            let name = text_of(&fields, NAME);
            let words = words_in(&fields)?.into_iter();
            all.extend(words.map(|word| Entry { dictionary: name.clone(), word }));
        }
        Ok(all)
    }

    /// `name` という名前の、最初の辞書。
    fn position(&self, name: &str) -> Option<usize> {
        let is_named = |bytes: &[u8]| decode(bytes).is_ok_and(|fields| text_of(&fields, NAME) == name);
        self.0.iter().position(|f| f.bytes(DICTIONARY).is_some_and(is_named))
    }

    /// 辞書 `name` (無ければ、このアプリの名前のもの) に足し、足した数を返す。同じ語があれば足さない。
    pub(crate) fn add(
        &mut self,
        words: impl IntoIterator<Item = Word>,
        name: Option<&str>,
    ) -> Result<usize, String> {
        let name = name.unwrap_or(APP_NAME);
        self.add_at(self.position(name), words, name)
    }

    /// `at` にある辞書に足す。`None` なら、`name` という名前で作る。
    fn add_at(
        &mut self,
        at: Option<usize>,
        words: impl IntoIterator<Item = Word>,
        name: &str,
    ) -> Result<usize, String> {
        let mut fields = match at.and_then(|at| self.0[at].bytes(DICTIONARY)) {
            Some(bytes) => decode(bytes).map_err(|e| e.to_string())?,
            None => {
                let dictionaries: Vec<_> = self.0.iter().filter_map(|f| f.bytes(DICTIONARY)).collect();
                if dictionaries.len() >= MAX_DICTIONARIES {
                    return Err("There are too many dictionaries to add one".into());
                }
                let ids = dictionaries.iter().filter_map(|d| number_of(&decode(d).ok()?, ID)).collect();
                vec![Field::number(ID, id_of(name, &ids)), Field::text(NAME, name)]
            }
        };
        let old = words_in(&fields).map_err(|e| e.to_string())?;
        let mut seen: HashSet<_> = old.iter().map(identity).collect();
        let new: Vec<_> = words.into_iter().filter(|w| seen.insert(identity(w))).collect();
        if new.is_empty() {
            return Ok(0);
        }
        if seen.len() > MAX_WORDS {
            return Err("The dictionary would have too many words".into());
        }
        fields.extend(new.iter().map(|w| Field::message(ENTRY, &fields_of(w))));
        let dictionary = Field::message(DICTIONARY, &fields);
        match at {
            Some(at) => self.0[at] = dictionary,
            None => self.0.push(dictionary),
        }
        Ok(new.len())
    }

    /// その辞書の、同じ語だけを消す。無ければ偽。
    pub(crate) fn delete(&mut self, entry: &Entry) -> bool {
        self.take(entry).is_some()
    }

    /// 語を消し、あった辞書の場所を返す。同じ名前の辞書がいくつあっても、消すのは初めに見つけた 1 つからだけ。
    fn take(&mut self, entry: &Entry) -> Option<usize> {
        for (at, field) in self.0.iter_mut().enumerate() {
            let Some(Ok(fields)) = field.bytes(DICTIONARY).map(decode) else { continue };
            if text_of(&fields, NAME) == entry.dictionary
                && let Some(rest) = without(&fields, &entry.word)
            {
                *field = Field::message(DICTIONARY, &rest);
                return Some(at);
            }
        }
        None
    }

    /// 同じ辞書の中で書き換える。書き換えた語が別の語と同じになれば、1 つにまとめる。変わらなければ偽。
    pub(crate) fn replace(&mut self, old: &Entry, new: Word) -> Result<bool, String> {
        let entries = self.entries().map_err(|e| e.to_string())?;
        let is_it = |e: &&Entry| e.dictionary == old.dictionary && e.word.is_same(&old.word);
        let now = entries.iter().find(is_it).ok_or("The word is no longer in the dictionary")?;
        if now.word == new {
            return Ok(false);
        }
        // 足してみてから入れ替える。断られても、元の語は残る
        let mut next = self.clone();
        let at = next.take(old);
        // まとめるのは、語のあった辞書の中だけ。同じ名前の、ほかの辞書の語は別のもの
        if let Some(field) = at.map(|at| &mut next.0[at])
            && let Some(Ok(fields)) = field.bytes(DICTIONARY).map(decode)
            && let Some(rest) = without(&fields, &new)
        {
            *field = Field::message(DICTIONARY, &rest);
        }
        next.add_at(at, [new], &old.dictionary)?;
        *self = next;
        Ok(true)
    }
}

/// 辞書の中身から、同じ語を除いたもの。無ければ `None`。
fn without(fields: &[Field], word: &Word) -> Option<Vec<Field>> {
    let is_it = |bytes: &[u8]| decode(bytes).is_ok_and(|fields| word_of(&fields).is_same(word));
    let rest: Vec<_> = fields.iter().filter(|f| !f.bytes(ENTRY).is_some_and(is_it)).cloned().collect();
    (rest.len() < fields.len()).then_some(rest)
}

fn identity(word: &Word) -> (String, String, usize) {
    let (reading, word, part) = word.identity();
    (reading.to_owned(), word.to_owned(), part)
}
