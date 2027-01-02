//! エージェントを動かし、つなぎ役と行をやり取りする。どんな言葉で話しているかは、つなぎ役だけが知る。

use std::ops::ControlFlow;
use std::path::Path;
use std::time::Instant;

use agent::{Act, Driver, Event};
use constants::agent::{ERRORS_KEPT, LINE_MAX_BYTES, UNREAD_MAX_BYTES};
use constants::process::PIPE_PATIENCE;
use editor::{Order, Reply};

use super::control::Control;
use super::lines::{Latest, Lines};
use super::pace::Pace;
use super::{Running, Signal, Stream, Tail, enter};

/// つなぎ役の頼みを行う所。
struct Talk<'a> {
    driver: &'a mut dyn Driver,
    running: &'a Running<'a>,
    /// まだ編集器に渡していないこと。
    events: Vec<Event>,
    /// 話の終わり方。続けられないなら、その理由。決まったら、もう何も聞かず、何も送らない。
    end: Option<Result<(), String>>,
}

impl Talk<'_> {
    /// 話を続けられなくなったら `Break`。
    fn act(&mut self, step: impl FnOnce(&mut dyn Driver) -> Vec<Act>) -> ControlFlow<()> {
        for act in step(self.driver) {
            match act {
                Act::Write(line) => {
                    // 頼むだけ頼んで返事を読まない相手に、返事を溜め続けない
                    if self.running.input.unread() > UNREAD_MAX_BYTES {
                        return self.give_up("The agent does not read what it is sent");
                    }
                    self.running.input.send((line + "\n").into_bytes());
                }
                Act::Report(event) => self.events.push(event),
                Act::GiveUp(reason) => return self.give_up(reason),
                Act::Done => {
                    self.end = Some(Ok(()));
                    return ControlFlow::Break(());
                }
            }
        }
        ControlFlow::Continue(())
    }

    fn give_up(&mut self, reason: impl Into<String>) -> ControlFlow<()> {
        self.end = Some(Err(reason.into()));
        ControlFlow::Break(())
    }

    fn hear(&mut self, lines: &mut Lines, bytes: &[u8]) {
        if lines.take(bytes, |line| self.act(|d| d.hear(line))).is_err() {
            _ = self.give_up("The agent sent a line that is too long");
        }
    }
}

/// `line` で起こし、終わるまで話す。
pub fn run(line: &str, dir: &Path, driver: &mut dyn Driver, control: &Control, send: impl Fn(Reply, bool)) {
    let mut command = platform::command_line(line);
    platform::ignore_current_dir(&mut command);
    let started = enter(&mut command, dir).and_then(|()| Running::start(command, true, true, control));
    let running = match started {
        Ok(Some(running)) => running,
        Ok(None) => return send(Reply::Ended(Ok(())), true),
        Err(e) => return send(Reply::Ended(Err(format!("Cannot start it in {}: {e}", dir.display()))), true),
    };
    let how = talk(&running, driver, &send);
    // 起こしたものが先に終わっていても、その子が残っていることがある
    running.tree.kill();
    send(Reply::Ended(how), true);
}

fn talk(running: &Running<'_>, driver: &mut dyn Driver, send: &impl Fn(Reply, bool)) -> Result<(), String> {
    let mut talk = Talk { driver, running, events: Vec::new(), end: None };
    let (mut lines, mut errors) = (Lines::new(LINE_MAX_BYTES), Latest::new(ERRORS_KEPT));
    let (mut open, mut pace, mut exited) = (2, Pace::default(), None::<(Option<i32>, Tail)>);
    // 頼みを読まなくなったので、終わるのを待っている
    let mut deaf = None::<Instant>;
    _ = talk.act(|d| d.begin());
    let how = loop {
        let tail = exited.as_mut().map(|(_, tail)| tail);
        let due = pace.keep(!talk.events.is_empty(), tail, || {
            send(Reply::Agent(std::mem::take(&mut talk.events)), false);
        });
        if let Some(how) = talk.end.take() {
            break how;
        }
        if let Some((code, _)) = exited.as_ref().filter(|(_, tail)| open == 0 || tail.is_full()) {
            break Err(ended(*code, &errors));
        }
        if exited.is_none() && deaf.is_some_and(|due| due <= Instant::now()) {
            break Err("The agent closed its input".into());
        }
        let ending = exited.as_ref().map_or(deaf, |(_, tail)| Some(tail.due));
        match running.next([due, ending].into_iter().flatten().min()) {
            Some(Signal::Chunk(chunk)) => {
                match chunk.stream {
                    Stream::Output => talk.hear(&mut lines, chunk.bytes()),
                    Stream::Errors => errors.take(chunk.bytes()),
                }
                let len = chunk.len;
                pace.took(chunk);
                if let Some((_, tail)) = &mut exited {
                    tail.took(len);
                }
            }
            Some(Signal::Closed) => open -= 1,
            // 終わったからなら、終わり方の方が、わけを詳しく伝える
            Some(Signal::Deaf) => deaf = Some(Instant::now() + PIPE_PATIENCE),
            Some(Signal::Exited(code)) => exited = Some((code, Tail::new())),
            Some(Signal::Order(Order::Agent(order))) => _ = talk.act(|d| d.tell(order)),
            Some(Signal::Order(_)) => {}
            Some(Signal::Stop) => return Ok(()),
            // 渡していないものがあれば、渡してから待ち直す
            None => match &exited {
                Some((code, tail)) if talk.events.is_empty() && tail.due <= Instant::now() => {
                    break Err(ended(*code, &errors));
                }
                _ => {}
            },
        }
    };
    if !talk.events.is_empty() {
        send(Reply::Agent(talk.events), false);
    }
    how
}

/// 頼んでいないのに終わったことの、説明。起こせなかったなら、わけはエラー出力にある。
fn ended(code: Option<i32>, errors: &Latest) -> String {
    let code = code.map_or(String::new(), |code| format!(" (exit code {code})"));
    let errors = errors.text(platform::legacy_encoding());
    if errors.is_empty() {
        format!("The agent ended{code}")
    } else {
        format!("The agent ended{code}:\n{errors}")
    }
}
