//! 対話するシェル。打った行を送り、出力を届いた順に編集器へ渡す。

use std::path::Path;
use std::time::Instant;

use constants::process::{BATCH, BATCH_BYTES};
use editor::{Order, Reply};

use super::control::Control;
use super::decoder::Decoder;
use super::{Chunk, Running, Signal, Tail, enter};
use crate::codec;

/// まだ編集器に渡していない出力。
struct Batch {
    text: String,
    /// 量が多いので、渡すまで続きを読まないでいる分。
    held: Vec<Chunk>,
    last: Option<Instant>,
}

impl Batch {
    /// 前に渡してから間があれば、すぐに渡す。
    fn due(&self) -> Option<Instant> {
        (!self.text.is_empty()).then(|| self.last.map_or_else(Instant::now, |last| last + BATCH))
    }

    fn add(&mut self, text: &str, chunk: Chunk) {
        self.text.push_str(text);
        if self.text.len() < BATCH_BYTES { chunk.done() } else { self.held.push(chunk) }
    }

    fn send(&mut self, send: &impl Fn(Reply, bool)) {
        if !self.text.is_empty() {
            send(Reply::Said(std::mem::take(&mut self.text)), false);
        }
        self.held.drain(..).for_each(Chunk::done);
        self.last = Some(Instant::now());
    }
}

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
    let mut batch = Batch { text: String::new(), held: Vec::new(), last: None };
    let (mut is_open, mut tail) = (true, None::<Tail>);
    loop {
        if batch.due().is_some_and(|due| due <= Instant::now()) {
            batch.send(&send);
            // 渡すまで、続きを読ませていなかった
            if let Some(tail) = &mut tail {
                tail.took(0);
            }
        }
        if tail.as_ref().is_some_and(|tail| !is_open || tail.is_full()) {
            break;
        }
        match running.next([batch.due(), tail.as_ref().map(|tail| tail.due)].into_iter().flatten().min()) {
            Some(Signal::Chunk(chunk)) => {
                let len = chunk.bytes().len();
                batch.add(&decoder.take(chunk.bytes()), chunk);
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
            Some(Signal::Stop) => {
                running.tree.kill();
                return send(Reply::Ended(Ok(())), true);
            }
            // 渡していないものがあれば、渡してから待ち直す
            None if batch.due().is_none() && tail.as_ref().is_some_and(|tail| tail.due <= Instant::now()) => {
                break;
            }
            None => {}
        }
    }
    batch.text.push_str(&decoder.finish());
    batch.send(&send);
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
