use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::listeners::{are_all, of_proc};

pub const IGNORE_PATH_CASE: bool = false;
pub const KEYS: constants::keys::KeyNames = constants::keys::LINUX;
/// 設定によらない書体。
pub const FONTS: constants::ui::Fonts = constants::ui::LINUX_FONTS;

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

/// 設定をホームの下に置く子に、設定の場所として `root` を、ホームとして `home` を使わせる。できない OS では `false`。
///
/// 設定の場所より、ホームにある昔ながらのフォルダ (`~/.mozc` など) を先に見るものがある。`home` には、それの無い所を渡す。
pub fn move_settings(command: &mut Command, root: &Path, home: &Path) -> bool {
    command.env("XDG_CONFIG_HOME", root).env("HOME", home);
    true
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

pub(crate) fn pdf_browsers() -> Vec<PathBuf> {
    const PROGRAMS: [&str; 6] = [
        "google-chrome-stable",
        "google-chrome",
        "chromium",
        "chromium-browser",
        "microsoft-edge-stable",
        "microsoft-edge",
    ];
    PROGRAMS.iter().filter_map(|program| crate::process::on_path(program.as_ref())).collect()
}
