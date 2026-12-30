//! 裏の仕事へ伝える口。

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use editor::Order;

use super::Signal;

/// 1 つの仕事を止めるか、仕事に文字を送る。計算だけの仕事は `is_stopped` を時々見て、子を動かす仕事は `listen` で待つ。
#[derive(Default)]
pub struct Control {
    is_stopped: AtomicBool,
    line: Mutex<Line>,
    /// 動かしている子が 1 つ減った。
    cleared: Condvar,
}

#[derive(Default)]
struct Line {
    listener: Option<Sender<Signal>>,
    /// 聞き始める前に届いたもの。
    early: Vec<Order>,
    /// 動かしている子の数。
    children: usize,
}

/// 子を動かしてよいという札。後始末が済むまで持ち、手放すと、終わるのを待っている人に知らせる。
pub(super) struct Permit<'a>(&'a Control);

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        self.0.lock().children -= 1;
        self.0.cleared.notify_all();
    }
}

impl Control {
    fn lock(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 子を動かす前に取る。もう止められていれば `None`。
    ///
    /// 止めるのと同じ鍵の中で決めるので、止めた後に動き出す子も、`wait` の知らない子も無い。
    pub(super) fn permit(&self) -> Option<Permit<'_>> {
        let mut line = self.lock();
        if self.is_stopped() {
            return None;
        }
        line.children += 1;
        Some(Permit(self))
    }

    /// 動かしている子の後始末が済むのを、`limit` まで待つ。
    pub fn wait(&self, limit: Instant) {
        let left = limit.saturating_duration_since(Instant::now());
        // 間に合わなければ、諦めて先へ進む
        _ = self.cleared.wait_timeout_while(self.lock(), left, |line| line.children > 0);
    }

    pub fn is_stopped(&self) -> bool {
        self.is_stopped.load(Relaxed)
    }

    pub fn stop(&self) {
        // 聞き始めるのと同時でも、印か知らせのどちらかは必ず届くよう、鍵の中で立てる
        let line = self.lock();
        self.is_stopped.store(true, Relaxed);
        if let Some(listener) = &line.listener {
            // もう終わった仕事なら、することが無い
            let _ = listener.send(Signal::Stop);
        }
    }

    pub fn tell(&self, order: Order) {
        let mut line = self.lock();
        match &line.listener {
            Some(listener) => _ = listener.send(Signal::Order(order)),
            None => line.early.push(order),
        }
    }

    pub(super) fn listen(&self, listener: Sender<Signal>) {
        let mut line = self.lock();
        if self.is_stopped() {
            let _ = listener.send(Signal::Stop);
        }
        for order in std::mem::take(&mut line.early) {
            let _ = listener.send(Signal::Order(order));
        }
        line.listener = Some(listener);
    }
}
