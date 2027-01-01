use std::io;
use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};

pub(super) const EXTENSIONS: &[&str] = &[""];

#[derive(Debug)]
pub(super) struct Listening(UnixStream);

impl Drop for Listening {
    fn drop(&mut self) {
        // もう閉じていれば、することが無い
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

/// パイプは、向こうの口がすべて閉じるまで読み終わらない。ソケットなら、こちらから終えられる。
pub(super) fn pipe() -> io::Result<(UnixStream, OwnedFd, Listening)> {
    let (mine, theirs) = UnixStream::pair()?;
    let listening = Listening(mine.try_clone()?);
    Ok((mine, theirs.into(), listening))
}

/// 自分だけの組で動かす。組の番号は、子の番号になる。
pub(super) fn prepare(command: &mut Command) {
    command.process_group(0);
}

pub(super) struct Tree(u32);

impl Tree {
    pub fn of(child: &Child) -> Self {
        Self(child.id())
    }

    /// 自分が終わると入力が閉じるので、対話するものは終わる。
    pub fn tie(&self, _is_tied: bool) {}

    fn signal(&self, signal: &str) -> io::Result<()> {
        let mut command = Command::new("kill");
        // もう終わっていたときの文句を、編集器を起こした端末に出さない
        command.args([signal, "--", &format!("-{}", self.0)]).stderr(std::process::Stdio::null());
        let sent = command.status()?;
        if sent.success() { Ok(()) } else { Err(io::Error::other("Cannot send a signal")) }
    }

    pub fn kill(&self) {
        // もう終わっていれば、することが無い
        let _ = self.signal("-KILL");
    }

    pub fn interrupt(&self, _program: &Path) -> io::Result<()> {
        self.signal("-INT")
    }
}

pub fn hide_console(_command: &mut Command) {}

/// 組に送れるので、写しは要らない。
pub fn send_interrupt(_id: u32) -> bool {
    false
}

fn program() -> std::ffi::OsString {
    std::env::var_os("SHELL").filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/sh".into())
}

pub fn command_line(line: &str) -> Command {
    let mut command = Command::new(program());
    command.args(["-c", line]);
    command
}

/// 今のフォルダは、もともと探さない。
pub fn ignore_current_dir(_command: &mut Command) {}

/// 対話するシェルは、`Ctrl+C` で自分は終わらない。
pub fn shell() -> Command {
    let mut command = Command::new(program());
    command.arg("-i");
    command
}

pub fn legacy_encoding() -> &'static str {
    "utf-8"
}

pub fn typed_encoding() -> Option<&'static str> {
    Some("utf-8")
}
