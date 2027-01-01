//! OS の IME との受け渡し。
//!
//! IME に見せる「文書」は、文字が入る段の文字列だけ (変換中の文字を含む)。位置は UTF-16 の数。

use std::ops::Range;

use constants::ui::BORDER;
use editor::{Input, Preedit};
use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window, point, px, size};
use platform::Area;

use crate::layout::geometry::CaretRow;
use crate::layout::typing::{byte_of, marked, utf16_len};
use crate::view::EditorView;

impl EditorView {
    fn caret_row(&self) -> Option<CaretRow<'_>> {
        self.geometry().caret_row(&self.frame, &self.metrics)
    }

    /// 文字が入る段の文字列と、変換中の範囲 (無ければカーソルの位置だけ)。
    fn typing_row(&self) -> Option<(&str, Range<usize>)> {
        let CaretRow { text: row, byte: cursor, .. } = self.caret_row()?;
        Some((row, marked(row, cursor, self.session.editor().preedit())))
    }

    fn preedit(&mut self, preedit: Preedit, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.input(Input::Preedit(preedit), window, cx);
    }

    /// 文字が決まった。その前に見せていた、変換中や、後の文字を待つ文字は消す。
    pub(crate) fn typed(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.session.editor().preedit().text.is_empty() {
            self.preedit(Preedit::default(), window, cx);
        }
        if !text.is_empty() {
            let _ = self.input(Input::Text(text.to_owned()), window, cx);
        }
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
        self.typed(text, window, cx);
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
        if let Some(CaretRow { text: row, arrangement, byte, x, y, height, typeface, .. }) = self.caret_row()
        {
            let marked = marked(row, byte, self.session.editor().preedit());
            let metrics = self.metrics.of(typeface);
            let (left, right) = arrangement.span(row, marked, &metrics);
            let scale = |v: f32| (v * window.scale_factor()).round() as i32;
            let area = Area {
                left: scale(x + left),
                top: scale(y),
                right: scale(x + right),
                bottom: scale(y + height),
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
        let CaretRow { text: row, arrangement, x, y, height, typeface, .. } = self.caret_row()?;
        let metrics = self.metrics.of(typeface);
        let (left, right) =
            arrangement.span(row, byte_of(row, range.start)..byte_of(row, range.end), &metrics);
        let extent = size(px((right - left).max(BORDER)), px(height));
        Some(Bounds { origin: point(px(x + left), px(y)), size: extent })
    }

    fn character_index_for_point(
        &mut self,
        at: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let CaretRow { text: row, arrangement, x, typeface, .. } = self.caret_row()?;
        let byte = arrangement.byte_at(row, f32::from(at.x) - x, &self.metrics.of(typeface));
        Some(utf16_len(&row[..byte]))
    }
}
