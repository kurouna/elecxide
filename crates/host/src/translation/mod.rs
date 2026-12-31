//! 翻訳を受け持つ仕事。エンジンを起こし、使わなくなるまで持っておく。
//!
//! 頼まれるまで何も起こさず、しばらく使わなければ、エンジンを止めて仕事ごと終わる。

mod disk;
mod engine;
mod launcher;
mod wire;

use std::path::Path;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use constants::translate as limits;
use editor::{Order, Reply};
use translate::{Event, Halt, Report};

use crate::process::control::{Control, Notice};
use engine::{Desk, Signal};

pub use launcher::{Ended, Launcher, OnThisPc, Process, command};

/// 待つ時間。
#[derive(Clone, Debug)]
pub struct Patience {
    /// モデルを読み込むのを待つ時間。`per_gigabyte` を足す。
    pub start: Duration,
    /// 訳している間、何も届かないのを待つ時間。
    pub stall: Duration,
    pub per_gigabyte: Duration,
    /// すぐ答えるはずの問いを待つ時間と、読み込めたかを尋ねる間隔。
    pub call: Duration,
    pub poll: Duration,
    /// 最初の頼みが届くのを待つ時間。
    pub first: Duration,
    /// 使わないエンジンを、残しておく時間。
    pub idle: Duration,
    /// 訳文をまとめて送る間隔。
    pub flush: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            start: limits::START_TIMEOUT,
            stall: limits::STALL,
            per_gigabyte: limits::PER_GIGABYTE,
            call: limits::CALL_TIMEOUT,
            poll: limits::POLL,
            first: limits::FIRST_ORDER,
            idle: limits::IDLE,
            flush: limits::FLUSH,
        }
    }
}

/// 使う人の elecdex の用意で、止められるか用が無くなるまで訳す。エンジンを替えるなら、ここを替える。
pub fn run(control: &Control, send: impl Fn(Reply, bool)) {
    let Some(config) = platform::config_dir() else {
        return send(Reply::Ended(Err("The home folder is unknown".into())), true);
    };
    // elecdex の設定は、この編集器の設定のフォルダの隣にある
    let home = config.parent().unwrap_or(&config);
    serve(home, &OnThisPc, Patience::default(), control, send);
}

/// `home` は、elecdex のフォルダのあるフォルダ。
pub fn serve(
    home: &Path,
    launcher: &dyn Launcher,
    patience: Patience,
    control: &Control,
    send: impl Fn(Reply, bool),
) {
    let (sender, signals) = channel();
    let listener = sender.clone();
    control.listen(move |notice| {
        // もう終わった仕事なら、することが無い
        let _ = listener.send(match notice {
            Notice::Order(Order::Translation(order)) => Signal::Order(order),
            // ほかの仕事への頼みは、ここには来ない
            Notice::Order(_) => return,
            Notice::Stop => Signal::Stop,
        });
    });
    let flush = patience.flush;
    let mut desk = Desk::new(home, launcher, patience, control, (sender, signals));
    while let Some((id, job)) = desk.next_job() {
        let mut courier = Courier { job: id, send: &send, flush, text: String::new(), sent: Instant::now() };
        let result = match desk.translate(&job, &mut |event| courier.take(event)) {
            Ok(done) => Ok(done),
            Err(Halt::Failed(reason)) => Err(reason),
            // やめた人は、もう待っていない
            Err(Halt::Canceled) => continue,
        };
        courier.take(Event::Finished(result));
    }
    // 止め終えてから、終わったと言う
    drop(desk);
    send(Reply::Ended(Ok(())), true);
}

/// 起きたことを編集器へ送る。細切れの訳文は、まとめて送る。
struct Courier<'a> {
    job: u64,
    send: &'a dyn Fn(Reply, bool),
    flush: Duration,
    /// まだ送っていない訳文。
    text: String,
    sent: Instant,
}

impl Courier<'_> {
    fn take(&mut self, event: Event) {
        let other = match event {
            Event::Text(text) => {
                self.text += &text;
                if self.sent.elapsed() < self.flush {
                    return;
                }
                None
            }
            other => Some(other),
        };
        let text = std::mem::take(&mut self.text);
        let text = (!text.is_empty()).then_some(Event::Text(text));
        let events = text.into_iter().chain(other).map(|event| Report { job: self.job, event });
        (self.send)(Reply::Translation(events.collect()), false);
        self.sent = Instant::now();
    }
}
