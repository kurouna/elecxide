//! 対話するシェル。打った行を送り、出力を届いた順に編集器へ渡す。

use std::path::Path;
use std::time::Instant;

use editor::{Order, Reply};

use super::control::Control;
use super::decoder::Decoder;
use super::pace::Pace;
use super::{Running, Signal, Tail, enter};
use crate::codec;

/// 終わるまで動かす。`program` は、`Ctrl+C` を送るのに使う自分の写し。
pub fn run(dir: &Path, program: Option<&Path>, control: &Control, send: impl Fn(Reply, bool)) {
    if control.is_stopped() {
        return send(Reply::Ended(Ok(())), true);
    }
    let mut command = platform::shell();
    let running = match enter(&mut command, dir).and_then(|()| Running::start_merged(command, control)) {
        Ok(running) => running,
        Err(e) => {
            let reason = format!("Cannot start a shell in {}: {e}", dir.display());
            return send(Reply::Ended(Err(reason)), true);
        }
    };
    let mut decoder = Decoder::new(platform::legacy_encoding());
    // まだ編集器に渡していない出力
    let (mut text, mut pace) = (String::new(), Pace::default());
    let (mut is_open, mut tail) = (true, None::<Tail>);
    loop {
        let due = pace.due(!text.is_empty());
        if due.is_some_and(|due| due <= Instant::now()) {
            if !text.is_empty() {
                send(Reply::Said(std::mem::take(&mut text)), false);
            }
            pace.sent();
            // 渡すまで、続きを読ませていなかった
            if let Some(tail) = &mut tail {
                tail.took(0);
            }
        }
        if tail.as_ref().is_some_and(|tail| !is_open || tail.is_full()) {
            break;
        }
        let due = pace.due(!text.is_empty());
        match running.next([due, tail.as_ref().map(|tail| tail.due)].into_iter().flatten().min()) {
            Some(Signal::Chunk(chunk)) => {
                let len = chunk.bytes().len();
                text.push_str(&decoder.take(chunk.bytes()));
                pace.took(chunk);
                if let Some(tail) = &mut tail {
                    tail.took(len);
                }
            }
            Some(Signal::Closed) => is_open = false,
            Some(Signal::Exited(_)) => tail = Some(Tail::new()),
            // 終わったシェルに送っても、読む相手がいないだけ
            Some(Signal::Order(Order::Line(line))) => _ = running.input.send(typed(&line)),
            Some(Signal::Order(Order::Interrupt)) => {
                if program.is_none_or(|program| running.tree.interrupt(program).is_err()) {
                    running.tree.kill();
                }
            }
            // エージェントへの頼みは、シェルには来ない
            Some(Signal::Order(Order::Agent(_))) => {}
            Some(Signal::Stop) => {
                running.tree.kill();
                return send(Reply::Ended(Ok(())), true);
            }
            // 渡していないものがあれば、渡してから待ち直す
            None if text.is_empty() && tail.as_ref().is_some_and(|tail| tail.due <= Instant::now()) => {
                break;
            }
            None => {}
        }
    }
    text.push_str(&decoder.finish());
    if !text.is_empty() {
        send(Reply::Said(text), false);
    }
    // シェルから起こして、まだ使っているウィンドウまで閉じない
    running.tree.release();
    send(Reply::Ended(Ok(())), true);
}

/// シェルがコマンドとして読む文字コードにする。書けない文字は `?` になる。
fn typed(line: &str) -> Vec<u8> {
    let name = platform::legacy_encoding();
    let line = line.replace('\n', platform::LINE_ENDING) + platform::LINE_ENDING;
    codec::encode(std::iter::once(&*line), name).unwrap_or_else(|_| {
        let one =
            |c: char| codec::encode(std::iter::once(&*c.to_string()), name).unwrap_or_else(|_| b"?".into());
        line.chars().flat_map(one).collect()
    })
}
