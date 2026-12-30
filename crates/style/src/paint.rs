//! 重なった `Face` を、続けて描ける区間に直す。

use std::ops::Range;

use crate::{Face, Style, Theme};

/// `len` バイトの段を、同じ見た目の区間に分ける。後の色ほど手前。
pub fn segments(len: usize, spans: &[(Range<usize>, Face)], theme: &Theme) -> Vec<(Range<usize>, Style)> {
    // 1 段のバイト数には上限があるので、1 バイトずつ塗っても軽い
    let mut painted = vec![Style::default(); len];
    for (range, face) in spans {
        let style = theme.style(*face);
        for under in &mut painted[range.start.min(len)..range.end.min(len)] {
            *under = over(*under, style);
        }
    }
    let mut segments: Vec<(Range<usize>, Style)> = Vec::new();
    for (at, style) in painted.into_iter().enumerate() {
        match segments.last_mut() {
            Some((range, last)) if *last == style => range.end = at + 1,
            _ => segments.push((at..at + 1, style)),
        }
    }
    segments
}

fn over(under: Style, style: Style) -> Style {
    Style {
        color: style.color.or(under.color),
        background: style.background.or(under.background),
        bold: under.bold || style.bold,
        italic: under.italic || style.italic,
        underline: under.underline || style.underline,
        strike: under.strike || style.strike,
    }
}
