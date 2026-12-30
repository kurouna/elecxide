use std::fs::FileType;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use raw_window_handle::HasWindowHandle;

use crate::Area;

pub const HOME_VARIABLE: &str = "HOME";
pub const LINE_ENDING: &str = "\n";
pub const IGNORE_PATH_CASE: bool = false;
/// 見張っているフォルダの、上のフォルダの名前を変えられないか。
pub const WATCH_BLOCKS_RENAME: bool = false;
pub const FONTS: &[&str] = &["JetBrains Mono", "DejaVu Sans Mono", "Noto Sans Mono CJK JP"];

pub(crate) fn config_root() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| crate::home_dir().join(".config"), PathBuf::from)
}

pub use crate::unix::Tree;

pub fn hide_console(_command: &mut Command) {}

pub fn is_dir_link(file_type: FileType, path: &Path) -> bool {
    file_type.is_symlink() && path.is_dir()
}

pub fn request_redraw(_window: &impl HasWindowHandle) {}

pub fn set_composition_area(_window: &impl HasWindowHandle, _area: Area) {}

pub fn toggle_ime(_window: &impl HasWindowHandle) {}

pub fn ime_writes_japanese(_window: &impl HasWindowHandle) -> Option<bool> {
    None
}

pub fn on_ime_change(_window: &impl HasWindowHandle, _notify: impl Fn() + 'static) {}

pub fn color_title_bar(_window: &impl HasWindowHandle, _background: [u8; 3], _text: [u8; 3], _dark: bool) {}

/// OS のファイルの一覧で見せる。
pub fn reveal(path: &Path) {
    // ファイルを選んで見せる決まった方法が無いので、フォルダを開く
    let dir = path.parent().unwrap_or(path);
    let _ = Command::new("xdg-open").arg(dir).spawn();
}

/// ごみ箱に入れる。
pub(crate) fn trash(path: &Path) -> io::Result<()> {
    let done = Command::new("gio").arg("trash").arg("--").arg(path).status()?;
    if done.success() { Ok(()) } else { Err(io::Error::other("gio trash failed")) }
}
