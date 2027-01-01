//! 狭い所に入らない文字を、切るか折り返す。

use std::borrow::Cow;

use constants::ui::EXPANSION_BYTES;
use text::{grapheme_end, grapheme_start};

use crate::outside::host::TextMeasure;

/// 続きがあるのに切れている印。
pub const CUT: &str = "…";

/// `room` に収まるように切り、切ったら印を付ける。印が入らないほど狭くても、印は残す。
pub fn fit<'s>(s: &'s str, room: f32, measure: &dyn TextMeasure) -> Cow<'s, str> {
    if measure.width(s) <= room {
        return s.into();
    }
    let end = grapheme_start(s, measure.byte_at(s, (room - measure.advance(CUT)).max(0.)));
    format!("{}{CUT}", s[..end].trim_end()).into()
}

/// 問いの文を切る。終わりの、かっこに入った答え方 (`(y or n) `) は残す。
pub fn fit_question<'s>(s: &'s str, room: f32, measure: &dyn TextMeasure) -> Cow<'s, str> {
    let keys = s.rfind(" (").filter(|_| s.ends_with(") ")).map(|at| s.split_at(at));
    let Some((asked, keys)) = keys.filter(|_| measure.width(s) > room) else { return fit(s, room, measure) };
    let left = room - measure.width(keys);
    if left < measure.advance(CUT) { fit(s, room, measure) } else { fit(asked, left, measure) + keys }
}

/// `width` の中で、`limit` 段の間に見せられる長さの上限。どの文字の幅でも、これで足りる。
pub(crate) fn most_bytes(width: f32, limit: usize, measure: &dyn TextMeasure) -> usize {
    (width / measure.advance("0")).max(1.) as usize * EXPANSION_BYTES * limit
}

/// 行を `width` に収まるように折り返す。`limit` 段に入らなければ、最後の段を印にする。
pub(crate) fn folded<'l>(
    lines: impl IntoIterator<Item = Cow<'l, str>>,
    width: f32,
    limit: usize,
    measure: &dyn TextMeasure,
) -> Vec<String> {
    let widest = most_bytes(width, 1, measure);
    let mut rows = Vec::new();
    for line in lines {
        fold(&line, width, widest, limit, measure, &mut rows);
        if rows.len() > limit {
            rows.truncate(limit.saturating_sub(1));
            rows.push(CUT.into());
            break;
        }
    }
    rows
}

/// `limit` 段を超えたら、残りは見せないので、そこでやめる。
fn fold(
    line: &str,
    width: f32,
    widest: usize,
    limit: usize,
    measure: &dyn TextMeasure,
    rows: &mut Vec<String>,
) {
    let mut rest = line;
    loop {
        let head = &rest[..rest.floor_char_boundary(widest)];
        if head.len() == rest.len() && measure.width(rest) <= width {
            return rows.push(rest.to_owned());
        }
        let mut at = if measure.width(head) <= width { head.len() } else { measure.byte_at(head, width) };
        while at > 0 && measure.width(&head[..at]) > width {
            at = grapheme_start(head, at - 1);
        }
        // 1 文字も入らなくても、先へ進む
        let at = if at == 0 { grapheme_end(rest, 0) } else { at };
        rows.push(rest[..at].to_owned());
        rest = &rest[at..];
        if rest.is_empty() || rows.len() > limit {
            return;
        }
    }
}
