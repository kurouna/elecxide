//! 時間が来たら知らせる。約束がいくつあっても 1 本のスレッドで待ち、取りやめた約束は知らせない。

use std::collections::BTreeSet;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use editor::Request;

enum Order {
    Start(Instant, Request),
    Cancel(Request),
}

pub struct Timers(Sender<Order>);

impl Timers {
    /// `ring` は裏のスレッドから呼ばれる。偽を返したら終わる。
    pub fn start(ring: impl Fn(Request) -> bool + Send + 'static) -> Self {
        let (orders, inbox) = channel();
        thread::spawn(move || run(&inbox, ring));
        Self(orders)
    }

    pub fn set(&self, request: Request, after: Duration) {
        // 相手のスレッドは `ring` が断るまで終わらない。断られた後は、知らせる相手がいない
        let _ = self.0.send(Order::Start(Instant::now() + after, request));
    }

    pub fn cancel(&self, request: Request) {
        let _ = self.0.send(Order::Cancel(request));
    }
}

fn run(inbox: &Receiver<Order>, ring: impl Fn(Request) -> bool) {
    let mut waiting: BTreeSet<(Instant, Request)> = BTreeSet::new();
    loop {
        let order = match waiting.first() {
            Some((at, _)) => inbox.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match order {
            Ok(Order::Start(at, request)) => _ = waiting.insert((at, request)),
            Ok(Order::Cancel(request)) => waiting.retain(|(_, r)| *r != request),
            Err(RecvTimeoutError::Timeout) => {
                if let Some((_, request)) = waiting.pop_first()
                    && !ring(request)
                {
                    return;
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}
