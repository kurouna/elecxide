//! エージェントの書いた文字の、見えない所を見せる。

use std::borrow::Cow;
use std::fmt::Write;

/// 並びを変えたり、隠したりする文字か。Unicode の `Default_Ignorable_Code_Point` に、制御、行の区切り、注の印と、点の無い点字を足したもの。
fn is_hidden(c: char) -> bool {
    c.is_control() && !matches!(c, '\n' | '\t')
        || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}')
        || matches!(c, '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}')
        || matches!(c, '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}')
        || matches!(c, '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{1bca0}'..='\u{1bca3}')
        || matches!(c, '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// 絵として描かれることのある記号か。言葉に使う文字は入らない。
fn is_picture(c: char) -> bool {
    matches!(
        c,
        '\u{a9}' | '\u{ae}' | '\u{203c}'..='\u{2bff}' | '\u{3030}' | '\u{303d}' | '\u{3297}' | '\u{3299}'
    ) || matches!(c, '\u{1f000}'..='\u{1faff}')
}

/// 絵文字の一部として、見た目に表れている。
fn is_part_of_picture(before: Option<char>, c: char, next: Option<char>) -> bool {
    match (before, c) {
        (Some('0'..='9' | '#' | '*'), '\u{fe0f}') => next == Some('\u{20e3}'),
        (Some(before), '\u{fe0e}' | '\u{fe0f}') => is_picture(before),
        (Some(before), '\u{200d}') => {
            (is_picture(before) || before == '\u{fe0f}')
                && next.is_some_and(|c| is_picture(c) && !is_hidden(c))
        }
        _ => false,
    }
}

/// 見えない文字を、番号で見せる。許可するコマンドが、見えているとおりのものになる。
pub fn visible(text: &str) -> Cow<'_, str> {
    if !text.contains(is_hidden) {
        return text.into();
    }
    let mut shown = String::with_capacity(text.len() + 16);
    // すぐ前に、そのまま見せた文字
    let mut before = None;
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        if c == '\r' && rest.peek() == Some(&'\n') {
            continue;
        }
        if is_hidden(c) && !is_part_of_picture(before, c, rest.peek().copied()) {
            _ = write!(shown, "<U+{:04X}>", c as u32);
            before = None;
        } else {
            shown.push(c);
            before = Some(c);
        }
    }
    shown.into()
}
