//! エンジンのプロセスを起こすところ。

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;

use plamo::{Launch, is_engine_variable};
use platform::Tree;

use crate::process;

/// 終わったときに、その番号を渡す先。
pub type Ended = Box<dyn FnOnce(Option<i32>) + Send>;

/// 動いているエンジン。手放すと止まる。
pub trait Process {
    /// この PC の `port` を聞いているのが、このプロセスだけか。
    fn hears(&self, port: u16) -> bool;
}

pub trait Launcher {
    fn launch(&self, launch: &Launch, ended: Ended) -> io::Result<Box<dyn Process>>;
}

/// この PC のプロセスとして起こす。編集器が落ちても、残らない。
pub struct OnThisPc;

struct Tied {
    tree: Tree,
    id: u32,
}

impl Process for Tied {
    fn hears(&self, port: u16) -> bool {
        platform::is_heard_only_by(port, self.id)
    }
}

impl Drop for Tied {
    fn drop(&mut self) {
        self.tree.kill();
    }
}

impl Launcher for OnThisPc {
    fn launch(&self, launch: &Launch, ended: Ended) -> io::Result<Box<dyn Process>> {
        let mut command = command(launch, std::env::vars_os().map(|(name, _)| name));
        let (mut child, tree) = process::spawn(&mut command, true)?;
        let id = child.id();
        thread::spawn(move || ended(child.wait().ok().and_then(|status| status.code())));
        Ok(Box::new(Tied { tree, id }))
    }
}

/// `names` は、今の環境にある名前。
pub fn command(launch: &Launch, names: impl Iterator<Item = OsString>) -> Command {
    let mut command = Command::new(&launch.program);
    // ログには場所などが入る。読まずに溜めるとエンジンが止まるので、初めから捨てる
    command.args(&launch.args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    for name in names.filter(|name| is_engine_variable(&name.to_string_lossy())) {
        command.env_remove(name);
    }
    command.envs(launch.env.iter().map(|(name, value)| (name, value)));
    // 残っている間、使う人のフォルダを掴まない
    if let Some(dir) = launch.program.parent().filter(|dir| *dir != Path::new("")) {
        command.current_dir(dir);
    }
    command
}
