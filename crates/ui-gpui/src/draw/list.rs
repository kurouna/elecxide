//! サイドバーの一覧の飾り。色はどれも配色から引く。

use constants::ui::{BORDER, EDGE, HOVER, PILL_RADIUS, QUIET, SECTION, SHADE};
use editor::{Rect, Role, Row, WindowFrame};
use gpui::{App, BorderStyle, Window, fill, outline, px};
use style::{Face, Part};

use crate::draw::icons;
use crate::draw::paint::{Painter, bounds, hsla};
use crate::layout::list::Pointed;

impl Painter {
    /// 段の地。見出しは端から端まで、選んだ行は角を丸めて、まわりを少し空ける。
    pub(super) fn list_ground(&self, w: &WindowFrame, at: usize, row: &Row, window: &mut Window) {
        if row.item.is_some_and(|item| item.role == Role::Heading) {
            let band = self.theme.color(Part::Foreground).faded(SECTION);
            window.paint_quad(fill(bounds(self.geometry.band(w, at)), hsla(band)));
        }
        if let Some(color) = row.tint.and_then(|tint| self.theme.style(tint).background) {
            let place = self.geometry.pill(w, at);
            self.pill(place, color, window);
            // 打っていない一覧の地は薄く、見出しの帯やポインタの行と見分けにくいので、囲む
            if row.tint == Some(Face::CurrentLine) {
                let edge = hsla(self.theme.color(Part::Foreground).faded(EDGE));
                window.paint_quad(
                    outline(bounds(place), edge, BorderStyle::Solid).corner_radii(px(PILL_RADIUS)),
                );
            }
        }
        if let Some(badge) = self.geometry.count_badge(w, at, row, &self.metrics) {
            let ground = self.theme.color(Part::Foreground).faded(SHADE);
            let badge = fill(bounds(badge), hsla(ground)).corner_radii(px(badge.height / 2.));
            window.paint_quad(badge);
        }
    }

    fn pill(&self, at: Rect, color: style::Color, window: &mut Window) {
        window.paint_quad(fill(bounds(at), hsla(color)).corner_radii(px(PILL_RADIUS)));
    }

    /// 文字の横の、縦の線とファイルの種類の絵。
    pub(super) fn list_marks(
        &self,
        w: &WindowFrame,
        at: usize,
        row: &Row,
        window: &mut Window,
        cx: &mut App,
    ) {
        let line = self.theme.style(Face::Line).color.unwrap_or(self.theme.color(Part::LineNumber));
        for x in self.geometry.guides(w, row, &self.metrics) {
            let guide = Rect { x, width: BORDER, ..self.geometry.band(w, at) };
            window.paint_quad(fill(bounds(guide), hsla(line)));
        }
        if let Some(Role::File(kind)) = row.item.map(|item| item.role)
            && let Some(place) = self.geometry.file_icon(w, at, row, &self.metrics)
        {
            let (drawing, face) = icons::of_file(kind);
            let color = face.and_then(|face| self.theme.style(face).color);
            let color = color.unwrap_or(self.theme.color(Part::Foreground).faded(QUIET));
            self.drawing(drawing, place, color, window, cx);
        }
    }

    /// ポインタの下のもの。本文の上に薄く重ねるので、本文は描き直さずに済む。
    pub(super) fn pointed(&self, pointed: Pointed, window: &mut Window) {
        let (Pointed::Item { window: id, .. } | Pointed::Thumb(id)) = pointed;
        let Some(w) = self.frame.windows.iter().find(|w| w.id == id) else { return };
        window.with_content_mask(
            Some(gpui::ContentMask { bounds: bounds(w.body) }),
            |window| match pointed {
                Pointed::Item { row, .. } => {
                    let shade = self.theme.color(Part::Foreground).faded(HOVER);
                    self.pill(self.geometry.pill(w, row), shade, window);
                }
                // 同じ色を重ねて、濃くする
                Pointed::Thumb(_) => self.thumb(w, window),
            },
        );
    }
}
