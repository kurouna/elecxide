//! mozc_emacs_helper と標準入出力で話す。

use std::io::{self, BufReader, ErrorKind, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use constants::input_method::{
    EXIT_POLL, EXIT_TIMEOUT, KEY_TIMEOUT, LAST_REPLY, MADE, PROFILE_DIR, STARTUP_TIMEOUT,
};
use editor::Preedit;
use platform::Listening;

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

/// helper が `profile` を使っている印があるか。
pub(crate) fn is_used(profile: &Path) -> bool {
    MADE.iter().any(|name| profile.join(name).exists())
}

/// 本家の helper は、知らない引数を黙って捨て、使う人のふだんの学習と辞書を使う。
fn check_kept(kept: bool) -> io::Result<()> {
    let why = "this Mozc helper does not keep to the folder it is given";
    if kept { Ok(()) } else { Err(io::Error::other(why)) }
}

/// 空のフォルダを渡して起動し、そこを使うかを見る。
fn keeps_to_empty(helper: &Path, profile: &Path, is_stopped: &dyn Fn() -> bool) -> io::Result<bool> {
    let empty = profile.join(format!("check-{}", std::process::id()));
    let clear = || platform::patiently(|| std::fs::remove_dir_all(&empty));
    // 前に落ちて残ったものの中の印は、証拠にならない
    if empty.exists() {
        clear()?;
    }
    let kept = Mozc::start(helper, &empty, is_stopped).map(|_mozc| is_used(&empty));
    let _ = clear();
    kept
}

/// 本家の helper が、設定の場所の下で使う名前か。
fn is_named(profile: &Path) -> bool {
    profile.file_name().is_some_and(|name| name == PROFILE_DIR)
}

#[derive(Debug)]
pub struct Mozc {
    child: Child,
    /// 閉じると helper が終わる。
    stdin: Option<ChildStdin>,
    /// 返事を読むスレッドを、自分と一緒に終わらせる。mozc_server は、helper から引き継いだ口をつかんだまま残る。
    _listening: Listening,
    replies: Receiver<Sexp>,
    session: String,
    last_id: u32,
    /// helper が挨拶で挙げた、`SendCommand` で送れるもの。挙げていないものを送ると、helper が終わってしまう。
    commands: Vec<String>,
    /// 環境でもフォルダを伝えた。本家の helper に伝わるのは、`is_named` のときだけ。
    is_moved: bool,
}

impl Mozc {
    /// 文字を打つために起動する。
    ///
    /// 本家の helper は、初めの打鍵で mozc_server を起こすので、先に 1 打を送り、打てることを確かめる。よそのフォルダを使うものには、その
    /// 1 打も送らない。使う人のふだんの mozc_server を起こしてしまう。
    pub fn start_typing(helper: &Path, profile: &Path, is_stopped: &dyn Fn() -> bool) -> io::Result<Self> {
        let mut mozc = Self::start(helper, profile, is_stopped)?;
        let is_told_by_system = mozc.is_moved && is_named(profile);
        if !is_told_by_system {
            // 前からある印は、このフォルダを使う証拠にならない。できることを挙げるのは、フォルダを守るものだけ
            let kept = if mozc.commands.is_empty() {
                keeps_to_empty(helper, profile, is_stopped)?
            } else {
                is_used(profile)
            };
            if !kept && mozc.is_moved {
                let why = format!("the Mozc profile folder must be named \"{PROFILE_DIR}\" for this helper");
                return Err(io::Error::new(ErrorKind::InvalidInput, why));
            }
            check_kept(kept)?;
        }
        mozc.ask_within(&format!("SendKey {} escape", mozc.session), STARTUP_TIMEOUT, is_stopped)?;
        check_kept(is_used(profile))?;
        Ok(mozc)
    }

    /// `profile` は学習を置くフォルダ。helper の既定の場所は利用者の Emacs と同じなので、必ず指定する。
    ///
    /// 起動には何秒も掛かることがある。`is_stopped` になれば、待たずにやめる。
    pub fn start(helper: &Path, profile: &Path, is_stopped: &dyn Fn() -> bool) -> io::Result<Self> {
        check_place(helper, "the Mozc helper")?;
        check_profile(profile)?;
        std::fs::create_dir_all(profile)?;
        let mut command = Command::new(helper);
        command.arg("--suppress_stderr").arg(format!("--profile_dir={}", profile.display()));
        let (stdout, listening) = platform::listen(&mut command)?;
        command.stdin(Stdio::piped()).stderr(Stdio::null());
        platform::hide_console(&mut command);
        // 名前が違えば使われないが、ふだんのものにも触らせない。`root` は使う人のホームのこともあり、そこの `.mozc` を先に見られてしまう
        let root = profile.parent().filter(|_| is_named(profile)).unwrap_or(profile);
        let is_moved = platform::move_settings(&mut command, root, profile);
        // mozc_server は残るので、編集器のいたフォルダをつかませない
        command.current_dir(profile);
        let mut child = command.spawn()?;
        drop(command);
        let (sender, replies) = channel();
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
        let (session, last_id, commands) = (String::new(), 0, Vec::new());
        let mut mozc =
            Self { child, stdin, _listening: listening, replies, session, last_id, commands, is_moved };
        let greeting = mozc.receive(STARTUP_TIMEOUT, is_stopped)?;
        mozc.commands = greeting.get("send-command").map(Sexp::atoms).unwrap_or_default();
        mozc.create_session(STARTUP_TIMEOUT, is_stopped)?;
        Ok(mozc)
    }

    /// `limit` まで待つ。止められたら、すぐにやめる。
    fn receive(&mut self, limit: Duration, is_stopped: &dyn Fn() -> bool) -> io::Result<Sexp> {
        let deadline = Instant::now() + limit;
        let gone = || io::Error::new(ErrorKind::BrokenPipe, "Mozc has stopped");
        let mut has_ended = false;
        loop {
            match self.replies.recv_timeout(if has_ended { LAST_REPLY } else { EXIT_POLL }) {
                Ok(reply) => return Ok(reply),
                Err(RecvTimeoutError::Disconnected) => return Err(gone()),
                // mozc_server が口を引き継ぐので、helper が終わっても閉じない。最後の返事が届くのを、もう 1 度だけ待つ
                Err(RecvTimeoutError::Timeout) if has_ended => return Err(gone()),
                Err(RecvTimeoutError::Timeout) if is_stopped() => return Err(ErrorKind::Interrupted.into()),
                Err(RecvTimeoutError::Timeout) if Instant::now() >= deadline => {
                    return Err(io::Error::new(ErrorKind::TimedOut, "Mozc did not answer"));
                }
                Err(RecvTimeoutError::Timeout) => has_ended = !matches!(self.child.try_wait(), Ok(None)),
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
        // `writeln!` は細切れに書く。1 行は 1 度で渡す
        stdin.write_all(format!("({} {request})\n", self.last_id).as_bytes())?;
        let reply = self.receive(limit, is_stopped)?;
        let code = reply.get("output").map_or("", |output| output.text("error-code"));
        if let Some(why) =
            [reply.text("message"), reply.text("error"), code].into_iter().find(|s| !s.is_empty())
        {
            return Err(io::Error::other(format!("Mozc says \"{why}\"")));
        }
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
