use std::fs::FileType;
use std::path::{Path, PathBuf};
use std::process::Command;

use raw_window_handle::HasWindowHandle;

use crate::Area;

pub const HOME_VARIABLE: &str = "HOME";
pub const LINE_ENDING: &str = "\n";
pub const IGNORE_PATH_CASE: bool = true;
pub const FONTS: &[&str] = &["JetBrains Mono", "Menlo", "Hiragino Sans"];

pub(crate) fn config_root() -> PathBuf {
    crate::home_dir().join("Library").join("Application Support")
}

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
