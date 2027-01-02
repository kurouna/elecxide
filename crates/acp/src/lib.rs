//! [Agent Client Protocol](https://agentclientprotocol.com/) v1 のつなぎ役。
//!
//! 1 行に 1 つの JSON-RPC を、`agent` の言葉に直す。ACP を知るのは、ここだけ。
//!
//! 知らない知らせや欄は、読み飛ばす。版が同じでも、相手によって欠けたり増えたりする。

mod client;
mod greeting;
mod historian;
mod message;
mod read;

pub use client::Client;
pub use historian::Historian;
