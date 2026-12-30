//! エージェントを動かし、つなぎ役と行をやり取りする。どんな言葉で話しているかは、つなぎ役だけが知る。

use std::path::Path;
use std::time::Instant;

use agent::{Act, Driver, Event};
use constants::agent::{ERRORS_KEPT, LINE_MAX_BYTES};
use editor::{Order, Reply};

use super::control::Control;
use super::pace::Pace;
use super::{Running, Signal, Stream, Tail, enter};

/// 届いたバイトを行に分ける。
#[derive(Default)]
struct Lines(Vec<u8>);

impl Lines {
    /// 揃った行を順に渡す。長すぎる行になったら `false`。
    fn take(&mut self, mut bytes: &[u8], mut line: impl FnMut(&str)) -> bool {
        while let Some(end) = bytes.iter().position(|b| *b == b'\n') {
            self.0.extend(&bytes[..end]);
            line(String::from_utf8_lossy(&self.0).trim_end_matches('\r'));
            self.0.clear();
            bytes = &bytes[end + 1..];
        }
        self.0.extend(bytes);
        self.0.len() <= LINE_MAX_BYTES
    }
}

/// つなぎ役の頼みを行う所。
struct Talk<'a> {
    driver: &'a mut dyn Driver,
    running: &'a Running,
    /// まだ編集器に渡していないこと。
    events: Vec<Event>,
    /// 話を続けられない理由。
    gave_up: Option<String>,
}

impl Talk<'_> {
    fn act(&mut self, step: impl FnOnce(&mut dyn Driver) -> Vec<Act>) {
        for act in step(self.driver) {
            match act {
                // 終わった相手に送っても、読む相手がいないだけ
                Act::Write(line) => _ = self.running.input.send((line + "\n").into_bytes()),
                Act::Report(event) => self.events.push(event),
                Act::GiveUp(reason) => self.gave_up = Some(reason),
            }
        }
    }
}

/// `line` で起こし、終わるまで話す。
pub fn run(line: &str, dir: &Path, driver: &mut dyn Driver, control: &Control, send: impl Fn(Reply, bool)) {
    if control.is_stopped() {
        return send(Reply::Ended(Ok(())), true);
    }
    let mut command = platform::command_line(line);
    platform::ignore_current_dir(&mut command);
    let started = enter(&mut command, dir).and_then(|()| Running::start(command, true, true, control));
    let running = match started {
        Ok(running) => running,
        Err(e) => return send(Reply::Ended(Err(format!("Cannot start it in {}: {e}", dir.display()))), true),
    };
    let how = talk(&running, driver, &send);
    // 起こしたものが先に終わっていても、その子が残っていることがある
    running.tree.kill();
    send(Reply::Ended(how), true);
}

fn talk(running: &Running, driver: &mut dyn Driver, send: &impl Fn(Reply, bool)) -> Result<(), String> {
    let mut talk = Talk { driver, running, events: Vec::new(), gave_up: None };
    let (mut lines, mut errors, mut pace) = (Lines::default(), Vec::new(), Pace::default());
    let (mut open, mut exited) = (2, None::<(Option<i32>, Tail)>);
    talk.act(|d| d.begin());
    loop {
        let is_over = talk.gave_up.is_some()
            || exited
                .as_ref()
                .is_some_and(|(_, tail)| open == 0 || tail.is_full() || tail.due <= Instant::now());
        let due = pace.due(!talk.events.is_empty());
        if is_over || due.is_some_and(|due| due <= Instant::now()) {
            if !talk.events.is_empty() {
                send(Reply::Agent(std::mem::take(&mut talk.events)), false);
            }
            pace.sent();
        }
        if let Some(reason) = talk.gave_up {
            return Err(reason);
        }
        if is_over {
            return Err(ended(exited.and_then(|(code, _)| code), &errors));
        }
        match running.next([due, exited.as_ref().map(|(_, tail)| tail.due)].into_iter().flatten().min()) {
            Some(Signal::Chunk(chunk)) => {
                if let Some((_, tail)) = &mut exited {
                    tail.took(chunk.len);
                }
                match chunk.stream {
                    Stream::Output if !lines.take(chunk.bytes(), |line| talk.act(|d| d.hear(line))) => {
                        talk.gave_up = Some("The agent sent a line that is too long".into());
                    }
                    Stream::Output => {}
                    Stream::Errors => {
                        errors.extend(chunk.bytes());
                        errors.drain(..errors.len().saturating_sub(ERRORS_KEPT));
                    }
                }
                pace.took(chunk);
            }
            Some(Signal::Closed) => open -= 1,
            Some(Signal::Exited(code)) => exited = Some((code, Tail::new())),
            Some(Signal::Order(Order::Agent(order))) => talk.act(|d| d.tell(order)),
            Some(Signal::Order(Order::Line(_) | Order::Interrupt)) | None => {}
            Some(Signal::Stop) => return Ok(()),
        }
    }
}

/// 頼んでいないのに終わったことの、説明。起こせなかったなら、わけはエラー出力にある。
fn ended(code: Option<i32>, errors: &[u8]) -> String {
    let code = code.map_or(String::new(), |code| format!(" (exit code {code})"));
    let errors = String::from_utf8_lossy(errors);
    let errors = errors.trim();
    if errors.is_empty() {
        format!("The agent ended{code}")
    } else {
        format!("The agent ended{code}:\n{errors}")
    }
}
