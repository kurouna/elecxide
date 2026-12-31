//! 違う所を、行の単位で求める。

use std::borrow::Cow;
use std::ops::Range;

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
    // やめるように言うものが無いので、必ず答えがある
    hunks_until(old, new, options, &|| false).unwrap_or_default()
}

/// `stop` が真を返したら、途中でやめて `None` を返す。
pub fn hunks_until(
    old: &[&str],
    new: &[&str],
    options: Options,
    stop: &dyn Fn() -> bool,
) -> Option<Vec<Hunk>> {
    let effort = diff::Effort::until(stop);
    let changes = if options == Options::default() {
        effort.lines_shown_as([old, new], [old, new])?
    } else {
        let keys = |lines: &[&str]| lines.iter().map(|l| key(l, options).into_owned()).collect::<Vec<_>>();
        let (a, b) = (keys(old), keys(new));
        effort.lines_shown_as([&borrowed(&a), &borrowed(&b)], [old, new])?
    };
    Some(changes.into_iter().map(|c| Hunk { old: c.old, new: c.new }).collect())
}

fn borrowed(keys: &[String]) -> Vec<&str> {
    keys.iter().map(String::as_str).collect()
}
