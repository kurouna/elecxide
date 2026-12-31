use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::listeners::of_lsof;

pub const IGNORE_PATH_CASE: bool = true;
pub const FONTS: &[&str] = &["JetBrains Mono", "Menlo", "Hiragino Sans"];

pub(crate) fn config_root() -> Option<PathBuf> {
    Some(crate::home_dir()?.join("Library").join("Application Support"))
}

// 名前を並べると、足したときに忘れる。外に見せるものは `lib.rs` が選ぶ
pub use crate::unix::*;

pub(crate) fn reveal_command(path: &Path) -> Command {
    let mut command = Command::new("open");
    command.arg("-R").arg(path);
    command
}

/// この PC の IPv4 のポート `port` を聞いているのが、プロセス `id` だけか。
pub fn is_heard_only_by(port: u16, id: u32) -> bool {
    let mut command = Command::new("/usr/sbin/lsof");
    command.args(["-nP", "-a", &format!("-i4TCP:{port}"), "-sTCP:LISTEN", "-Fp"]);
    let answer = command.output().map(|output| output.stdout).unwrap_or_default();
    let owners = of_lsof(&String::from_utf8_lossy(&answer));
    !owners.is_empty() && owners.iter().all(|owner| *owner == id)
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
