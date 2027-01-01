//! サイドバーの一覧の飾りの置き場所。文字の置き場所は変えず、空いている所だけを使う。

use constants::ui::{COUNT_HEIGHT, COUNT_PADDING, ICON_GAP, ICON_SIZE, PILL_GAP, PILL_INSET};
use editor::{Frame, Measure, OPEN_MARK, Rect, Role, Row, TextMeasure, WindowFrame, WindowId};

use crate::layout::geometry::{Geometry, contains};

/// ポインタの下の、色を変えて見せるもの。見た目だけで、選ぶ行は動かさない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointed {
    /// サイドバーの一覧の項目。`row` は、見えている段の番号。
    Item { window: WindowId, row: usize },
    /// サイドバーのスクロールバーのつまみ。
    Thumb(WindowId),
}

impl Geometry {
    /// 段の端から端まで。見出しの帯になる。
    pub fn band(&self, w: &WindowFrame, row: usize) -> Rect {
        Rect { y: self.row_y(w, row), height: w.line_height, ..w.body }
    }

    /// 選んだ行とポインタのある行の地。まわりを少し空ける。
    pub fn pill(&self, w: &WindowFrame, row: usize) -> Rect {
        let band = self.band(w, row);
        Rect {
            x: band.x + PILL_INSET,
            y: band.y + PILL_GAP,
            width: (band.width - PILL_INSET * 2.).max(0.),
            height: (band.height - PILL_GAP * 2.).max(0.),
        }
    }

    /// 上の段から下りてくる縦の線の、横の位置。上の段の、開け閉めの印の真ん中を通る。
    pub fn guides(&self, w: &WindowFrame, row: &Row, measure: &dyn TextMeasure) -> Vec<f32> {
        if row.depth == 0 {
            return Vec::new();
        }
        let measure = &*Measure::new(measure, w.typeface());
        let middle = self.row_x(w, row) + measure.width(OPEN_MARK) / 2.;
        row.marks_above().map(|at| (middle + row.arrangement.x_at(&row.text, at, measure)).floor()).collect()
    }

    /// ファイルの種類の絵。名前の前の、印の代わりに空けてある所に、名前に寄せて置く。
    pub fn file_icon(
        &self,
        w: &WindowFrame,
        row: usize,
        item: &Row,
        measure: &dyn TextMeasure,
    ) -> Option<Rect> {
        item.item.filter(|item| matches!(item.role, Role::File(_)))?;
        let measure = &*Measure::new(measure, w.typeface());
        let name = self.row_x(w, item) + item.arrangement.x_at(&item.text, item.blank().end, measure);
        let y = self.row_y(w, row) + ((w.line_height - ICON_SIZE) / 2.).round();
        Some(Rect { x: name - ICON_GAP - ICON_SIZE, y, width: ICON_SIZE, height: ICON_SIZE })
    }

    /// 件数を囲む所。文字は、囲まないときと同じ所にある。
    pub fn count_badge(
        &self,
        w: &WindowFrame,
        row: usize,
        item: &Row,
        measure: &dyn TextMeasure,
    ) -> Option<Rect> {
        item.item.filter(|item| item.is_count)?;
        let (x, _) = self.tail(w, item, measure)?;
        let text = w.body.x + w.body.width - w.right - x;
        // 1 桁でも、縦に長くしない
        let width = (text + COUNT_PADDING * 2.).max(COUNT_HEIGHT);
        let y = self.row_y(w, row) + ((w.line_height - COUNT_HEIGHT) / 2.).round();
        Some(Rect { x: x - (width - text) / 2., y, width, height: COUNT_HEIGHT })
    }

    /// 引いている間のつまみ。点がつまみから外れても、濃いままにする。
    pub fn held(&self, frame: &Frame, window: WindowId) -> Option<Pointed> {
        frame.windows.iter().any(|w| w.id == window && w.is_list).then_some(Pointed::Thumb(window))
    }

    /// 点にあるもの。候補の一覧や境目が手前にあれば、無い。
    pub fn pointed(&self, frame: &Frame, x: f32, y: f32) -> Option<Pointed> {
        let inside = |r: Rect| contains(r, x, y);
        let is_covered =
            self.choice_at(frame, x, y).is_some() || frame.borders.iter().any(|b| inside(self.grip(b)));
        let w = frame.windows.iter().find(|w| w.is_list && inside(w.body)).filter(|_| !is_covered)?;
        if let Some(thumb) = self.thumb(w).filter(|thumb| x >= thumb.x) {
            return inside(thumb).then_some(Pointed::Thumb(w.id));
        }
        let row = self.row_at(w, y).filter(|row| w.rows.get(*row).is_some_and(|row| row.item.is_some()))?;
        Some(Pointed::Item { window: w.id, row })
    }
}
