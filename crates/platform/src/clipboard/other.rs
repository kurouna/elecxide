//! 裏のスレッドから使う口の無い OS。使う側が、画面のものを使う。

use std::io;

/// 中身が変わるたびに変わる番号。`None` なら、この読み書きは使えない。
pub fn clipboard_version() -> Option<u32> {
    None
}

/// 文字が無ければ `None`。
pub fn read_clipboard() -> io::Result<Option<String>> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

/// 文字を入れ、入れた後の番号を返す。すぐに別のアプリが写していれば `None`。
pub fn write_clipboard(_: &str) -> io::Result<Option<u32>> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}
