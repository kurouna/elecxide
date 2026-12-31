//! 設定。値を持つ [`Settings`] と、項目の表 [`Setting`]。
//!
//! 読み込み、値の検査、`set-` `get-` と切り替えのコマンド、設定画面は、どれも表だけから作る。
//! 項目を足すときは、`Settings` に欄を、`table.rs` に 1 行を足せばよい。

mod field;
mod table;
mod values;

pub use field::{font_names, show_fonts};
pub use table::{SECTIONS, Section, Setting};
pub use values::{Crt, CursorShape, FONTS, ImeIndicator, InputMethod, PaperSize, Settings};
