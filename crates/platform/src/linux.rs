use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::listeners::{are_all, of_proc};

pub const IGNORE_PATH_CASE: bool = false;
/// 「変換」のキーを、gpui がどのキーとして渡すか。
pub const CONVERT_KEY: Option<&str> = None;
/// 「半角/全角」のキーを、gpui がどのキーとして渡すか。
pub const WIDTH_KEY: Option<&str> = None;
/// 等幅の書体。設定のものがどれも無いときと、設定のものに無い文字と、ミニバッファに使う。
pub const FONTS: &[&str] = &["DejaVu Sans Mono", "Noto Sans Mono CJK JP"];
/// 帯の書体。先にあるものを使う。
pub const BAR_FONTS: &[&str] = &[".SystemUIFont", "Noto Sans", "DejaVu Sans", "Noto Sans CJK JP"];

pub(crate) fn config_root() -> Option<PathBuf> {
    crate::folder_named("XDG_CONFIG_HOME").or_else(|| Some(crate::home_dir()?.join(".config")))
}

// 名前を並べると、足したときに忘れる。外に見せるものは `lib.rs` が選ぶ
pub use crate::unix::*;

pub(crate) fn reveal_command(path: &Path) -> Command {
    // ファイルを選んで見せる決まった方法が無いので、フォルダを開く
    let mut command = Command::new("xdg-open");
    command.arg(path.parent().unwrap_or(path));
    command
}

/// この PC の IPv4 のポート `port` を聞いているのが、プロセス `id` だけか。
pub fn is_heard_only_by(port: u16, id: u32) -> bool {
    let sockets = fs::read_to_string("/proc/net/tcp").ok().and_then(|table| of_proc(&table, port));
    let Ok(open) = fs::read_dir(format!("/proc/{id}/fd")) else { return false };
    let open: Vec<_> = open.flatten().filter_map(|entry| fs::read_link(entry.path()).ok()).collect();
    are_all(sockets, |socket| open.contains(&PathBuf::from(format!("socket:[{socket}]"))))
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
