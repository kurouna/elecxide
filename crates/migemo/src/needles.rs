//! 問いを読み、探す言葉を作る。

use std::collections::HashSet;

use constants::migemo::{
    MAX_CANDIDATE_CHARS, MAX_CANDIDATES, MAX_NEEDLES, MAX_QUERY, MAX_SEGMENTS, MIN_KANA,
};
use text::katakana;

use crate::romaji::{Reading, completions, read};

/// 変換した文節。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// 読み (ひらがな)。
    pub reading: String,
    pub candidates: Vec<String>,
}

/// 読めた問い。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    typed: String,
    is_kana: bool,
    readings: Vec<Reading>,
}

/// かなか漢字。
pub fn is_japanese(c: char) -> bool {
    matches!(c, 'ぁ'..='ゖ' | 'ァ'..='ヺ' | 'ー' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

/// 本文にありえて、探すのに使える言葉。
fn is_usable(word: &str) -> bool {
    let is_break = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
    !word.is_empty() && word.chars().count() <= MAX_CANDIDATE_CHARS && !word.contains(is_break)
}

fn to_katakana(kana: &str) -> String {
    kana.chars().map(katakana).collect()
}

impl Query {
    /// 小文字のローマ字か、ひらがな。ほかのものは、ふつうに探す。
    pub fn read(typed: &str) -> Option<Self> {
        if typed.chars().count() > MAX_QUERY {
            return None;
        }
        let is_kana = !typed.is_empty() && typed.chars().all(|c| matches!(c, 'ぁ'..='ゖ' | 'ー'));
        let is_romaji = typed.starts_with(|c: char| c.is_ascii_lowercase())
            && typed.chars().all(|c| c.is_ascii_lowercase() || matches!(c, '\'' | '-'));
        let readings = match () {
            () if is_kana => vec![Reading { kana: typed.to_owned(), pending: String::new() }],
            () if is_romaji => read(typed),
            () => Vec::new(),
        };
        (!readings.is_empty()).then(|| Self { typed: typed.to_owned(), is_kana, readings })
    }

    /// ひらがなで打たれた。
    pub fn is_kana(&self) -> bool {
        self.is_kana
    }

    /// 変換の候補を引くための、打つ文字。短すぎれば `None`。
    ///
    /// 終わりの、読みの決まらないローマ字は落とす。終わりの `n` は、変換すれば「ん」になる。
    pub fn key(&self) -> Option<String> {
        if self.is_kana {
            return (self.typed.chars().count() >= MIN_KANA).then(|| self.typed.clone());
        }
        let heads = (1..=self.typed.len()).rev().map(|len| &self.typed[..len]);
        let settled = heads.filter_map(|head| {
            let readings = read(head);
            let is_settled = readings.iter().all(|r| matches!(r.pending.as_str(), "" | "n"));
            Some((head, readings.into_iter().next().filter(|_| is_settled)?))
        });
        let (head, reading) = settled.into_iter().next()?;
        if reading.kana.chars().count() + reading.pending.len() < MIN_KANA {
            return None;
        }
        let key = spelled(head);
        (key.len() <= MAX_QUERY).then_some(key)
    }

    /// 探す言葉。長いものから並べる。`segments` は、[`Query::key`] で引いた候補。まだなら空でよい。
    pub fn needles(&self, segments: &[Segment]) -> Vec<String> {
        let whole: Vec<String> = self.readings.iter().flat_map(readings_of).collect();
        let mut all = vec![self.typed.clone()];
        all.extend(whole.iter().flat_map(|kana| [kana.clone(), to_katakana(kana)]));
        // 文節の後ろに、文節の覆わなかった読みを付ける。読みが食い違えば、候補は使わない
        let segments = &segments[..segments.len().min(MAX_SEGMENTS)];
        let covered: String = segments.iter().map(|s| s.reading.as_str()).collect();
        let tails: Vec<_> = whole.iter().filter_map(|kana| kana.strip_prefix(&covered)).collect();
        // 頭が同じなら、短いほうが長いほうの分も見つける
        let is_least = |tail: &&&str| !tails.iter().any(|t| t != *tail && tail.starts_with(t));
        let tails: Vec<_> = tails.iter().filter(is_least).copied().collect();
        if !segments.is_empty() && !tails.is_empty() {
            let heads = combinations(segments, tails.len());
            all.extend(heads.iter().flat_map(|head| tails.iter().map(move |tail| format!("{head}{tail}"))));
        }
        let mut seen = HashSet::new();
        all.retain(|word| is_usable(word) && seen.insert(word.clone()));
        all.truncate(MAX_NEEDLES);
        all.sort_by_key(|word| std::cmp::Reverse(word.chars().count()));
        all
    }
}

/// Mozc の読むつづりに直す。
///
/// Mozc は `nn` で「ん」を決めるので、`onna` は「おんあ」になる。`n'` も、`b` と `p` の前の `m` も「ん」と読まない。
fn spelled(typed: &str) -> String {
    let mut out = String::new();
    let mut rest = typed;
    while let Some(first) = rest.chars().next() {
        let (taken, sent) = match rest.as_bytes() {
            // 2 つ目の `n` は、次の音の頭でもある
            [b'n', b'n', b'a' | b'i' | b'u' | b'e' | b'o' | b'y', ..] => (1, "nn"),
            [b'n', b'n' | b'\'', ..] => (2, "nn"),
            [b'm', b'b' | b'p', ..] => (1, "n"),
            [b'\'', ..] => (1, ""),
            _ => (first.len_utf8(), &rest[..first.len_utf8()]),
        };
        out.push_str(sent);
        rest = &rest[taken..];
    }
    out
}

/// 終わりの決まらないローマ字に、続きうるかなを付ける。
fn readings_of(reading: &Reading) -> Vec<String> {
    match reading.pending.as_str() {
        "" => vec![reading.kana.clone()],
        pending => completions(pending).iter().map(|more| format!("{}{more}", reading.kana)).collect(),
    }
}

/// 文節ごとの言葉をつないだもの。数が上限に収まるよう、どの文節の候補も同じだけ減らす。読みは必ず残す。
fn combinations(segments: &[Segment], tails: usize) -> Vec<String> {
    let fits = |n: &usize| (n + 2).pow(segments.len() as u32) * tails <= MAX_NEEDLES;
    let most = (0..=MAX_CANDIDATES).rev().find(fits).unwrap_or(0);
    segments.iter().fold(vec![String::new()], |heads, segment| {
        let candidates = segment.candidates.iter().filter(|word| is_usable(word)).take(most).cloned();
        let mut words: Vec<String> = Vec::new();
        for word in candidates.chain([segment.reading.clone(), to_katakana(&segment.reading)]) {
            if !words.contains(&word) {
                words.push(word);
            }
        }
        heads.iter().flat_map(|head| words.iter().map(move |word| format!("{head}{word}"))).collect()
    })
}
