//! OS で違うことのすべて。どの OS にも同じ名前の関数を置き、無い機能は何もしない。
//!
//! OS を分ける `cfg` と `unsafe` は、このクレートの外に書かない。

use std::io;
use std::path::{Path, PathBuf};

#[cfg(unix)]
mod unix;

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod os;
#[cfg(windows)]
#[path = "windows.rs"]
mod os;
#[cfg(not(any(windows, target_os = "macos")))]
#[path = "linux.rs"]
mod os;

mod process;

pub use process::{
    INTERRUPT, Tree, command_line, hide_console, ignore_current_dir, is_on_path, legacy_encoding,
    send_interrupt, shell,
};

pub use os::{
    FONTS, HOME_VARIABLE, IGNORE_PATH_CASE, LINE_ENDING, WATCH_BLOCKS_RENAME, color_title_bar,
    ime_writes_japanese, is_dir_link, on_ime_change, request_redraw, reveal, set_composition_area,
    toggle_ime,
};

/// 設定を置くフォルダの名前。
const APP_DIR: &str = "gpuixzy";

/// ウィンドウの中の長方形。物理ピクセル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

pub fn home_dir() -> PathBuf {
    std::env::var_os(HOME_VARIABLE).map(PathBuf::from).unwrap_or_default()
}

/// 設定と、変換エンジンの学習を置くフォルダ。
pub fn config_dir() -> PathBuf {
    os::config_root().join(APP_DIR)
}

/// ただ 1 つのものを指しているか。`*` や `?` があると、合うものすべてを消す OS がある。
pub fn is_exact(path: &Path) -> bool {
    path.is_absolute() && path.file_name().is_some() && !path.to_string_lossy().contains(['*', '?', '\0'])
}

/// ごみ箱に入れる。
pub fn trash(path: &Path) -> io::Result<()> {
    if is_exact(path) { os::trash(path) } else { Err(io::Error::from(io::ErrorKind::InvalidInput)) }
}
