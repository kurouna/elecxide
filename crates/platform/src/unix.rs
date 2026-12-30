//! macOS と Linux で同じもの。

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};

/// 子プロセスと、それが起こしたものすべて。手放しても、動いているものは終わらない。
pub struct Tree;

impl Tree {
    pub fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        // 子の番号が、組の番号になる
        Ok((command.process_group(0).spawn()?, Self))
    }

    pub fn kill(&self, child: &mut Child) {
        let group = format!("-{}", child.id());
        // もう終わっていれば、することが無い
        let _ = Command::new("kill").args(["-KILL", "--", &group]).status();
        let _ = child.kill();
    }
}
