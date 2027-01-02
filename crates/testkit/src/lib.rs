//! `Editor` を、画面もディスクも無しで動かす。
//!
//! 本文は `あ|い` のように書く。`|` がカーソル、`¦` が選択のもう一方の端。

mod drawn;
mod errands;
mod harness;
mod host;

use std::path::PathBuf;

pub use drawn::Boxes;
pub use harness::{FakeFile, FakeGit, Harness};
pub use host::{FakeHost, Leftward, SIZES, WIDE_FONT, WideBands};

pub const DEFAULT_KEYMAP: &str = include_str!("../../../assets/keymaps/default.json");

/// 試験のファイルを置くフォルダ。
pub fn root() -> PathBuf {
    if cfg!(windows) { r"C:\work".into() } else { "/work".into() }
}

/// Markdown のプレビューに出るはずの文字。
pub fn read_markdown(source: &str) -> String {
    document::typeset(&markdown::parse(source.to_owned())).text
}

/// `前 => キー => 後` をまとめて確かめる。
#[track_caller]
pub fn check(before: &str, keys: &str, after: &str) {
    let mut h = Harness::new(before);
    h.keys(keys);
    assert_eq!(h.state(), after, "{before:?} で {keys}");
}
