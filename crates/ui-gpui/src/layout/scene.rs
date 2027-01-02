//! 今の画面のどこに何があるか。ポインタの下を尋ねる口は、ここだけ。
//!
//! カーソルのそばに出すものは `Frame` に無く、いちばん手前に重なる。尋ねる所ごとに除くと、どこかで後ろのものに届く。

use editor::{Frame, Rect, TextMeasure, WindowFrame, WindowId};

use crate::layout::geometry::{Geometry, Hit, Pointer, contains};
use crate::layout::list::Pointed;

pub struct Scene<'a> {
    pub geometry: Geometry,
    pub frame: &'a Frame,
    pub measure: &'a dyn TextMeasure,
    /// カーソルのそばに出しているもの。押しても何も起きない。
    pub popup: Option<Rect>,
}

impl Scene<'_> {
    fn is_covered(&self, x: f32, y: f32) -> bool {
        self.popup.is_some_and(|popup| contains(popup, x, y))
    }

    pub fn hit(&self, (x, y): (f32, f32)) -> Option<Hit> {
        if self.is_covered(x, y) { None } else { self.geometry.hit(self.frame, self.measure, x, y) }
    }

    /// ペイン。モードラインも入る。
    pub fn pane(&self, (x, y): (f32, f32)) -> Option<&WindowFrame> {
        self.frame.windows.iter().find(|w| contains(w.rect, x, y)).filter(|_| !self.is_covered(x, y))
    }

    /// 目立たせるもの。
    pub fn pointed(&self, (x, y): (f32, f32)) -> Option<Pointed> {
        if self.is_covered(x, y) { None } else { self.geometry.pointed(self.frame, x, y) }
    }

    /// コードのかたまり。
    pub fn code(&self, (x, y): (f32, f32)) -> Option<(WindowId, usize)> {
        let w = self.geometry.body_at(self.frame, x, y).filter(|_| !self.is_covered(x, y))?;
        Some((w.id, self.geometry.code_at(w, x, y)?))
    }

    /// ポインタの形が変わる所。後のものほど手前。
    pub fn pointers(&self, is_on_button: bool) -> Vec<(Rect, Pointer)> {
        let mut all = self.geometry.pointers(self.frame, self.measure, is_on_button);
        all.extend(self.popup.map(|popup| (popup, Pointer::Plain)));
        all
    }
}
