//! OS の IME との受け渡し。
//!
//! IME に見せる「文書」は、文字が入る段の文字列だけ (変換中の文字を含む)。位置は UTF-16 の数。

use std::ops::Range;

use constants::ui::BORDER;
use editor::{Input, Preedit, TextMeasure};
use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window, point, px, size};
use platform::Area;

use crate::layout::geometry::CaretRow;
use crate::view::EditorView;

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// UTF-16 の位置をバイトの位置に直す。
fn byte_of(s: &str, utf16: usize) -> usize {
    let mut units = 0;
    let end = s.char_indices().find(|(_, c)| {
        units += c.len_utf16();
        units > utf16
    });
    end.map_or(s.len(), |(at, _)| at)
}

impl EditorView {
    fn caret_row(&self) -> Option<CaretRow<'_>> {
        self.geometry().caret_row(&self.frame, &self.metrics)
    }

    /// 文字が入る段の文字列と、変換中の範囲 (無ければカーソルの位置だけ)。
    fn typing_row(&self) -> Option<(&str, Range<usize>)> {
        let CaretRow { text: row, byte: cursor, .. } = self.caret_row()?;
        let preedit = self.session.editor().preedit();
        // 変換の対象があるとき、カーソルは対象の頭に出している
        let start = match &preedit.target {
            Some(target) => cursor.checked_sub(target.start)?,
            None => cursor.checked_sub(preedit.text.len())?,
        };
        Some((row, start..start + preedit.text.len()))
    }

    fn preedit(&mut self, preedit: Preedit, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.input(Input::Preedit(preedit), window, cx);
    }
}

impl EntityInputHandler for EditorView {
    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        self.session.accepts_os_input_method()
    }

    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let (row, _) = self.typing_row()?;
        let bytes = byte_of(row, range.start)..byte_of(row, range.end);
        let text = row.get(bytes.clone())?;
        let start = utf16_len(&row[..bytes.start]);
        *adjusted = Some(start..start + utf16_len(text));
        Some(text.to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let (row, marked) = self.typing_row()?;
        let at = utf16_len(&row[..marked.end]);
        Some(UTF16Selection { range: at..at, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let (row, marked) = self.typing_row()?;
        let start = utf16_len(&row[..marked.start]);
        (!marked.is_empty()).then(|| start..start + utf16_len(&row[marked]))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.preedit(Preedit::default(), window, cx);
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.session.editor().preedit().text.is_empty() {
            self.preedit(Preedit::default(), window, cx);
        }
        if !text.is_empty() {
            let _ = self.input(Input::Text(text.to_owned()), window, cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = selected.map(|r| byte_of(text, r.start)..byte_of(text, r.end)).filter(|r| !r.is_empty());
        self.preedit(Preedit { text: text.to_owned(), target, ..Preedit::default() }, window, cx);
        // gpui が渡すのは行の中の 1 点だけで、画面の下端では候補が変換中の文字に重なる
        if let Some(CaretRow { x, y, fonts, .. }) = self.caret_row()
            && let Some((row, marked)) = self.typing_row()
        {
            let metrics = self.metrics.of(fonts);
            let at = |byte| x + metrics.x_at(row, byte);
            let scale = |v: f32| (v * window.scale_factor()).round() as i32;
            let area = Area {
                left: scale(at(marked.start)),
                top: scale(y),
                right: scale(at(marked.end)),
                bottom: scale(y + self.metrics.line_height),
            };
            platform::set_composition_area(window, area);
        }
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let CaretRow { text: row, x, y, fonts, .. } = self.caret_row()?;
        let metrics = self.metrics.of(fonts);
        let at = |utf16| x + metrics.x_at(row, byte_of(row, utf16));
        let (left, right) = (at(range.start), at(range.end));
        let extent = size(px((right - left).max(BORDER)), px(self.metrics.line_height));
        Some(Bounds { origin: point(px(left), px(y)), size: extent })
    }

    fn character_index_for_point(
        &mut self,
        at: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let CaretRow { text: row, x, fonts, .. } = self.caret_row()?;
        Some(utf16_len(&row[..self.metrics.of(fonts).byte_at(row, f32::from(at.x) - x)]))
    }
}
