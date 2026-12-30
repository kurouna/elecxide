//! mozc_emacs_helper と標準入出力で話す。

use std::io::{self, BufReader, ErrorKind, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use constants::input_method::{EXIT_POLL, EXIT_TIMEOUT, KEY_TIMEOUT, STARTUP_TIMEOUT};
use editor::Preedit;

use super::sexp::{Framer, Sexp};
use super::{Engine, Reply};

#[derive(Debug)]
pub struct Mozc {
    child: Child,
    /// 閉じると helper が終わる。
    stdin: Option<ChildStdin>,
    replies: Receiver<Sexp>,
    session: String,
    last_id: u32,
}

impl Mozc {
    /// `profile` は学習を置くフォルダ。helper の既定の場所は利用者の Emacs と同じなので、必ず指定する。
    pub fn start(helper: &Path, profile: &Path) -> io::Result<Self> {
        if !profile.is_absolute() {
            return Err(io::Error::new(ErrorKind::InvalidInput, "the Mozc profile folder must be absolute"));
        }
        std::fs::create_dir_all(profile)?;
        let mut command = Command::new(helper);
        command.arg("--suppress_stderr").arg(format!("--profile_dir={}", profile.display()));
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        platform::hide_console(&mut command);
        let mut child = command.spawn()?;
        let (sender, replies) = channel();
        let stdout = child.stdout.take().ok_or(ErrorKind::BrokenPipe)?;
        thread::spawn(move || {
            let (mut framer, mut frame) = (Framer::default(), Vec::new());
            for byte in BufReader::new(stdout).bytes() {
                let Ok(byte) = byte else { return };
                frame.push(byte);
                if framer.ends_with(byte) {
                    let reply = Sexp::parse(&String::from_utf8_lossy(&std::mem::take(&mut frame)));
                    if reply.is_none_or(|r| sender.send(r).is_err()) {
                        return;
                    }
                }
            }
        });
        let stdin = child.stdin.take();
        let mut mozc = Self { child, stdin, replies, session: String::new(), last_id: 0 };
        mozc.receive(STARTUP_TIMEOUT)?; // 挨拶
        let created = mozc.ask("CreateSession", STARTUP_TIMEOUT)?;
        mozc.session = created.text("emacs-session-id").to_owned();
        if mozc.session.is_empty() {
            return Err(io::Error::new(ErrorKind::InvalidData, "Mozc did not create a session"));
        }
        Ok(mozc)
    }

    fn receive(&mut self, limit: Duration) -> io::Result<Sexp> {
        self.replies.recv_timeout(limit).map_err(|e| match e {
            RecvTimeoutError::Timeout => io::Error::new(ErrorKind::TimedOut, "Mozc did not answer"),
            RecvTimeoutError::Disconnected => io::Error::new(ErrorKind::BrokenPipe, "Mozc has stopped"),
        })
    }

    fn ask(&mut self, request: &str, limit: Duration) -> io::Result<Sexp> {
        self.last_id += 1;
        let stdin = self.stdin.as_mut().ok_or(ErrorKind::BrokenPipe)?;
        writeln!(stdin, "({} {request})", self.last_id)?;
        stdin.flush()?;
        let reply = self.receive(limit)?;
        match reply.number("emacs-event-id") {
            Some(id) if id == self.last_id as usize => Ok(reply),
            _ => Err(io::Error::new(ErrorKind::InvalidData, "unexpected answer from Mozc")),
        }
    }
}

impl Engine for Mozc {
    fn send(&mut self, key: &str) -> io::Result<Reply> {
        let reply = self.ask(&format!("SendKey {} {key}", self.session), KEY_TIMEOUT)?;
        Ok(reply.get("output").map(to_reply).unwrap_or_default())
    }
}

fn to_reply(output: &Sexp) -> Reply {
    let mut preedit = Preedit::default();
    if let Some(p) = output.get("preedit") {
        for segment in p.list("segment") {
            let start = preedit.text.len();
            preedit.text.push_str(segment.text("value"));
            if segment.text("annotation") == "highlight" {
                preedit.target = Some(start..preedit.text.len());
            }
        }
    }
    if let Some(window) = output.get("candidate-window") {
        let candidates = window.list("candidate");
        preedit.candidates = candidates.iter().map(|c| c.text("value").to_owned()).collect();
        let first = candidates.first().and_then(|c| c.number("index"));
        preedit.selected =
            window.number("focused-index").zip(first).and_then(|(f, first)| f.checked_sub(first));
    }
    Reply {
        consumed: output.text("consumed") == "t",
        committed: output.get("result").map_or("", |r| r.text("value")).to_owned(),
        preedit,
    }
}

impl Drop for Mozc {
    /// セッションを閉じると学習が保存される。書き終えて終わるのを待ち、終わらなければ止める。
    fn drop(&mut self) {
        if !self.session.is_empty() {
            let _ = self.ask(&format!("DeleteSession {}", self.session), KEY_TIMEOUT);
        }
        self.stdin = None;
        let deadline = Instant::now() + EXIT_TIMEOUT;
        while Instant::now() < deadline {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            thread::sleep(EXIT_POLL);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
