//! 縦に並べる候補の置き場所。

use std::borrow::Cow;

use constants::ui::{FIELD_LINE_HEIGHT, MIN_POPUP_WIDTH, PADDING};
use editor::{Bottom, Frame, Measure, NOTICE_GAP, Popup, Rect, TextMeasure, Typeface, fit, notice_room};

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
    /// ミニバッファの上に並べる候補。入る数は、編集器が決めている。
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
        let width = Measure::new(measure, Typeface::Field).width(count);
        let line = frame.bottom_rect;
        (!count.is_empty()).then(|| (line.x + line.width - frame.bottom_margin - width, &**count))
    }

    /// 入力欄の知らせと、その左端。打った文字の後ろに置き、長く打ってあれば右の端で止めるので、いつも見える。
    pub fn notice<'f>(&self, frame: &'f Frame, measure: &dyn TextMeasure) -> Option<(f32, Cow<'f, str>)> {
        let Bottom::Prompt { label, input, notice: Some(notice), .. } = &frame.bottom else { return None };
        let count = self.count(frame, measure);
        let measure = &*Measure::new(measure, Typeface::Field);
        let all = frame.bottom_rect;
        let start = all.x + frame.bottom_margin + measure.width(label);
        let end = count.map_or(all.x + all.width - frame.bottom_margin, |(x, _)| x - measure.width(" "));
        let gap = measure.width(NOTICE_GAP);
        let typed = start - input.scroll_x + measure.width(&input.text);
        let x = typed.min(end - notice_room(notice, end - start, measure)) + gap;
        Some((x, fit(notice, end - x, measure)))
    }

    /// 打った文字を見せる範囲。問いの後から、知らせか件数の手前まで。
    pub(crate) fn field(&self, frame: &Frame, measure: &dyn TextMeasure) -> Option<Rect> {
        let (x, end) = self.field_ends(frame, measure)?;
        Some(Rect { x, width: (end - x).max(0.), ..frame.bottom_rect })
    }

    /// 打った文字を見せる範囲の左右の端。狭くて問いも収まらなければ、左右が入れ替わる。
    fn field_ends(&self, frame: &Frame, measure: &dyn TextMeasure) -> Option<(f32, f32)> {
        let Bottom::Prompt { label, .. } = &frame.bottom else { return None };
        let (notice, count) = (self.notice(frame, measure), self.count(frame, measure));
        let measure = &*Measure::new(measure, Typeface::Field);
        let all = frame.bottom_rect;
        let x = all.x + frame.bottom_margin + measure.width(label);
        let notice = notice.map(|(left, _)| left - measure.width(NOTICE_GAP));
        let count = count.map(|(left, _)| left - measure.width(" "));
        Some((x, notice.or(count).unwrap_or(all.x + all.width)))
    }

    /// 入力欄。打った文字の終わりにあるカーソルの 1 桁も入る。
    pub(crate) fn entry(&self, frame: &Frame, measure: &dyn TextMeasure) -> Option<Rect> {
        let ((x, end), all) = (self.field_ends(frame, measure)?, frame.bottom_rect);
        let end = (end + Measure::new(measure, Typeface::Field).advance("0")).min(all.x + all.width);
        Some(Rect { x, width: (end - x).max(0.), ..all })
    }

    /// カーソルのそばに出す候補と、その置き場所。下に入らなければ上に出し、どちらにも入らなければ、広い方に入る分だけを出す。
    /// カーソルのある段には重ねない。`measure` と `line_height` は、候補の書体のもの。
    pub fn popup<'p>(
        &self,
        caret: &CaretRow<'_>,
        popup: &'p Popup,
        line_height: f32,
        measure: &dyn TextMeasure,
    ) -> (PopupPlace, Cow<'p, Popup>) {
        let top = caret.y + caret.height;
        let (above, below) = (caret.y, self.height - top);
        let height = |popup: &Popup| (popup.items.len() + usize::from(popup.is_paged())) as f32 * line_height;
        let is_below = height(popup) <= below || height(popup) > above && below >= above;
        let room = ((if is_below { below } else { above }) / line_height) as usize;
        // 切り詰めたら、何番目かを出す段も要る
        let popup =
            popup.within(if height(popup) > room as f32 * line_height { room.max(2) - 1 } else { room });
        let widest = popup.items.iter().map(|s| measure.width(s)).fold(MIN_POPUP_WIDTH, f32::max);
        let width = (widest + PADDING * 2.).min(self.width);
        let height = height(&popup);
        let y = if is_below { top } else { caret.y - height };
        let x = self.cursor(caret, measure).x.min(self.width - width).max(0.);
        (PopupPlace { rect: Rect { x, y, width, height }, line_height, margin: PADDING }, popup)
    }
}
