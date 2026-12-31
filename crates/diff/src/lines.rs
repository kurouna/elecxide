//! 行の並びの違い。
//!
//! 同じ書き換えの置き方がいくつもあるときは、字下げの浅い所と空の行で切り、コメントを次の行から離さない。関数を足したのに、
//! 前の関数の閉じ括弧から始まる、といった読みにくい違いにならない。

use std::ops::Range;

use crate::effort::{Effort, Stopped};
use crate::{Change, changes, myers, numbers, slide};

/// 空の行の続く所で、字下げを調べる行の数の上限。
const NEAR: usize = 20;
/// 字下げを調べる長さ。これより深い行は、空の行と見なす。
const MOST_INDENT: usize = 200;
/// 次の行に付く行の始まり。コメント、属性、デコレーター、見出し。
const LEADS: [&str; 5] = ["//", "/*", "*/", "#", "@"];

/// 行の並びの違いを、前から順に。同じなら空。
pub fn lines(old: &[&str], new: &[&str]) -> Vec<Change> {
    lines_shown_as([old, new], [old, new])
}

/// 空白を除くなど、比べるために直した行 `keys` の違い。読みやすい所は、直す前の行 `shown` で選ぶ。
/// どちらも、元と新しいものの順。直す前と後で、行の数は同じであること。
pub fn lines_shown_as(keys: [&[&str]; 2], shown: [&[&str]; 2]) -> Vec<Change> {
    // やめるように言うものが無いので、必ず答えがある
    Effort::default().lines_shown_as(keys, shown).unwrap_or_default()
}

pub(crate) fn shown_as(
    keys: [&[&str]; 2],
    shown: [&[&str]; 2],
    effort: Effort<'_>,
) -> Result<Vec<Change>, Stopped> {
    let [old, new] = keys;
    assert_eq!([old.len(), new.len()], shown.map(<[_]>::len), "直す前と後で、行の数が違う");
    // たいていの書き換えは、行に番号を付けるまでもなく求まる
    let runs = match myers::matches_within(old, new, effort, myers::NEAR_STEPS)? {
        Some(runs) => runs,
        None => numbers::matches(old, new, effort)?,
    };
    Ok(slide::settle(changes(runs, old.len(), new.len()), old, new, |is_added, r: Range<usize>| {
        let lines = shown[usize::from(is_added)];
        edge(lines, r.start) + edge(lines, r.end)
    }))
}

/// `at` 行目の前で切ることの、読みにくさ。
fn edge(lines: &[&str], at: usize) -> usize {
    if at == 0 || at == lines.len() {
        return 0;
    }
    let depth = |line: &&str| line.bytes().take(MOST_INDENT).position(|byte| !byte.is_ascii_whitespace());
    let below = lines[at..].iter().take(NEAR).find_map(depth).unwrap_or(0);
    let joined = match (depth(&lines[at - 1]), depth(&lines[at])) {
        (Some(start), Some(_)) => {
            let above = &lines[at - 1].as_bytes()[start..];
            1 + usize::from(LEADS.iter().any(|lead| above.starts_with(lead.as_bytes())))
        }
        _ => 0,
    };
    below * 2 + joined
}
