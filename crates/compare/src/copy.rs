//! 違う所を、片側からもう片側へ写す。

use std::ops::Range;

use text::Text;

/// `to` の行 `at` を `from` の行 `lines` にする書き換え。
pub fn replacement(to: &Text, at: Range<usize>, from: &Text, lines: Range<usize>) -> (Range<usize>, String) {
    let is_last = at.end >= count(to);
    let content = span(from, &lines);
    let mut content = from.slice(content).into_owned();
    if !at.is_empty() && !lines.is_empty() {
        return (span(to, &at), content);
    }
    match (at.is_empty(), is_last) {
        // 消す行の改行も消す。最後の行なら、前の行の改行
        (false, false) => (to.line_start(at.start)..to.line_start(at.end), content),
        (false, true) => {
            (at.start.checked_sub(1).map_or(0, |before| to.line_range(before).end)..to.len(), content)
        }
        (true, _) if lines.is_empty() => (0..0, content),
        (true, false) => {
            content.push('\n');
            (to.line_start(at.start)..to.line_start(at.start), content)
        }
        (true, true) => {
            if count(to) > 0 {
                content.insert(0, '\n');
            }
            (to.len()..to.len(), content)
        }
    }
}

fn count(text: &Text) -> usize {
    if text.is_empty() { 0 } else { text.line_count() }
}

/// 行の並びの、最後の改行を含まない範囲。
fn span(text: &Text, lines: &Range<usize>) -> Range<usize> {
    if lines.is_empty() { 0..0 } else { text.line_start(lines.start)..text.line_range(lines.end - 1).end }
}
