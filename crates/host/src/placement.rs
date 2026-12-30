//! ウィンドウを置く所。次に起動したときも、同じ所に同じ大きさで開く。

use constants::ui::{WINDOW_MIN, WINDOW_SIZE};
use editor::Rect;
use serde_json::{Value, json};

/// 1 枚の画面。
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// つなぎ直しても変わらない名前。
    pub name: Option<String>,
    /// ウィンドウを置ける所。
    pub area: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    /// どの画面の座標か。倍率の違う画面があると、座標だけでは決まらない。
    pub screen: Option<String>,
    /// 最大化していないときの場所。
    pub area: Rect,
    pub is_maximized: bool,
}

impl Placement {
    /// 覚えておいたもの。使えない値なら `None`。
    pub fn read(value: &Value) -> Option<Self> {
        let number = |key| value.get(key)?.as_f64().map(|n| n as f32).filter(|n| n.is_finite());
        let area =
            Rect { x: number("x")?, y: number("y")?, width: number("width")?, height: number("height")? };
        Some(Self {
            screen: value.get("screen").and_then(Value::as_str).map(str::to_owned),
            area,
            is_maximized: value.get("isMaximized").and_then(Value::as_bool).unwrap_or(false),
        })
    }

    pub fn write(&self) -> Value {
        let Rect { x, y, width, height } = self.area;
        json!({
            "screen": self.screen,
            "x": x,
            "y": y,
            "width": width,
            "height": height,
            "isMaximized": self.is_maximized,
        })
    }

    /// 今ある画面 (先頭は主な画面) での場所と、その画面の番号。
    ///
    /// 画面が外されたか狭くなって、引いて動かせる所が見えなくなるなら、画面の真ん中に戻す。
    pub fn on(saved: Option<&Self>, screens: &[Screen]) -> Option<(usize, Rect)> {
        let is_same = |s: &Screen| s.name.is_some() && saved.is_some_and(|saved| saved.screen == s.name);
        let at = screens.iter().position(is_same);
        let screen = screens.get(at.unwrap_or(0))?.area;
        let area = saved.map_or(Rect { width: WINDOW_SIZE.0, height: WINDOW_SIZE.1, ..screen }, |s| s.area);
        let (width, height) = (area.width.max(WINDOW_MIN.0), area.height.max(WINDOW_MIN.1));
        let (x, y) = (area.x + width / 2., area.y + height / 2.);
        let is_reachable = (screen.x..screen.x + screen.width).contains(&x)
            && (screen.y..screen.y + screen.height).contains(&y)
            && area.y >= screen.y;
        if saved.is_some() && at.is_some() && is_reachable {
            return Some((at.unwrap_or(0), Rect { width, height, ..area }));
        }
        let (width, height) = (width.min(screen.width), height.min(screen.height));
        let x = screen.x + (screen.width - width) / 2.;
        let y = screen.y + (screen.height - height) / 2.;
        Some((at.unwrap_or(0), Rect { x, y, width, height }))
    }
}
