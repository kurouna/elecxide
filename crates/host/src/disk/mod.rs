//! ディスクとのやり取り: 読み書き、文字コード、フォルダの比較と検索、設定のファイル、見張り。

pub mod codec;
pub mod files;
pub mod folders;
pub mod ignored;
mod latin;
pub mod local;
pub mod scratch;
pub mod search;
pub(crate) mod store;
pub mod watcher;
mod wide;
