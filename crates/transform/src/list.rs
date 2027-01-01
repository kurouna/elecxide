//! Markdown の箇条書きを、改行で続ける。
//! 元: elecxzy `utils/markdown/listContinuation.ts`

/// 箇条書きの行で改行したときにすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NextItem {
    /// 次の項目を始める。改行の後に入れる、字下げと印。
    Start(String),
    /// 中身の無い項目だった。この行を空にして、箇条書きを終える。
    End,
}

/// `line` の `at` で改行する。箇条書きの中身にいなければ `None`。番号は 1 つ進め、チェックの印は外す。
pub fn next_item(line: &str, at: usize) -> Option<NextItem> {
    if is_rule(line) {
        return None;
    }
    let rest = line.trim_start_matches([' ', '\t']);
    let indent = &line[..line.len() - rest.len()];
    let (marker, rest) = split_marker(rest)?;
    let content = rest.trim_start_matches([' ', '\t']);
    let gap = &rest[..rest.len() - content.len()];
    let unboxed = ["[ ]", "[x]", "[X]"].iter().find_map(|mark| content.strip_prefix(mark));
    let unboxed = unboxed.filter(|rest| rest.is_empty() || rest.starts_with([' ', '\t']));
    let content = unboxed.map_or(content, |rest| rest.trim_start_matches([' ', '\t']));
    if gap.is_empty() {
        return None;
    }
    // 中身が無ければ、印の後の空白のどこにいても同じ
    let is_after_marker =
        at > line.len() - rest.len() && line.get(at..).is_some_and(|rest| rest.trim().is_empty());
    if content.is_empty() && is_after_marker {
        return Some(NextItem::End);
    }
    if at < line.len() - content.len() {
        return None;
    }
    let marker = match marker.split_at(marker.len() - 1) {
        ("", bullet) => bullet.to_owned(),
        (number, stop) => format!("{}{stop}", number.parse::<u64>().ok()? + 1),
    };
    Some(NextItem::Start(format!("{indent}{marker}{gap}{}", if unboxed.is_some() { "[ ] " } else { "" })))
}

/// 行頭の印と残り。番号は 9 桁まで (CommonMark)。
fn split_marker(text: &str) -> Option<(&str, &str)> {
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let is_marker = match digits {
        0 => text.starts_with(['-', '*', '+']),
        1..=9 => text[digits..].starts_with(['.', ')']),
        _ => false,
    };
    is_marker.then(|| text.split_at(digits + 1))
}

/// 区切りの線 (`* * *` や `- - -`)。箇条書きと同じ書き出しをする。
fn is_rule(line: &str) -> bool {
    let mut marks = line.chars().filter(|c| !matches!(c, ' ' | '\t'));
    let Some(first @ ('-' | '*')) = marks.next() else { return false };
    let mut count = 1;
    marks.all(|c| {
        count += 1;
        c == first
    }) && count >= 3
}
