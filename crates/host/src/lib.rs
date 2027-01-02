//! 編集器の外側: ファイル、文字コード、設定、配色、変換エンジン、裏の仕事。
//!
//! UI が持つのは [`Session`] だけ。

mod analyst;
mod arguments;
pub mod backlog;
pub mod bundled;
pub mod clipboard;
mod clock;
mod disk;
pub mod input_method;
pub mod placement;
pub mod plugins;
pub mod process;
pub mod repository;
mod session;
pub mod shelf;
pub mod timers;
pub mod translation;
pub mod worker;

pub use arguments::Arguments;
pub use clock::{local_time, now, seed, uptime};
pub use disk::{codec, files, folders, ignored, local, scratch, search, watcher};
pub use input_method::conversion::ChooseEngine;
pub use input_method::engines::engine_of;
pub use input_method::lexicon;
pub use session::{Paths, Request, Session, Wake};
