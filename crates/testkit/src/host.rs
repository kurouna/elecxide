//! 画面と OS の代わり。

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use editor::{Cells, DateTime, Host, Sizes, TextMeasure, Typeface};

/// 試験の時計。
const NOW: DateTime =
    DateTime { year: 2026, month: 3, day: 4, hour: 5, minute: 6, second: 7, millisecond: 0 };

pub struct FakeHost {
    pub clipboard: Option<String>,
    /// `set_clipboard` で最後に入ったもの。
    ours: Option<String>,
    pub now: DateTime,
    pub uptime: Duration,
    pub seed: u64,
    measure: Cells,
    /// 幅を測った回数。本物は、測るたびに文字を並べるので遅い。
    pub measured: Cell<usize>,
    /// どの行も、右から左へ書く。
    pub is_leftward: bool,
}

impl Default for FakeHost {
    fn default() -> Self {
        Self::new(4)
    }
}

impl FakeHost {
    pub(crate) fn new(tab_width: usize) -> Self {
        Self {
            clipboard: None,
            ours: None,
            now: NOW,
            uptime: Duration::ZERO,
            seed: 0,
            measure: Cells { tab_width },
            measured: Cell::new(0),
            is_leftward: false,
        }
    }
}

impl TextMeasure for FakeHost {
    fn x_at(&self, line: &str, byte: usize) -> f32 {
        if self.is_leftward { Leftward(self.measure).x_at(line, byte) } else { self.measure.x_at(line, byte) }
    }

    fn width(&self, line: &str) -> f32 {
        self.measured.update(|n| n + 1);
        self.measure.width(line)
    }

    fn span(&self, line: &str, range: Range<usize>) -> (f32, f32) {
        if self.is_leftward {
            Leftward(self.measure).span(line, range)
        } else {
            self.measure.span(line, range)
        }
    }

    fn byte_at(&self, line: &str, x: f32) -> usize {
        if self.is_leftward { Leftward(self.measure).byte_at(line, x) } else { self.measure.byte_at(line, x) }
    }

    /// `WIDE_FONT` なら、どの文字も倍の幅にする。
    fn in_typeface(&self, typeface: Typeface<'_>) -> Option<Rc<dyn TextMeasure>> {
        (typeface == Typeface::Text(&[WIDE_FONT.into()]))
            .then(|| Rc::new(Doubled(self.measure)) as Rc<dyn TextMeasure>)
    }
}

pub const WIDE_FONT: &str = "Beta Mono";

/// 試験の画面の、帯の寸法。1 段と 1 桁ずつ。
pub const SIZES: Sizes = Sizes {
    tabs: 1.,
    mode_line: 1.,
    bottom: 1.,
    bottom_margin: 1.,
    text_margin: 1.,
    text_edge: 0.,
    list_line: 1.,
    list_margin: 1.,
};

struct Doubled(Cells);

impl TextMeasure for Doubled {
    fn x_at(&self, line: &str, byte: usize) -> f32 {
        self.0.x_at(line, byte) * 2.
    }

    fn width(&self, line: &str) -> f32 {
        self.0.width(line) * 2.
    }

    fn span(&self, line: &str, range: Range<usize>) -> (f32, f32) {
        let (left, right) = self.0.span(line, range);
        (left * 2., right * 2.)
    }

    fn byte_at(&self, line: &str, x: f32) -> usize {
        self.0.byte_at(line, x / 2.)
    }
}

impl Host for FakeHost {
    fn clipboard(&mut self) -> Option<String> {
        self.clipboard.clone().filter(|text| self.ours.as_ref() != Some(text))
    }

    fn set_clipboard(&mut self, text: &str) {
        self.clipboard = Some(text.to_owned());
        self.ours = self.clipboard.clone();
    }

    fn now(&self) -> DateTime {
        self.now
    }

    /// 協定世界時のまま読む。
    fn local_time(&self, time: &str) -> Option<DateTime> {
        let number = |at: std::ops::Range<usize>| time.get(at)?.parse::<u8>().ok();
        Some(DateTime {
            year: time.get(0..4)?.parse().ok()?,
            month: number(5..7)?,
            day: number(8..10)?,
            hour: number(11..13)?,
            minute: number(14..16)?,
            ..DateTime::default()
        })
    }

    fn uptime(&self) -> Duration {
        self.uptime
    }

    fn seed(&self) -> u64 {
        self.seed
    }
}

/// 本文のほか (帯、ミニバッファ、一覧) の文字だけが倍の幅。本文の書体と取り違えていれば、場所がずれる。
pub struct WideBands(pub Cells);

impl TextMeasure for WideBands {
    fn x_at(&self, line: &str, byte: usize) -> f32 {
        self.0.x_at(line, byte)
    }

    fn width(&self, line: &str) -> f32 {
        self.0.width(line)
    }

    fn span(&self, line: &str, range: Range<usize>) -> (f32, f32) {
        self.0.span(line, range)
    }

    fn byte_at(&self, line: &str, x: f32) -> usize {
        self.0.byte_at(line, x)
    }

    fn in_typeface(&self, typeface: Typeface<'_>) -> Option<Rc<dyn TextMeasure>> {
        let is_band = !matches!(typeface, Typeface::Text(_));
        is_band.then(|| Rc::new(Doubled(self.0)) as Rc<dyn TextMeasure>)
    }
}

/// 右から左へ書く行の測り方。
pub struct Leftward(pub Cells);

impl TextMeasure for Leftward {
    fn x_at(&self, line: &str, byte: usize) -> f32 {
        self.width(line) - self.0.x_at(line, byte)
    }

    fn width(&self, line: &str) -> f32 {
        self.0.width(line)
    }

    fn span(&self, line: &str, range: Range<usize>) -> (f32, f32) {
        (self.x_at(line, range.end), self.x_at(line, range.start))
    }

    fn byte_at(&self, line: &str, x: f32) -> usize {
        let from_right = self.width(line) - x;
        // 右端の文字は行の始まり。その右を押すと、本物は行末と答える
        if from_right <= 0. { line.len() } else { self.0.byte_at(line, from_right - 0.5) }
    }
}
