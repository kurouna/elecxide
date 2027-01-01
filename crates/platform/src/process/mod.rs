//! 子プロセスと、OS のシェル。

#[cfg(unix)]
#[path = "unix.rs"]
mod os;
#[cfg(windows)]
#[path = "windows.rs"]
mod os;

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

/// `line` の最初の語のプログラムが、`PATH` にあるか。シェルに組み込みのものは、無いことになる。
pub fn is_on_path(line: &str) -> bool {
    let line = line.trim_start();
    let name = match line.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next(),
        None => line.split_whitespace().next(),
    };
    on_path(Path::new(name.unwrap_or_default())).is_some()
}

/// `PATH` にあるプログラム。フォルダまで書いてあれば、そこだけを見る。
pub(crate) fn on_path(name: &Path) -> Option<PathBuf> {
    let there = |file: &Path| {
        os::EXTENSIONS.iter().find_map(|extension| {
            let mut file = file.as_os_str().to_owned();
            file.push(extension);
            Some(PathBuf::from(file)).filter(|file| file.is_file())
        })
    };
    if name.components().count() != 1 {
        return there(name);
    }
    let folders = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&folders).find_map(|folder| there(&folder.join(name)))
}

pub use os::{
    command_line, hide_console, ignore_current_dir, legacy_encoding, send_interrupt, shell, typed_encoding,
};

/// 子の出力を聞いている印。手放すと、読む側は終わりに着く。
///
/// 子が終わっても、子の起こしたものが出力の口をつかんだまま残ることがある。読むスレッドがそれを待ち続けないように、こちらから閉じる。
#[derive(Debug)]
pub struct Listening(#[allow(dead_code, reason = "手放すときに働く")] os::Listening);

/// これから起こす子の出力を読む口。起こした後は `command` を手放す。持っている間は、終わりに着かない。
pub fn listen(command: &mut Command) -> io::Result<(impl Read + Send + use<>, Listening)> {
    let (reader, theirs, listening) = os::pipe()?;
    command.stdout(theirs);
    Ok((reader, Listening(listening)))
}

/// 自分の写しをこの引数と子の番号で起こすと、`send_interrupt` だけをして終わる約束。
pub const INTERRUPT: &str = "--interrupt";

/// 子プロセスと、それが起こしたものすべて。
///
/// 終わるのを待つ `Child` は別のスレッドに渡してよい。
pub struct Tree(os::Tree);

impl Tree {
    /// 手放しても、動いているものは終わらない。
    pub fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        os::prepare(command);
        let child = command.spawn()?;
        let tree = os::Tree::of(&child);
        Ok((child, Self(tree)))
    }

    /// 自分が終わるか手放せば、子も、子が起こしたものも終わる (Windows だけ)。`release` を呼べば、残す。
    pub fn spawn_tied(command: &mut Command) -> io::Result<(Child, Self)> {
        let (child, tree) = Self::spawn(command)?;
        tree.0.tie(true);
        Ok((child, tree))
    }

    /// 子が起こしたもので、まだ動いているものは、このまま残す。
    pub fn release(&self) {
        self.0.tie(false);
    }

    pub fn kill(&self) {
        self.0.kill();
    }

    /// `Ctrl+C` を打ったことにする。`program` は、`INTERRUPT` の約束を守る自分の写し。
    pub fn interrupt(&self, program: &Path) -> io::Result<()> {
        self.0.interrupt(program)
    }
}
