//! 対話するシェル。打った行を送り、出力を届いた順に編集器へ渡す。

use std::path::Path;
use std::time::Instant;

use editor::{Order, Reply};

use super::control::Control;
use super::decoder::Decoder;
use super::pace::Pace;
use super::{Running, Signal, Tail, enter};
use crate::codec::{self, MAX_REPORTED};

/// 終わるまで動かす。`program` は、`Ctrl+C` を送るのに使う自分の写し。
pub fn run(dir: &Path, program: Option<&Path>, control: &Control, send: impl Fn(Reply, bool)) {
    let mut command = platform::shell();
    let running = match enter(&mut command, dir).and_then(|()| Running::start_merged(command, control)) {
        Ok(Some(running)) => running,
        Ok(None) => return send(Reply::Ended(Ok(())), true),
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
        let due = pace.keep(!text.is_empty(), tail.as_mut(), || {
            send(Reply::Said(std::mem::take(&mut text)), false);
        });
        if tail.as_ref().is_some_and(|tail| !is_open || tail.is_full()) {
            break;
        }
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
            Some(Signal::Order(Order::Line(line))) => match typed(&line, platform::typed_encoding()) {
                Ok(bytes) => running.input.send(bytes),
                Err(bad) => {
                    let bad = String::from_iter(bad);
                    text.push_str(&format!("Not sent: this shell cannot read {bad}\n"));
                }
            },
            Some(Signal::Order(Order::Interrupt)) => {
                if program.is_none_or(|program| running.tree.interrupt(program).is_err()) {
                    running.tree.kill();
                }
            }
            // ほかの仕事への頼みは、シェルには来ない
            Some(Signal::Order(_) | Signal::Deaf) => {}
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

/// シェルがコマンドとして読む文字コードにする。書けない文字があれば、その文字を返す。
///
/// ほかの文字で代えると、別のコマンドになる。`?` は、どのファイルにも当てはまる記号でもある。
pub fn typed(line: &str, encoding: Option<&str>) -> Result<Vec<u8>, Vec<char>> {
    let line = line.replace('\n', platform::LINE_ENDING) + platform::LINE_ENDING;
    if encoding.is_none() && !line.is_ascii() {
        let mut bad = Vec::new();
        for c in line.chars().filter(|c| !c.is_ascii()) {
            if bad.len() < MAX_REPORTED && !bad.contains(&c) {
                bad.push(c);
            }
        }
        return Err(bad);
    }
    codec::encode(std::iter::once(&*line), encoding.unwrap_or("utf-8"))
}
