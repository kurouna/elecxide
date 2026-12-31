//! 縦に並べる候補の置き場所。

use std::borrow::Cow;

use constants::ui::{FIELD_LINE_HEIGHT, MIN_POPUP_WIDTH, PADDING};
use editor::{Bottom, Frame, Popup, Rect, TextMeasure, Typeface, fit};

use crate::layout::geometry::{CaretRow, Geometry, contains};

/// 候補の全体と、段の並べ方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopupPlace {
    pub rect: Rect,
    pub line_height: f32,
    /// 端と文字の間。
    pub margin: f32,
}

/// 段の中のもの。横の位置は、ウィンドウの左端から。
#[derive(Clone, Debug, PartialEq)]
pub struct PopupRow<'p> {
    pub name: (f32, Cow<'p, str>),
    /// 説明。入る幅が無ければ、出さない。
    pub about: Option<(f32, Cow<'p, str>)>,
    /// 右の端に寄せるもの。
    pub tail: Option<(f32, Cow<'p, str>)>,
}

impl PopupPlace {
    pub fn row(&self, n: usize) -> Rect {
        Rect { y: self.rect.y + n as f32 * self.line_height, height: self.line_height, ..self.rect }
    }

    /// 段ごとの、文字と置き場所。`measure` は、この候補の書体のもの。
    pub fn rows<'p>(&self, popup: &'p Popup, measure: &dyn TextMeasure) -> Vec<PopupRow<'p>> {
        let left = self.rect.x + self.margin;
        let right = (self.rect.x + self.rect.width - self.margin).max(left);
        let gap = measure.width("   ");
        // 説明は、いちばん長い候補の右にそろえる。長い候補があっても、説明に半分は残す
        let names = popup.items.iter().filter(|_| !popup.notes.is_empty()).map(|s| measure.width(s));
        let column = left + names.fold(0., f32::max).min((right - left) / 2.) + gap;
        let row = |(n, item): (usize, &'p String)| {
            let [about, tail] =
                popup.notes.get(n).map_or(["", ""], |note| note.each_ref().map(String::as_str));
            let tail = Some(tail).filter(|tail| !tail.is_empty()).map(|tail| {
                let shown = fit(tail, (right - left) / 2., measure);
                (right - measure.width(&shown), shown)
            });
            let end = tail.as_ref().map_or(right, |(x, _)| x - gap);
            let name_end = if about.is_empty() { end } else { end.min(column - gap) };
            let about = Some(about).filter(|about| !about.is_empty() && end > column);
            PopupRow {
                name: (left, fit(item, name_end - left, measure)),
                about: about.map(|about| (column, fit(about, end - column, measure))),
                tail,
            }
        };
        popup.items.iter().enumerate().map(row).collect()
    }
}

impl Geometry {
    /// ミニバッファの上に並べる候補。
    pub fn choices<'f>(&self, frame: &'f Frame) -> Option<(PopupPlace, &'f Popup)> {
        let Bottom::Prompt { popup, .. } = &frame.bottom else { return None };
        let bottom = frame.bottom_rect;
        let height = popup.items.len() as f32 * FIELD_LINE_HEIGHT;
        let rect = Rect { y: bottom.y - height, height, ..bottom };
        let place = PopupPlace { rect, line_height: FIELD_LINE_HEIGHT, margin: frame.bottom_margin };
        (!popup.items.is_empty()).then_some((place, &**popup))
    }

    /// 点が並びの上なら `Some`。中身は、選べる候補の、全体の中での番号。
    pub(crate) fn choice_at(&self, frame: &Frame, x: f32, y: f32) -> Option<Option<usize>> {
        let (place, popup) = self.choices(frame).filter(|(place, _)| contains(place.rect, x, y))?;
        let n = ((y - place.rect.y) / place.line_height) as usize;
        Some((popup.is_choice && n < popup.items.len()).then_some(popup.first + n))
    }

    /// 選んでいるのが何番目かを出す所。入力欄は、ここには入らない。
    pub fn count<'f>(&self, frame: &'f Frame, measure: &dyn TextMeasure) -> Option<(f32, &'f str)> {
        let Bottom::Prompt { count, .. } = &frame.bottom else { return None };
        let own = measure.in_typeface(Typeface::Field);
        let width = own.as_deref().unwrap_or(measure).width(count);
        let line = frame.bottom_rect;
        (!count.is_empty()).then(|| (line.x + line.width - frame.bottom_margin - width, &**count))
    }

    /// カーソルのそばに出す候補。下に入らなければ上に出す。`measure` と `line_height` は、候補の書体のもの。
    pub fn popup(
        &self,
        caret: &CaretRow<'_>,
        popup: &Popup,
        line_height: f32,
        measure: &dyn TextMeasure,
    ) -> PopupPlace {
        let widest = popup.items.iter().map(|s| measure.width(s)).fold(MIN_POPUP_WIDTH, f32::max);
        let width = (widest + PADDING * 2.).min(self.width);
        let rows = popup.items.len() + usize::from(popup.is_paged());
        let height = rows as f32 * line_height;
        let below = caret.y + caret.height;
        let y = if below + height <= self.height { below } else { (caret.y - height).max(0.) };
        let x = self.cursor(caret, measure).x.min(self.width - width).max(0.);
        PopupPlace { rect: Rect { x, y, width, height }, line_height, margin: PADDING }
    }
}
