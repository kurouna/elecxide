use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::listeners::{are_all, of_lsof};

pub const IGNORE_PATH_CASE: bool = true;
pub const KEYS: constants::keys::KeyNames = constants::keys::MACOS;
/// 設定によらない書体。
pub const FONTS: constants::ui::Fonts = constants::ui::MACOS_FONTS;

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
///
/// 見えるのは、同じ使い手のものだけ。別の使い手が一緒に聞いていても、分からない。別の使い手だけが聞いていれば、偽になる。
pub fn is_heard_only_by(port: u16, id: u32) -> bool {
    let mut command = Command::new("/usr/sbin/lsof");
    // 応えないネットワークのディスクで待たない (`-b`)。その断り書きは要らない (`-w`)
    command.args(["-nPbw", "-a", &format!("-i4TCP:{port}"), "-sTCP:LISTEN", "-Fp"]);
    // 途中で失敗した答えは、足りないかもしれない。誰もいないときも、失敗になる
    let answer = command.output().ok().filter(|output| output.status.success());
    are_all(answer.and_then(|answer| of_lsof(&String::from_utf8_lossy(&answer.stdout))), |owner| *owner == id)
}

/// 設定の場所は、環境ではなく OS が決める。
pub fn move_settings(_command: &mut Command, _root: &Path, _home: &Path) -> bool {
    false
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

pub(crate) fn pdf_browsers() -> Vec<PathBuf> {
    // 使う人だけに入れたものは、ホームの下にある
    let roots =
        [Some(PathBuf::from("/Applications")), crate::home_dir().map(|home| home.join("Applications"))];
    let of = |root: PathBuf| {
        ["Google Chrome", "Microsoft Edge", "Chromium"]
            .map(|name| root.join(format!("{name}.app/Contents/MacOS/{name}")))
    };
    roots.into_iter().flatten().flat_map(of).collect()
}
