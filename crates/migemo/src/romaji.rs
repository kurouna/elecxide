//! ローマ字をひらがなに読む。
//!
//! 読むのは、日本語入力でふつうに打てる綴り。ヘボン式と訓令式、`f` `v` `th` `dh` `kw` などの行、`x` と `l` の小書き、
//! 同じ子音を重ねた「っ」、「ん」(`nn`、`n'`、子音の前の `n`、`b` と `p` の前の `m`)、`-` の「ー」。

use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use constants::migemo::MAX_READINGS;

/// 1 通りの読み。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Reading {
    pub kana: String,
    /// 終わりの、まだ決まらないローマ字。`kis` の `s`、`hon` の `n`。
    pub pending: String,
}

const VOWELS: [char; 5] = ['a', 'i', 'u', 'e', 'o'];
const SMALL_VOWELS: [&str; 5] = ["ぁ", "ぃ", "ぅ", "ぇ", "ぉ"];
const SMALL_Y: [&str; 5] = ["ゃ", "ぃ", "ゅ", "ぇ", "ょ"];

/// 行の頭の文字と、5 つの母音のかな。
const ROWS: &[(&str, [&str; 5])] = &[
    ("", ["あ", "い", "う", "え", "お"]),
    ("k", ["か", "き", "く", "け", "こ"]),
    ("g", ["が", "ぎ", "ぐ", "げ", "ご"]),
    ("s", ["さ", "し", "す", "せ", "そ"]),
    ("z", ["ざ", "じ", "ず", "ぜ", "ぞ"]),
    ("t", ["た", "ち", "つ", "て", "と"]),
    ("d", ["だ", "ぢ", "づ", "で", "ど"]),
    ("n", ["な", "に", "ぬ", "ね", "の"]),
    ("h", ["は", "ひ", "ふ", "へ", "ほ"]),
    ("b", ["ば", "び", "ぶ", "べ", "ぼ"]),
    ("p", ["ぱ", "ぴ", "ぷ", "ぺ", "ぽ"]),
    ("m", ["ま", "み", "む", "め", "も"]),
    ("r", ["ら", "り", "る", "れ", "ろ"]),
    ("c", ["か", "し", "く", "せ", "こ"]),
    ("y", ["や", "い", "ゆ", "いぇ", "よ"]),
    ("w", ["わ", "うぃ", "う", "うぇ", "を"]),
    ("j", ["じゃ", "じ", "じゅ", "じぇ", "じょ"]),
    ("sh", ["しゃ", "し", "しゅ", "しぇ", "しょ"]),
    ("ch", ["ちゃ", "ち", "ちゅ", "ちぇ", "ちょ"]),
    ("f", ["ふぁ", "ふぃ", "ふ", "ふぇ", "ふぉ"]),
    ("v", ["ゔぁ", "ゔぃ", "ゔ", "ゔぇ", "ゔぉ"]),
    ("ts", ["つぁ", "つぃ", "つ", "つぇ", "つぉ"]),
    ("wh", ["うぁ", "うぃ", "う", "うぇ", "うぉ"]),
    ("x", SMALL_VOWELS),
    ("l", SMALL_VOWELS),
    ("xy", SMALL_Y),
    ("ly", SMALL_Y),
];

/// 小さい「ゃゅょ」が続く行。
const WITH_Y: &[(&str, &str)] = &[
    ("ky", "き"),
    ("gy", "ぎ"),
    ("sy", "し"),
    ("zy", "じ"),
    ("ty", "ち"),
    ("dy", "ぢ"),
    ("ny", "に"),
    ("hy", "ひ"),
    ("by", "び"),
    ("py", "ぴ"),
    ("my", "み"),
    ("ry", "り"),
    ("cy", "ち"),
    ("jy", "じ"),
    ("fy", "ふ"),
    ("vy", "ゔ"),
    ("th", "て"),
    ("dh", "で"),
];

/// 小さい母音が続く行。
const WITH_VOWEL: &[(&str, &str)] = &[("tw", "と"), ("dw", "ど"), ("kw", "く"), ("gw", "ぐ")];

/// `x` と `l` に続く、ほかの小書き。
const SMALL: &[(&str, &str)] = &[("tu", "っ"), ("tsu", "っ"), ("wa", "ゎ"), ("ka", "ゕ"), ("ke", "ゖ")];

/// ローマ字と、その読み。
static TABLE: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
    let mut table = BTreeMap::from([("xn".to_owned(), "ん".to_owned())]);
    let mut row = |head: &str, kana: [String; 5]| {
        table.extend(VOWELS.iter().zip(kana).map(|(vowel, kana)| (format!("{head}{vowel}"), kana)));
    };
    for (head, kana) in ROWS {
        row(head, kana.map(str::to_owned));
    }
    for (rows, small) in [(WITH_Y, SMALL_Y), (WITH_VOWEL, SMALL_VOWELS)] {
        for (head, kana) in rows {
            row(head, small.map(|small| format!("{kana}{small}")));
        }
    }
    for head in ["x", "l"] {
        table.extend(SMALL.iter().map(|(rest, kana)| (format!("{head}{rest}"), (*kana).to_owned())));
    }
    table
});

/// いちばん長い綴り。
const MAX_SPELLING: usize = 4;
/// 重ねると「っ」になる子音。
const DOUBLING: &str = "kgsztdhbpmrcfjvwy";

fn is_vowel(c: Option<char>) -> bool {
    c.is_some_and(|c| VOWELS.contains(&c))
}

/// `pending` に続けて打てる綴りの読み。
fn spellings(pending: &str) -> impl Iterator<Item = &'static str> {
    let from = TABLE.range(pending.to_owned()..);
    let with = from.take_while(move |(spelling, _)| spelling.starts_with(pending));
    with.filter(move |(spelling, _)| spelling.len() > pending.len()).map(|(_, kana)| kana.as_str())
}

/// 考えられる読み方。先のものほど自然で、読めなければ空。`typed` は ASCII。
pub(crate) fn read(typed: &str) -> Vec<Reading> {
    let mut found: Vec<Reading> = Vec::new();
    let mut seen = HashSet::new();
    let mut states = vec![(0, String::new())];
    // どれも 1 度に 1 文字以上は進むので、必ず終わる
    while !states.is_empty() && found.len() < MAX_READINGS {
        let mut next = Vec::new();
        for (at, kana) in states {
            let rest = &typed[at..];
            let mut step = |len: usize, more: &str| {
                let state = (at + len, format!("{kana}{more}"));
                if seen.insert(state.clone()) {
                    next.push(state);
                }
            };
            let mut chars = rest.chars();
            let (first, second, third) = (chars.next(), chars.next(), chars.next());
            let mut end = |pending: &str| {
                let reading = Reading { kana: kana.clone(), pending: pending.to_owned() };
                if !found.contains(&reading) {
                    found.push(reading);
                }
            };
            match (first, second) {
                (None, _) => end(""),
                (Some('\''), _) => step(1, ""),
                (Some('-'), _) => step(1, "ー"),
                (Some('n'), None) => end("n"),
                (Some('n'), Some('n')) => {
                    // 後の `n` は、次の行の頭でもありうる (おんな)。数の上限で落ちないよう、自然なほうを先にする
                    if is_vowel(third) || third == Some('y') {
                        step(1, "ん");
                    }
                    step(2, "ん");
                }
                (Some('n'), Some('\'')) => step(2, "ん"),
                (Some('n'), Some(c)) if !is_vowel(second) && c != 'y' => step(1, "ん"),
                (Some('m'), Some('b' | 'p')) => step(1, "ん"),
                (Some('t'), Some('c')) => step(1, "っ"),
                (Some(c), _) if second == first && DOUBLING.contains(c) => step(1, "っ"),
                _ => {
                    let longest = (1..=MAX_SPELLING.min(rest.len())).rev();
                    let spelled = longest.filter_map(|len| Some((len, TABLE.get(rest.get(..len)?)?)));
                    match spelled.into_iter().next() {
                        Some((len, kana)) => step(len, kana),
                        None if spellings(rest).next().is_some() => end(rest),
                        // 読めない
                        None => {}
                    }
                }
            }
        }
        next.truncate(MAX_READINGS * 2);
        states = next;
    }
    found.truncate(MAX_READINGS);
    found
}

/// 決まらないローマ字に続きうるかな。
pub(crate) fn completions(pending: &str) -> Vec<&'static str> {
    let mut all: Vec<_> = spellings(pending).collect();
    if pending.len() == 1 && DOUBLING.contains(pending) {
        all.push("っ");
    }
    if matches!(pending, "n" | "m") {
        all.push("ん");
    }
    all
}
