//! elecdex の置いた llama-server と PLaMo 3 Translate を、`translate` の翻訳につなぐところ。
//!
//! ファイルもプロセスも通信も、ここでは扱わない。中身を渡されて、決めるか読むだけ。

pub mod elecdex;
pub mod http;
mod launch;
mod origin;
mod prompt;
pub mod server;

pub use launch::{Launch, is_engine_variable};
pub use origin::{Origin, Refusal};
pub use prompt::{Prompt, STOPS, unshield};
