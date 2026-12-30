//! 表示する内容。画面の作り方 (gpui かどうか) も実際の色も知らない。

use std::ops::Range;

use constants::display::{BRACKET_SCAN_BYTES, CANDIDATE_ROWS};
use text::Text;

use crate::buffer::{Buffer, BufferId};
use crate::display;
use crate::editor::Editor;
use crate::event::Preedit;
use crate::face::Face;
use crate::host::TextMeasure;
use crate::layout::{Rect, WindowId};
use crate::view::View;

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub windows: Vec<WindowFrame>,
    pub bottom: Bottom,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowFrame {
    pub id: WindowId,
    pub is_active: bool,
    pub rect: Rect,
    /// 本文の左の余白 (行番号を含む)。
    pub gutter: f32,
    pub rows: Vec<Row>,
    /// 最初の段が上に隠れている高さ。段の高さに対する割合。
    pub hidden: f32,
    pub cursor: Option<Cursor>,
    pub mode_line: ModeLine,
    /// 画面に収まる量と、進み具合 (0〜1)。1 画面に収まるなら `None`。
    pub scroll: Option<(f64, f64)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// 0 から始まる行の番号。
    pub line: usize,
    /// 行の中で、この段が始まる位置。長い行は途中から始まる。
    pub start: usize,
    pub text: String,
    /// 後のものほど手前。背景と文字の色は別々に重なる。
    pub spans: Vec<(Range<usize>, Face)>,
    /// 行番号。出さないなら `None`。
    pub number: Option<usize>,
    /// 左へずらす幅。
    pub scroll_x: f32,
    pub is_current: bool,
    /// 選択が次の行へ続く。空の行でも選ばれていることが見えるようにする。
    pub region_continues: bool,
}

/// 段の番号と、段の中のバイト位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub row: usize,
    pub byte: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeLine {
    pub name: String,
    pub is_modified: bool,
    pub is_read_only: bool,
    /// 1 から始まる行と桁。
    pub line: usize,
    pub column: usize,
    /// 全体のどこを見ているか。`All`、`Top`、`Bot`、`42%`。
    pub place: String,
    pub encoding: String,
    pub line_ending: &'static str,
    pub language: &'static str,
    pub is_overwrite: bool,
}

/// いちばん下の行。
#[derive(Clone, Debug, PartialEq)]
pub enum Bottom {
    Echo(String),
    Prompt {
        label: String,
        /// 打ち込んでいる内容。
        input: Row,
        /// `input` の中のカーソル。
        cursor: usize,
        notice: Option<String>,
        popup: Popup,
    },
}

/// 縦に並べる候補。見せる分だけを持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Popup {
    pub items: Vec<String>,
    /// `items` の中で選ばれているもの。
    pub selected: Option<usize>,
    pub total: usize,
}

impl Popup {
    /// 選んだものが見えるように、一度に見せる分を切り出す。
    fn new(all: &[String], selected: Option<usize>) -> Self {
        let page = selected.unwrap_or(0) / CANDIDATE_ROWS * CANDIDATE_ROWS;
        let items = all.iter().skip(page).take(CANDIDATE_ROWS).cloned().collect();
        Self { items, selected: selected.map(|s| s - page), total: all.len() }
    }
}

impl Editor {
    /// いま表示する内容。見えている段だけを組むので、本文の大きさによらない。
    pub fn frame(&self, measure: &dyn TextMeasure) -> Frame {
        let windows = self.windows.rects(self.window_area()).into_iter();
        let windows = windows.filter_map(|(id, rect)| self.window_frame(id, rect, measure)).collect();
        Frame { windows, bottom: self.bottom() }
    }

    /// 見えている本文の範囲。色分けを頼む範囲になる。
    pub fn visible_ranges(&self) -> Vec<(BufferId, Range<usize>)> {
        let ranges = self.windows.ids().into_iter().filter_map(|id| {
            let view = self.windows.view(id)?;
            let text = self.buffers[&view.buffer].text();
            let first = text.line_of(view.top.at);
            let last = (first + self.rows_of(id).ceil() as usize).min(text.line_count() - 1);
            let start = display::row_range(text, first, Some(view.cursor)).start;
            Some((view.buffer, start..display::row_range(text, last, Some(view.cursor)).end))
        });
        ranges.collect()
    }

    /// 変換エンジンの候補。カーソルのそばに出す。
    pub fn preedit_popup(&self) -> Option<Popup> {
        let p = &self.preedit;
        (!p.candidates.is_empty()).then(|| Popup::new(&p.candidates, p.selected))
    }

    pub fn preedit(&self) -> &Preedit {
        &self.preedit
    }

    /// 本文の左の余白。行番号を出すなら、桁の増減で揺れないよう最低 3 桁分を取る。
    pub(crate) fn gutter(&self, buffer: &Buffer, measure: &dyn TextMeasure) -> f32 {
        let digit = measure.x_at("0", 1);
        if !self.options.line_numbers {
            return digit / 2.;
        }
        let digits = buffer.text().line_count().ilog10() + 1;
        digit * (digits.max(3) + 2) as f32
    }

    fn window_frame(&self, id: WindowId, rect: Rect, measure: &dyn TextMeasure) -> Option<WindowFrame> {
        let view = self.windows.view(id)?;
        let buffer = &self.buffers[&view.buffer];
        let text = buffer.text();
        let is_active = id == self.windows.active();
        let visible = self.rows_of(id);
        let first = text.line_of(view.top.at);
        let last =
            ((first as f64 + view.top.hidden + f64::from(visible)).ceil() as usize).min(text.line_count());
        let current = text.line_of(view.cursor);

        let mut cursor = None;
        let mut rows = Vec::with_capacity(last - first);
        for line in first..last {
            let is_current = line == current;
            let range = display::row_range(text, line, is_current.then_some(view.cursor));
            let mut row = Row {
                line,
                start: range.start - text.line_start(line),
                text: text.slice(range.clone()).into_owned(),
                spans: Vec::new(),
                number: self.options.line_numbers.then_some(line + 1),
                scroll_x: if is_current { view.scroll_x } else { 0. },
                is_current: is_current && is_active && self.options.highlight_line,
                region_continues: view.region(text).is_some_and(|r| r.contains(&range.end)),
            };
            self.paint(&mut row, view, &range, is_active);
            if is_current {
                let mut byte = view.cursor - range.start;
                if is_active && self.minibuffer.is_none() {
                    byte = insert_preedit(&mut row, byte, &self.preedit);
                }
                cursor = Some(Cursor { row: rows.len(), byte });
            }
            rows.push(row);
        }
        let end = display::max_top(text, visible);
        let top = display::top(text, view);
        Some(WindowFrame {
            id,
            is_active,
            rect,
            gutter: self.gutter(buffer, measure),
            rows,
            hidden: view.top.hidden as f32,
            cursor,
            mode_line: self.mode_line(buffer, view, visible),
            scroll: (end > 0.)
                .then(|| (f64::from(visible) / (end + f64::from(visible)), (top / end).min(1.))),
        })
    }

    /// 段に色を付ける。後に加えたものほど手前に出る。
    fn paint(&self, row: &mut Row, view: &View, range: &Range<usize>, is_active: bool) {
        let mut add = |at: Range<usize>, face: Face| {
            let at = at.start.max(range.start)..at.end.min(range.end);
            if at.start < at.end {
                row.spans.push((at.start - range.start..at.end - range.start, face));
            }
        };
        if let Some(highlights) = self.highlights.get(&view.buffer) {
            highlights.within(range.clone()).for_each(|(at, face)| add(at.clone(), *face));
        }
        let text = self.buffers[&view.buffer].text();
        if let Some(region) = view.region(text) {
            add(region, Face::Region);
        }
        if !is_active {
            return;
        }
        let (pattern, current) = match (&self.search, &self.replacing) {
            (Some(s), _) => (s.pattern.as_ref(), s.at.as_ref()),
            (None, Some(r)) => (Some(&r.pattern), Some(&r.at)),
            (None, None) => (None, None),
        };
        if let Some(pattern) = pattern {
            let source = text.slice(range.clone());
            for m in pattern.matches_in(&source) {
                add(range.start + m.start..range.start + m.end, Face::Match);
            }
        }
        if let Some(m) = current {
            add(m.start..m.end, Face::CurrentMatch);
        }
        if self.options.show_paren && pattern.is_none() {
            match matching_bracket(text, view.cursor) {
                Some((at, Some(other))) => {
                    add(at, Face::Paren);
                    add(other, Face::Paren);
                }
                Some((at, None)) => add(at, Face::ParenMismatch),
                None => {}
            }
        }
    }

    fn mode_line(&self, buffer: &Buffer, view: &View, visible: f32) -> ModeLine {
        let text = buffer.text();
        let at = text.line_col(view.cursor);
        let line = text.slice(text.line_start(at.line)..view.cursor);
        let top = display::top(text, view);
        let end = text.line_count() as f64 - f64::from(visible);
        let place = match (top <= 0., top >= end) {
            (true, true) => "All".into(),
            (true, false) => "Top".into(),
            (false, true) => "Bot".into(),
            (false, false) => format!("{}%", (top / end * 100.) as u32),
        };
        ModeLine {
            name: buffer.name.clone(),
            is_modified: buffer.is_modified(),
            is_read_only: buffer.read_only,
            line: at.line + 1,
            column: text::display_width(&line, self.options.tab_width) + 1,
            place,
            encoding: buffer.encoding.clone(),
            line_ending: buffer.line_ending.label(),
            language: buffer.language.name,
            is_overwrite: self.overwrite,
        }
    }

    fn bottom(&self) -> Bottom {
        if let Some(mb) = &self.minibuffer {
            let mut input = Row { text: mb.input(), ..Row::default() };
            if let Some(region) = mb.view.region(mb.buffer.text()) {
                input.spans.push((region, Face::Region));
            }
            let cursor = insert_preedit(&mut input, mb.view.cursor, &self.preedit);
            return Bottom::Prompt {
                label: mb.label.clone(),
                input,
                cursor,
                notice: mb.notice.clone(),
                popup: Popup::new(&mb.candidates, mb.selected),
            };
        }
        if let Some(message) = &self.echo {
            return Bottom::Echo(message.clone());
        }
        if let Some(search) = &self.search {
            let error = search.error.as_ref().map(|e| format!("  [{e}]")).unwrap_or_default();
            return Bottom::Echo(format!("{}{}{error}", search.label(), search.query));
        }
        Bottom::Echo(self.replacing.as_ref().map(|r| r.label.clone()).unwrap_or_default())
    }
}

/// 変換中の文字を段に差し込む。返すのは、カーソルを置く位置 (変換の対象があればその頭)。
fn insert_preedit(row: &mut Row, at: usize, preedit: &Preedit) -> usize {
    if preedit.text.is_empty() {
        return at;
    }
    let len = preedit.text.len();
    row.text.insert_str(at, &preedit.text);
    for (range, _) in &mut row.spans {
        if range.start >= at {
            range.start += len;
        }
        if range.end > at {
            range.end += len;
        }
    }
    row.spans.push((at..at + len, Face::Preedit));
    match &preedit.target {
        Some(target) if target.end <= len => {
            row.spans.push((at + target.start..at + target.end, Face::PreeditTarget));
            at + target.start
        }
        _ => at + len,
    }
}

const BRACKETS: &[(char, char)] =
    &[('(', ')'), ('[', ']'), ('{', '}'), ('「', '」'), ('『', '』'), ('（', '）'), ('【', '】')];

/// カーソルのすぐ後ろの開き括弧か、すぐ前の閉じ括弧と、その相手。相手が範囲内に無ければ `None`。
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
        return Some((cursor..cursor + open.len_utf8(), None));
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
    Some((cursor - close.len_utf8()..cursor, None))
}
