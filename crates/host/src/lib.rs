//! 編集器の外側: ファイル、文字コード、設定、配色、変換エンジン、裏の仕事。
//!
//! UI が持つのは [`Session`] だけ。

mod analyst;
pub mod clipboard;
mod clock;
pub mod codec;
mod conversion;
pub mod files;
pub mod folders;
pub mod input_method;
pub mod local;
pub mod process;
pub mod repository;
pub mod search;
mod session;
pub mod shelf;
mod store;
pub mod timers;
pub mod watcher;
pub mod worker;

pub use clock::{now, seed};
pub use conversion::{ChooseEngine, engine_of};
pub use session::{Paths, Request, Session, Wake};
