//! 行の中の、カーソルの所にある式を探す。

use std::ops::Range;

use constants::calc::{EXTRACT_CHARS, EXTRACT_MAX_WORDS};

use super::evaluate;
use crate::literal::is_magnitude;
use crate::reader::{Reader, is_word};

#[derive(Clone, Debug, PartialEq)]
pub struct Extracted {
    pub range: Range<usize>,
    pub value: f64,
}

/// 式に使える文字。文章の中では、ほかの文字に当たるまでを式と見なす。
fn is_expression(c: char) -> bool {
    is_word(c) || c.is_whitespace() || is_magnitude(c) || ".,+-*/%^()&|~!<>".contains(c)
}

/// `at` を含む式のうち、いちばん長いもの。
pub fn extract_at(line: &str, at: usize, answer: Option<f64>) -> Option<Extracted> {
    let mut r = Reader::new(line);
    r.at = line.floor_char_boundary(at);
    let before = r.before().take(EXTRACT_CHARS).take_while(|c| is_expression(*c)).count();
    let start = line[..r.at].char_indices().rev().take(before).last().map_or(r.at, |(i, _)| i);
    let mut room = 0..EXTRACT_CHARS;
    let at = r.at;
    while room.next().is_some() && r.eat(is_expression).is_some() {}

    let words = words(line, start..r.at);
    if words.len() > EXTRACT_MAX_WORDS {
        return None;
    }
    let here = words.iter().position(|w| at <= w.end).or(words.len().checked_sub(1))?;
    (1..=words.len()).rev().find_map(|count| {
        let around = words.windows(count).enumerate().filter(|(i, _)| (*i..i + count).contains(&here));
        around.map(|(_, words)| words[0].start..words[count - 1].end).find_map(|range| {
            let value = evaluate(&line[range.clone()], answer).ok()?;
            Some(Extracted { range, value })
        })
    })
}

/// 空白で分けた語の範囲。
fn words(line: &str, within: Range<usize>) -> Vec<Range<usize>> {
    let words = line[within.clone()].split_whitespace();
    let range = |word: &str| {
        let start = word.as_ptr().addr() - line.as_ptr().addr();
        start..start + word.len()
    };
    words.map(range).collect()
}
