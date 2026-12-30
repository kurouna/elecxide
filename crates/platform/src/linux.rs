use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const IGNORE_PATH_CASE: bool = false;
pub const FONTS: &[&str] = &["JetBrains Mono", "DejaVu Sans Mono", "Noto Sans Mono CJK JP"];

pub(crate) fn config_root() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| crate::home_dir().join(".config"), PathBuf::from)
}

pub(crate) use crate::unix::replace_file;
pub use crate::unix::{
    HOME_VARIABLE, LINE_ENDING, WATCH_BLOCKS_RENAME, color_title_bar, ime_writes_japanese, is_dir_link,
    on_ime_change, request_redraw, set_composition_area, toggle_ime,
};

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

pub(crate) fn browse_command(path: &Path) -> io::Result<Command> {
    let mut command = Command::new("xdg-open");
    command.arg(path);
    Ok(command)
}
