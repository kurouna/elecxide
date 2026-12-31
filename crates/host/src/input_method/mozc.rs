//! mozc_emacs_helper と標準入出力で話す。

use std::io::{self, BufReader, ErrorKind, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use constants::input_method::{EXIT_POLL, EXIT_TIMEOUT, KEY_TIMEOUT, STARTUP_TIMEOUT};
use editor::Preedit;

use super::lookup::{Converted, Lookup};
use super::sexp::{Framer, Sexp};
use super::{Engine, Reply};

/// Mozc のフォルダとして使ってよいか。
pub(crate) fn check_profile(profile: &Path) -> io::Result<()> {
    check_place(profile, "the Mozc profile folder")
}

/// 相対パスだと、たまたま今いるフォルダのものになる。ネットワークの上のものは、触るだけで、相手に認証情報が送られる。
fn check_place(path: &Path, what: &str) -> io::Result<()> {
    let wrong = if !path.is_absolute() {
        "must be absolute"
    } else if editor::is_network(path) {
        "must be on this computer"
    } else {
        return Ok(());
    };
    Err(io::Error::new(ErrorKind::InvalidInput, format!("{what} {wrong}")))
}

#[derive(Debug)]
pub struct Mozc {
    child: Child,
    /// 閉じると helper が終わる。
    stdin: Option<ChildStdin>,
    replies: Receiver<Sexp>,
    session: String,
    last_id: u32,
    /// helper が挨拶で挙げた、`SendCommand` で送れるもの。挙げていないものを送ると、helper が終わってしまう。
    commands: Vec<String>,
}

impl Mozc {
    /// `profile` は学習を置くフォルダ。helper の既定の場所は利用者の Emacs と同じなので、必ず指定する。
    ///
    /// 起動には何秒も掛かることがある。`is_stopped` になれば、待たずにやめる。
    pub fn start(helper: &Path, profile: &Path, is_stopped: &dyn Fn() -> bool) -> io::Result<Self> {
        check_place(helper, "the Mozc helper")?;
        check_profile(profile)?;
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
        let mut mozc =
            Self { child, stdin, replies, session: String::new(), last_id: 0, commands: Vec::new() };
        let greeting = mozc.receive(STARTUP_TIMEOUT, is_stopped)?;
        mozc.commands = greeting.get("send-command").map(Sexp::atoms).unwrap_or_default();
        mozc.create_session(STARTUP_TIMEOUT, is_stopped)?;
        Ok(mozc)
    }

    /// `limit` まで待つ。止められたら、すぐにやめる。
    fn receive(&mut self, limit: Duration, is_stopped: &dyn Fn() -> bool) -> io::Result<Sexp> {
        let deadline = Instant::now() + limit;
        loop {
            match self.replies.recv_timeout(EXIT_POLL) {
                Ok(reply) => return Ok(reply),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(io::Error::new(ErrorKind::BrokenPipe, "Mozc has stopped"));
                }
                Err(RecvTimeoutError::Timeout) if is_stopped() => return Err(ErrorKind::Interrupted.into()),
                Err(RecvTimeoutError::Timeout) if Instant::now() >= deadline => {
                    return Err(io::Error::new(ErrorKind::TimedOut, "Mozc did not answer"));
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn ask(&mut self, request: &str) -> io::Result<Sexp> {
        self.ask_within(request, KEY_TIMEOUT, &|| false)
    }

    fn ask_within(
        &mut self,
        request: &str,
        limit: Duration,
        is_stopped: &dyn Fn() -> bool,
    ) -> io::Result<Sexp> {
        self.last_id += 1;
        let stdin = self.stdin.as_mut().ok_or(ErrorKind::BrokenPipe)?;
        writeln!(stdin, "({} {request})", self.last_id)?;
        stdin.flush()?;
        let reply = self.receive(limit, is_stopped)?;
        match reply.number("emacs-event-id") {
            Some(id) if id == self.last_id as usize => Ok(reply),
            _ => Err(io::Error::new(ErrorKind::InvalidData, "unexpected answer from Mozc")),
        }
    }
}

impl Mozc {
    fn create_session(&mut self, limit: Duration, is_stopped: &dyn Fn() -> bool) -> io::Result<()> {
        let created = self.ask_within("CreateSession", limit, is_stopped)?;
        self.session = created.text("emacs-session-id").to_owned();
        if self.session.is_empty() {
            return Err(io::Error::new(ErrorKind::InvalidData, "Mozc did not create a session"));
        }
        Ok(())
    }

    /// セッションを捨てて作り直す。変換の途中の文字は、確定させずに消える。
    fn renew(&mut self) -> io::Result<()> {
        self.ask(&format!("DeleteSession {}", self.session))?;
        self.create_session(KEY_TIMEOUT, &|| false)
    }

    fn press(&mut self, key: &str) -> io::Result<Sexp> {
        self.ask(&format!("SendKey {} {key}", self.session))
    }

    /// 挙げられていなければ、送らずに `None`。
    fn command(&mut self, name: &str, argument: &str) -> io::Result<Option<Sexp>> {
        if !self.commands.iter().any(|c| c == name) {
            return Ok(None);
        }
        let request = format!("SendCommand {} {name}{argument}", self.session);
        self.ask(&request).map(Some)
    }
}

/// 1 行で送れる文字列にする。改行や制御文字は送れない。
fn quoted(text: &str) -> io::Result<String> {
    if text.is_empty() || text.chars().any(char::is_control) {
        return Err(io::Error::new(ErrorKind::InvalidInput, "this text cannot be sent to Mozc"));
    }
    Ok(format!(" \"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")))
}

impl Engine for Mozc {
    fn name(&self) -> &'static str {
        "Mozc"
    }

    fn send(&mut self, key: &str) -> io::Result<Reply> {
        self.press(key).map(|reply| output_of(&reply))
    }

    fn reconvert(&mut self, text: &str) -> io::Result<Option<Reply>> {
        Ok(self.command("convert-reverse", &quoted(text)?)?.as_ref().map(output_of))
    }

    fn undo(&mut self) -> io::Result<Option<Reply>> {
        Ok(self.command("undo", "")?.as_ref().map(output_of))
    }

    fn set_context(&mut self, text: &str) -> io::Result<()> {
        self.command("set-context", &quoted(text)?).map(|_| ())
    }
}

impl Lookup for Mozc {
    fn press(&mut self, key: &str) -> io::Result<Converted> {
        Self::press(self, key).map(|reply| converted(&reply))
    }

    fn convert_kana(&mut self, kana: &str) -> io::Result<Option<Converted>> {
        Ok(self.command("convert-reverse", &quoted(kana)?)?.as_ref().map(converted))
    }

    fn renew(&mut self) -> io::Result<()> {
        Self::renew(self)
    }
}

/// 変換の途中の様子。
fn converted(reply: &Sexp) -> Converted {
    let mut found = Converted::default();
    let Some(output) = reply.get("output") else { return found };
    found.is_empty = output.get("preedit").is_none();
    for segment in output.get("preedit").map_or(&[][..], |preedit| preedit.list("segment")) {
        if segment.text("annotation") == "highlight" {
            found.target = Some(found.readings.len());
        }
        found.readings.push(segment.text("key").to_owned());
    }
    let words = output.get("all-candidate-words").map_or(&[][..], |all| all.list("candidates"));
    found.candidates = words.iter().map(|word| word.text("value").to_owned()).collect();
    found
}

fn output_of(reply: &Sexp) -> Reply {
    reply.get("output").map(to_reply).unwrap_or_default()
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
        taken_back: output.get("deletion-range").and_then(|range| range.number("length")),
    }
}

impl Drop for Mozc {
    /// セッションを閉じると学習が保存される。書き終えて終わるのを待ち、終わらなければ止める。
    fn drop(&mut self) {
        // 話を始める前なら、書き終える学習も無い
        let limit = if self.session.is_empty() { Duration::ZERO } else { EXIT_TIMEOUT };
        if !self.session.is_empty() {
            let _ = self.ask(&format!("DeleteSession {}", self.session));
        }
        self.stdin = None;
        let deadline = Instant::now() + limit;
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
