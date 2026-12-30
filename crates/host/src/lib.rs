//! 編集器の外側: ファイル、文字コード、設定、配色、変換エンジン、裏の仕事。
//!
//! UI が持つのは [`Session`] だけ。

pub mod codec;
pub mod files;
mod highlighter;
pub mod input_method;
mod session;
mod settings;
mod theme;
mod worker;

pub use session::{Paths, Request, Session, Wake};
pub use settings::{InputMethod, Settings};
pub use theme::{Color, Style, Theme};
