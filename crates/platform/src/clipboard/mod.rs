//! 文字のクリップボード。
//!
//! 読み書きは、前に写したアプリの応答を待つことがある。画面のスレッドから呼ばない。`clipboard_version` だけは待たない。

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{clipboard_version, read_clipboard, write_clipboard};

#[cfg(not(windows))]
mod other;
#[cfg(not(windows))]
pub use other::{clipboard_version, read_clipboard, write_clipboard};
