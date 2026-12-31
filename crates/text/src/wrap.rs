//! 1 行を、幅に収まる段に分ける。
//!
//! 段をつなげると元に戻り、書記素を割らず、必ず 1 書記素は進む。幅を越えるのは、1 書記素だけの段と、
//! 単語単位で末尾にぶら下げた空白だけ。

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthChar;

use crate::letters::width::char_width;

/// どこで折るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrap {
    /// どの文字の間でも。
    Char,
    /// 単語の途中では折らない。
    Word,
    /// 段落の整形。つなぎ直すと元に戻る所 (空白と、空白を入れずにつなぐ文字の間) でだけ折る。
    Paragraph,
}

/// 行頭に置かない文字。
const NO_START: &str = concat!(
    "!%),.:;?]}¢°·'\"†‡›℃∶、。〃〆〕〗〞﹚﹜！＂％＇），．：；？］｝～–—•〉》」︰︱︲︳﹐﹑﹒﹓﹔﹕﹖﹘",
    "︶︸︺︼︾﹀﹂﹗｜､』】〙〟｠｣ヽヾーァィゥェォッャュョヮヵヶぁぃぅぇぉっゃゅょゎゕゖ",
    "ㇰㇱㇲㇳㇴㇵㇶㇷㇸㇹㇺㇻㇼㇽㇾㇿ々〻ｧｨｩｪｫｬｭｮｯｰ”",
);
/// 行末に置かない文字。
const NO_END: &str = "([{‘“〈《「『【〔〖〘〝（［｛｢｟«";
/// 禁則を守るために戻る書記素の数の上限。これで直らなければ破る。
const MAX_PUSH: usize = 8;

/// この間で折ると、行頭か行末に置けない文字が来る。
pub fn is_wrap_prohibited(before: &str, after: &str) -> bool {
    after.chars().next().is_some_and(|c| NO_START.contains(c))
        || before.chars().next().is_some_and(|c| NO_END.contains(c))
}

/// 日本語のように、行をつなぐときに空白を入れない文字。
pub fn joins_without_space(c: char) -> bool {
    matches!(c as u32, 0x2e80..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef | 0x1f300..=0x1faff | 0x20000..=0x3ffff)
}

fn is_joined(before: &str, after: &str) -> bool {
    let ends = before.chars().next_back().zip(after.chars().next());
    ends.is_some_and(|(a, b)| joins_without_space(a) && joins_without_space(b))
}

/// 語を分け、字下げにも使う空白。折れない空白 (U+00A0) などは、語の一部とする。
pub const SPACES: [char; 3] = [' ', '\t', '\u{3000}'];

fn is_space(g: &str) -> bool {
    let mut chars = g.chars();
    chars.next().is_some_and(|c| SPACES.contains(&c)) && chars.next().is_none()
}

fn is_wide(g: &str) -> bool {
    g.chars().next().and_then(char::width) == Some(2)
}

/// 2 段目以後の始まり。`advance` は書記素 1 つの幅で、タブには半角の空白を渡す。
pub fn wrap_breaks(
    line: &str,
    width: f32,
    wrap: Wrap,
    tab_width: usize,
    advance: &dyn Fn(&str) -> f32,
) -> Vec<usize> {
    let mut breaks = Vec::new();
    if width <= 0. || line.is_empty() {
        return breaks;
    }
    let cells: Vec<(usize, &str)> = line.grapheme_indices(true).collect();
    let space = advance(" ");
    let mut row = 0;
    let (mut x, mut column) = (0., 0);
    let mut i = 0;
    while i < cells.len() {
        let g = cells[i].1;
        let columns = g.chars().fold(0, |n, c| n + char_width(c, column + n, tab_width));
        let w = if g == "\t" { space * columns as f32 } else { advance(g) };
        if i > row && x + w > width {
            let Some(next) = place(&cells, row, i, wrap) else { break };
            breaks.push(cells[next].0);
            // 送った文字は、次の段の頭から数え直す
            (row, i, x, column) = (next, next, 0., 0);
            continue;
        }
        x += w;
        column += columns;
        i += 1;
    }
    breaks
}

/// `row` から始まる段に `fit` の手前までが収まるとき、どこで折るか。空白をぶら下げて終わるなら `None`。
fn place(cells: &[(usize, &str)], row: usize, fit: usize, wrap: Wrap) -> Option<usize> {
    let prohibited = |k: usize| is_wrap_prohibited(cells[k - 1].1, cells[k].1);
    let mut after_space = None;
    if wrap != Wrap::Char {
        let has_text = cells[row..fit].iter().any(|(_, g)| !is_space(g));
        if is_space(cells[fit].1) && has_text {
            let next = (fit..cells.len()).find(|k| !is_space(cells[*k].1))?;
            if !prohibited(next) {
                return Some(next);
            }
            after_space = Some(fit);
        }
        let boundary = |k: usize| {
            let (before, after) = (cells[k - 1].1, cells[k].1);
            let is_open = match wrap {
                Wrap::Paragraph => is_joined(before, after),
                _ => is_wide(before) || is_wide(after),
            };
            !is_space(after) && (is_space(before) || is_open) && !prohibited(k)
        };
        if let Some(k) = (row + 1..=fit).rev().find(|k| boundary(*k)) {
            return Some(k);
        }
    }
    let lowest = (row + 1).max(fit.saturating_sub(MAX_PUSH));
    let place = (lowest..=fit).rev().find(|k| !prohibited(*k) && Some(*k) != after_space);
    Some(place.unwrap_or(fit))
}
