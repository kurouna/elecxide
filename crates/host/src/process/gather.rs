//! 1 度だけ動かし、出力をすべて受け取る。

use std::io;
use std::process::Command;
use std::time::{Duration, Instant};

use constants::shell::OUTPUT_MAX;
use editor::RunRequest;
use shell::{End, Ran};

use super::control::Control;
use super::decoder::Decoder;
use super::{Running, Signal, Stream, Tail, enter, next};

/// どこまで付き合うか。
pub(crate) struct Limits {
    pub time: Option<Duration>,
    /// 2 つの出力を合わせた量。
    pub bytes: usize,
    /// 多すぎたら終わらせる。でなければ、残りを捨てて終わるのを待つ。
    pub ends_when_full: bool,
    /// 終わった後も、裏に残したプログラムを動かしておく。
    pub keeps_children: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Finish {
    Exited(Option<i32>),
    Stopped,
    TimedOut,
    TooMuch,
}

pub(crate) struct Gathered {
    pub output: Vec<u8>,
    pub errors: Vec<u8>,
    pub finish: Finish,
    pub is_cut: bool,
}

/// 終わるまで待つ。途中で終わらせても、そこまでの出力は返す。
///
/// 裏に残るプログラムを子が起こすと、子が終わっても出力は閉じない。だから、子の終わりも見る。
/// `is_tied` なら、待っている間に編集器が終われば、子も終わる。
pub(crate) fn gather(
    command: Command,
    input: Option<String>,
    is_tied: bool,
    limits: &Limits,
    control: &Control,
) -> io::Result<Gathered> {
    let Some(running) = Running::start(command, input.is_some(), is_tied, control)? else {
        let (output, errors) = (Vec::new(), Vec::new());
        return Ok(Gathered { output, errors, finish: Finish::Stopped, is_cut: false });
    };
    if let Some(input) = input {
        running.input.send(input.into_bytes());
    }
    // 送り終えたら、入力を閉じる
    drop(running.input);
    let limit = limits.time.map(|time| Instant::now() + time);
    let (mut output, mut errors, mut is_cut) = (Vec::new(), Vec::new(), false);
    let (mut open, mut exited) = (2, None::<(Option<i32>, Tail)>);
    let finish = loop {
        if let Some((code, _)) = exited.as_ref().filter(|(_, tail)| open == 0 || tail.is_full()) {
            break Finish::Exited(*code);
        }
        match next(&running.signals, exited.as_ref().map(|(_, tail)| tail.due).or(limit)) {
            Some(Signal::Chunk(chunk)) => {
                let room = limits.bytes.saturating_sub(output.len() + errors.len());
                let bytes = chunk.bytes();
                is_cut |= bytes.len() > room;
                let to = if chunk.stream == Stream::Output { &mut output } else { &mut errors };
                to.extend(&bytes[..bytes.len().min(room)]);
                let len = bytes.len();
                chunk.done();
                if is_cut && limits.ends_when_full {
                    break Finish::TooMuch;
                }
                if let Some((_, tail)) = &mut exited {
                    tail.took(len);
                }
            }
            Some(Signal::Closed) => open -= 1,
            Some(Signal::Exited(code)) => exited = Some((code, Tail::new())),
            Some(Signal::Stop) => break Finish::Stopped,
            // 入力は、初めに送ったものだけ。読み切らないプログラムもあり、それは終わり方で分かる
            Some(Signal::Order(_) | Signal::Deaf) => {}
            None => break exited.map_or(Finish::TimedOut, |(code, _)| Finish::Exited(code)),
        }
    };
    if matches!(finish, Finish::Exited(_)) && limits.keeps_children {
        running.tree.release()
    } else {
        running.tree.kill()
    }
    Ok(Gathered { output, errors, finish, is_cut })
}

/// 使う人の 1 行を、シェルに読ませる。
pub fn run(request: &RunRequest, control: &Control) -> Result<Ran, String> {
    let RunRequest { line, dir, input, seconds, is_from_path } = request;
    let mut command = platform::command_line(line);
    enter(&mut command, dir).map_err(|e| format!("Cannot run a shell in {}: {e}", dir.display()))?;
    if *is_from_path {
        platform::ignore_current_dir(&mut command);
    }
    let time = Some(Duration::from_secs(*seconds as u64));
    let limits = Limits { time, bytes: OUTPUT_MAX, ends_when_full: false, keeps_children: true };
    let gathered = gather(command, input.clone(), true, &limits, control)
        .map_err(|e| format!("Cannot run a shell in {}: {e}", dir.display()))?;
    let text = |bytes: &[u8]| {
        let mut decoder = Decoder::new(platform::legacy_encoding());
        decoder.take(bytes) + &decoder.finish()
    };
    let end = match gathered.finish {
        // `cmd.exe` は、見つからなくても、ただの失敗と同じ番号で終わる
        Finish::Exited(code) if *is_from_path && code != Some(0) && !platform::is_on_path(line) => {
            End::NotFound
        }
        Finish::Exited(code) => End::Exited(code),
        Finish::Stopped => End::Stopped,
        Finish::TimedOut | Finish::TooMuch => End::TimedOut,
    };
    Ok(Ran { output: text(&gathered.output), errors: text(&gathered.errors), end, is_cut: gathered.is_cut })
}
