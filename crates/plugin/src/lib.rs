//! プラグインとのやり取り。何で書かれ、どう動かすかは知らない。
//!
//! ```text
//! 編集器 ──Order──▶ 動かす所 (Runtime / Program) ──JSON──▶ プラグイン
//! 編集器 ◀─Answer─ 動かす所 ◀──JSON──
//! ```
//!
//! プラグインは、本文の写し ([`Input`]) を受けて、どう変えるか ([`Output`]) を返すだけの計算。返ったものは、
//! 本文に合うかを [`Output::check`] で確かめ、編集器が加えられる形 ([`Change`]) にする。
//! 動かし方を替えるときは、`Runtime` と `Program` を 1 組書けばよく、編集器は変わらない。

mod brake;
mod change;
mod input;
mod json;
mod manifest;
mod order;
mod output;
mod runtime;

pub use brake::Brake;
pub use change::Change;
pub use input::Input;
pub use json::readable;
pub use manifest::{Command, Manifest};
pub use order::{Answer, Found, Order};
pub use output::{Edit, Output};
pub use runtime::{Program, Runtime};
