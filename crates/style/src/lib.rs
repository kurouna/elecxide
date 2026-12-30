//! 色と書体。意味 (`Face`、`Part`) と、それに実際の色を割り当てる配色 (`Theme`)。

mod color;
mod names;
mod paint;
mod theme;

pub use color::Color;
pub use names::{Face, Part};
pub use paint::segments;
pub use theme::Theme;

/// 文字の見た目。`None` は、下にある色のまま。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub color: Option<Color>,
    pub background: Option<Color>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// 取り消し線。
    pub strike: bool,
}
