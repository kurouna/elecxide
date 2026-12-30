//! 書式のある文書。
//!
//! ```text
//! Markdown など ──(読む所)──▶ Document (木) ──typeset──▶ Sheet (行の並び) ──▶ 普通のバッファとして見せる
//! ```
//!
//! 読む所は `Document` を作るだけ、見せる所は `Sheet` を読むだけなので、どちらも片方だけを差し替えられる。

mod columns;
mod format;
mod model;
mod sheet;
mod typeset;

pub use columns::share;
pub use format::Format;
pub use model::{Align, Block, Content, Document, Item, Rich, TableRow};
pub use sheet::{Code, Column, Form, LineKind, LineLook, Sheet, Table};
pub use typeset::typeset;
