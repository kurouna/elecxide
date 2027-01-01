//! `Frame` の移り変わりから、カーソルと演出が知りたいことを取り出す。

use editor::{BufferId, Frame, Row, WindowFrame, WindowId};
use effects::{Area, Point, Scene, Seen};
use style::Color;

use crate::layout::geometry::{CaretPlace, Geometry};

/// カーソルのある所。変われば、演出を始めからにする。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Pane(WindowId, BufferId),
    Prompt,
}

/// `Frame` と、その置き方。
#[derive(Clone, Copy, Debug)]
pub struct Shown<'a> {
    pub frame: &'a Frame,
    pub geometry: Geometry,
}

/// カーソルを表す点。左端の真ん中。
pub fn center(caret: &CaretPlace) -> Point {
    Point::new(caret.rect.x, caret.rect.y + caret.rect.height / 2.)
}

fn pane(frame: &Frame, place: Place) -> Option<&WindowFrame> {
    let Place::Pane(window, buffer) = place else { return None };
    frame.windows.iter().find(|w| w.id == window && w.buffer == buffer)
}

/// 本文が画面の上でずれた量。前と後の両方に見えている段の動きから求める。
///
/// 同じ段が無いほど離れたら、送った向きに画面の外まで。
fn shift(old: (&WindowFrame, Geometry), new: (&WindowFrame, Geometry)) -> Point {
    let ((was, before), (now, after)) = (old, new);
    let across = (now.rect.x + now.gutter) - (was.rect.x + was.gutter);
    let grown = now.line_count.wrapping_sub(was.line_count);
    // 画面より上で行が増減したら、見えている行の番号だけが変わる。同じ文字の行は並ぶので、初めの行だけでは決められない。
    // 空行ばかりの画面を送ったときだけは見分けが付かず、動いていないと見なす
    let is_renumbered =
        grown != 0
            && was.rows.iter().zip(&now.rows).all(|(a, b)| {
                b.line == a.line.wrapping_add(grown) && (&a.text, a.start) == (&b.text, b.start)
            });
    let renumbered = if is_renumbered { grown } else { 0 };
    let kept = was.rows.iter().enumerate().find_map(|(i, row)| {
        let line = row.line.wrapping_add(renumbered);
        let is_same = |r: &Row| (r.line, r.start, r.is_inserted) == (line, row.start, row.is_inserted);
        let j = now.rows.iter().position(is_same)?;
        Some(after.row_y(now, j) - before.row_y(was, i))
    });
    let first = |w: &WindowFrame| w.rows.first().map_or((0, 0), |r| (r.line, r.start));
    let down = kept.unwrap_or_else(|| {
        let ((from, _), (to, _)) = (first(was), first(now));
        let away = (from.abs_diff(to) as f32 * now.line_height).max(now.body.height);
        if first(now) > first(was) { -away } else { away }
    });
    Point::new(across, down)
}

/// 今の見え方。`old` は前に見せたもの、`caret` は `new` のカーソル。
pub fn seen(
    old: Option<Shown<'_>>,
    new: Shown<'_>,
    caret: Option<&CaretPlace>,
    background: Color,
) -> Option<Seen<Place>> {
    let active = || new.frame.windows.iter().find(|w| w.is_active);
    let (key, area) = match caret {
        Some(caret) => (caret.place, caret.pane),
        None => {
            let w = active()?;
            (Place::Pane(w.id, w.buffer), w.body)
        }
    };
    let moved = old.and_then(|old| {
        Some(shift((pane(old.frame, key)?, old.geometry), (pane(new.frame, key)?, new.geometry)))
    });
    let pane = Area { x: area.x, y: area.y, width: area.width, height: area.height };
    // カーソルの高さは、その段の高さ
    let line_height = caret.map_or_else(|| active().map_or(0., |w| w.line_height), |c| c.rect.height);
    let scene = Scene { pane, line_height, background };
    Some(Seen { key, scene, caret: caret.map(center), shift: moved.unwrap_or_default() })
}
