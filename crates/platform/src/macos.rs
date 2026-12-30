use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const IGNORE_PATH_CASE: bool = true;
pub const FONTS: &[&str] = &["JetBrains Mono", "Menlo", "Hiragino Sans"];

pub(crate) fn config_root() -> PathBuf {
    crate::home_dir().join("Library").join("Application Support")
}

pub(crate) use crate::unix::replace_file;
pub use crate::unix::{
    HOME_VARIABLE, LINE_ENDING, WATCH_BLOCKS_RENAME, color_title_bar, ime_writes_japanese, is_dir_link,
    on_ime_change, request_redraw, set_composition_area, toggle_ime,
};

/// OS のファイルの一覧で見せる。
pub fn reveal(path: &Path) {
    let _ = Command::new("open").arg("-R").arg(path).spawn();
}

/// ごみ箱に入れる。
pub(crate) fn trash(path: &Path) -> io::Result<()> {
    let done = Command::new("/usr/bin/trash").arg(path).status()?;
    if done.success() { Ok(()) } else { Err(io::Error::other("trash failed")) }
}

pub(crate) fn browse_command(path: &Path) -> io::Result<Command> {
    let mut command = Command::new("open");
    command.arg(path);
    Ok(command)
}
