//! 段の文字と、その上に重ねる色や印。

use std::ops::Range;

use constants::display::BRACKET_SCAN_BYTES;
use style::Face;
use text::{Pattern, Text};
use transform::Rectangle;

use super::Row;
use crate::display::{Piece, Rows, Shown, VisualRow};
use crate::editor::Editor;
use crate::event::Action;
use crate::input::mode::Mode;
use crate::model::buffer::{Buffer, BufferKind};
use crate::model::listing::Listing;
use crate::model::marks::blocks::BlockRow;
use crate::model::marks::line_marks::LineMarks;
use crate::model::view::View;

/// ペインに出す印。
#[derive(Default)]
pub(super) struct Marks<'a> {
    /// 色を付ける行。
    current_line: Option<(usize, Face)>,
    lines: Option<&'a LineMarks>,
    region: Option<Range<usize>>,
    rectangle: Option<Rectangle>,
    /// 一致をすべて示す。
    pattern: Option<&'a Pattern>,
    /// いちばん手前に出すもの。
    over: Vec<(Range<usize>, Face)>,
}

impl Marks<'_> {
    /// 選んだ範囲だけを出す。
    pub fn of_region(region: Option<Range<usize>>) -> Self {
        Self { region, ..Self::default() }
    }
}

impl Editor {
    /// 段の中身。
    pub(super) fn row(
        &self,
        visual: &Rows<'_>,
        at: &VisualRow,
        shown: &Shown,
        buffer: &Buffer,
        marks: &Marks<'_>,
    ) -> Row {
        if let Some(block) = visual.block(at) {
            let BlockRow { text, spans, tint } = block.clone();
            let start = visual.nth_block(at);
            return Row { line: at.line(), start, text, spans, tint, is_inserted: true, ..Row::default() };
        }
        let line = visual.line(at.line());
        let mark = marks.lines.and_then(|lines| lines.at(line.start));
        let current = marks.current_line.filter(|(line, _)| *line == at.line()).map(|(_, face)| face);
        let text = visual.slice(at, shown);
        let selected = |end: usize| marks.region.as_ref().is_some_and(|r| r.contains(&end));
        let mut row = Row {
            line: at.line(),
            start: line.to_text(shown.start()) - line.start,
            arrangement: visual.arrange(at, shown, &text),
            strokes: visual.strokes(at),
            text,
            wraps: at.wraps(),
            number: (self.has_numbers(buffer) && at.is_first()).then_some(at.line() + 1),
            sign: mark.filter(|_| at.is_first()).map(|mark| mark.sign),
            tint: mark.map(|mark| mark.tint).or(current),
            region_continues: visual.close_of(at, shown).is_some_and(selected),
            ..Row::default()
        };
        let mut offset = 0;
        for piece in shown.ranges().flat_map(|range| line.pieces(range)) {
            let len = match piece {
                Piece::Text(range) => {
                    self.paint(&mut row, offset, buffer, &range, marks);
                    range.len()
                }
                Piece::Inline(n, range) => {
                    let spans = line.inlines[n].spans.iter();
                    row.spans.extend(spans.filter_map(|(at, face)| {
                        let (start, end) = (at.start.max(range.start), at.end.min(range.end));
                        let shift = |at: usize| offset + at - range.start;
                        (start < end).then(|| (shift(start)..shift(end), *face))
                    }));
                    range.len()
                }
            };
            offset += len;
        }
        row
    }

    /// ペインに出す印。段ごとに探し直さないよう、画面につき 1 度だけ求める。
    pub(super) fn marks<'a>(&'a self, view: &'a View, is_active: bool) -> Marks<'a> {
        let buffer = &self.buffers[view.buffer];
        let text = buffer.text();
        // サイドバーでは、行がひとまとまりの項目になる
        let line_face = match (buffer.is_panel_list(), is_active) {
            (true, true) => Some(Face::Selected),
            (true, false) => Some(Face::CurrentLine),
            (false, _) if buffer.kind == BufferKind::Panel => None,
            (false, _) => (is_active && self.settings().highlight_line).then_some(Face::CurrentLine),
        };
        let mut marks = Marks {
            current_line: line_face.map(|face| (text.line_of(view.cursor), face)),
            lines: view.line_marks.as_ref(),
            region: view.region(text).filter(|_| !view.is_rectangle()),
            rectangle: view.rectangle(text, self.settings().tab_width),
            pattern: None,
            over: Vec::new(),
        };
        if let Some(line) = buffer.listing.as_ref().and_then(Listing::current_line) {
            marks.over.push((text.line_range(line), Face::Selected));
        }
        if let Some((_, locus)) = self.display.locus.as_ref().filter(|(id, _)| *id == view.buffer) {
            marks.over.push((locus.range(), Face::CurrentMatch));
        }
        if !is_active {
            return marks;
        }
        match &self.mode {
            Mode::Search(s) => {
                marks.pattern = s.pattern.as_ref();
                marks.over.extend(s.at().map(|at| (at, Face::CurrentMatch)));
            }
            Mode::Replace(r) => {
                marks.pattern = Some(&r.pattern);
                marks.over.push((r.at.range(), Face::CurrentMatch));
            }
            Mode::Edit | Mode::Prompt(_) | Mode::Jump(_) | Mode::Playback(_) | Mode::Transient(_) => {}
        }
        if self.settings().show_paren && marks.pattern.is_none() {
            match matching_bracket(text, view.cursor) {
                Some((at, Some(other))) => marks.over.extend([(at, Face::Paren), (other, Face::Paren)]),
                Some((at, None)) => marks.over.push((at, Face::ParenMismatch)),
                None => {}
            }
        }
        marks
    }

    /// 段の `offset` から始まる本文に色を付ける。後に加えたものほど手前に出る。
    fn paint(&self, row: &mut Row, offset: usize, buffer: &Buffer, range: &Range<usize>, marks: &Marks<'_>) {
        let text = buffer.text();
        // 段に出す文字の中の範囲
        let within = |at: &Range<usize>| {
            let (start, end) = (at.start.max(range.start), at.end.min(range.end));
            (start < end).then(|| offset + start - range.start..offset + end - range.start)
        };
        if let Some(form) = buffer.form() {
            let links = form.links_from(range.start).iter().take_while(|(at, _)| at.start < range.end);
            let spots = links.filter_map(|(at, _)| Some((within(at)?, Action::Follow(at.start))));
            row.spots.extend(spots);
        }
        let mut add = |at: Range<usize>, face: Face| {
            row.spans.extend(within(&at).map(|at| (at, face)));
        };
        // 一覧の色は中身の一部なので、色分けを切っても残す
        let is_colored =
            self.settings().font_lock || matches!(buffer.kind, BufferKind::Listing | BufferKind::Panel);
        if is_colored {
            let colors = buffer.highlights.within(range.clone());
            colors.for_each(|(at, face)| add(at.clone(), *face));
        }
        if let Some(lines) = marks.lines {
            lines.within(range.clone()).for_each(|(at, face)| add(at.clone(), *face));
        }
        if let Some(region) = &marks.region {
            add(region.clone(), Face::Region);
        }
        if let Some(rectangle) = marks.rectangle.as_ref().filter(|r| r.lines.contains(&row.line)) {
            rectangle.range_in(text, row.line).into_iter().for_each(|at| add(at, Face::Region));
        }
        if let Some(pattern) = marks.pattern {
            pattern.matches_across(text, range.clone()).into_iter().for_each(|at| add(at, Face::Match));
        }
        for (at, face) in &marks.over {
            add(at.clone(), *face);
        }
    }
}

const BRACKETS: &[(char, char)] =
    &[('(', ')'), ('[', ']'), ('{', '}'), ('「', '」'), ('『', '』'), ('（', '）'), ('【', '】')];

/// カーソルのすぐ後ろの開き括弧か、すぐ前の閉じ括弧と、その相手。相手が無ければ `None`。
///
/// 遠すぎて本文の端まで探せなければ、相手が無いとは言えないので、括弧ごと無いことにする。
fn matching_bracket(text: &Text, cursor: usize) -> Option<(Range<usize>, Option<Range<usize>>)> {
    let after = text.char_at(cursor).and_then(|c| BRACKETS.iter().find(|(open, _)| *open == c));
    if let Some(&(open, close)) = after {
        let end = text.floor((cursor + BRACKET_SCAN_BYTES).min(text.len()));
        let mut depth = 0;
        let mut at = cursor;
        for chunk in text.chunks(cursor..end) {
            for (i, c) in chunk.char_indices() {
                depth += i32::from(c == open) - i32::from(c == close);
                if depth == 0 {
                    return Some((cursor..cursor + open.len_utf8(), Some(at + i..at + i + c.len_utf8())));
                }
            }
            at += chunk.len();
        }
        return (end == text.len()).then(|| (cursor..cursor + open.len_utf8(), None));
    }
    let &(open, close) =
        text.char_before(cursor).and_then(|c| BRACKETS.iter().find(|(_, close)| *close == c))?;
    let start = text.floor(cursor.saturating_sub(BRACKET_SCAN_BYTES));
    let mut depth = 0;
    for (i, c) in text.slice(start..cursor).char_indices().rev() {
        depth += i32::from(c == close) - i32::from(c == open);
        if depth == 0 {
            return Some((cursor - close.len_utf8()..cursor, Some(start + i..start + i + c.len_utf8())));
        }
    }
    (start == 0).then(|| (cursor - close.len_utf8()..cursor, None))
}
