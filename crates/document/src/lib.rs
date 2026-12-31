//! 書式のある文書。
//!
//! ```text
//! Markdown など ──(読む所)──▶ Document (木) ──typeset──▶ Sheet (行の並び) ──▶ 普通のバッファとして見せる
//! ```
//!
//! 読む所は `Document` を作るだけ、見せる所は `Sheet` を読むだけなので、どちらも片方だけを差し替えられる。

mod columns;
mod diagram;
mod drawings;
mod figure;
mod format;
mod model;
mod picture;
mod sheet;
mod typeset;

pub use columns::share;
pub use diagram::{Diagrams, Draw, Fault, Ink, typeset_with_diagrams};
pub use drawings::{Drawings, Tools, illustrate, typeset_with_drawings};
pub use figure::{Fetch, Figure, Figures, FileMark, Unseen};
pub use format::Format;
pub use model::{Align, Block, Content, Document, Item, Rich, TableRow};
pub use picture::{Picture, PictureFormat, PictureSource, Place, first_frame};
pub use sheet::{Code, Column, Form, LineKind, LineLook, Sheet, Table};
pub use typeset::typeset;
