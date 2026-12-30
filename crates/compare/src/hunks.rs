//! 違う所を、行の単位で求める。

use std::borrow::Cow;
use std::ops::Range;

use imara_diff::{Algorithm, Diff, InternedInput};

/// 違いと見なさないもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// 続く空白は 1 つと見なし、行の頭と終わりの空白は見ない。
    pub ignore_whitespace: bool,
    pub ignore_case: bool,
}

/// 違う所。元の本文の行と、新しい本文の行。どちらかが空のこともある。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

pub fn lines(text: &str) -> Vec<&str> {
    if text.is_empty() { Vec::new() } else { text.split('\n').collect() }
}

/// 比べるときの行。
pub fn key(line: &str, options: Options) -> Cow<'_, str> {
    let mut key = Cow::Borrowed(line);
    if options.ignore_whitespace {
        key = line.split_whitespace().collect::<Vec<_>>().join(" ").into();
    }
    if options.ignore_case {
        key = key.to_lowercase().into();
    }
    key
}

/// 違う所を前から順に。同じなら空。
pub fn hunks(old: &[&str], new: &[&str], options: Options) -> Vec<Hunk> {
    if options == Options::default() {
        return differences(old, new);
    }
    let keys = |lines: &[&str]| lines.iter().map(|l| key(l, options).into_owned()).collect::<Vec<_>>();
    let (old, new) = (keys(old), keys(new));
    differences(&borrowed(&old), &borrowed(&new))
}

fn borrowed(keys: &[String]) -> Vec<&str> {
    keys.iter().map(String::as_str).collect()
}

fn differences(old: &[&str], new: &[&str]) -> Vec<Hunk> {
    let mut input = InternedInput::default();
    input.update_before(old.iter().copied());
    input.update_after(new.iter().copied());
    // Histogram は、違いの多さの 2 乗で遅くなる
    let mut diff = Diff::compute(Algorithm::Myers, &input);
    diff.postprocess_lines(&input);
    let lines = |r: Range<u32>| r.start as usize..r.end as usize;
    diff.hunks().map(|h| Hunk { old: lines(h.before), new: lines(h.after) }).collect()
}
