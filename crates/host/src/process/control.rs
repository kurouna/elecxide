//! 裏の仕事へ伝える口。

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, PoisonError};

use editor::Order;

use super::Signal;

/// 1 つの仕事を止めるか、仕事に文字を送る。計算だけの仕事は `is_stopped` を時々見て、子を動かす仕事は `listen` で待つ。
#[derive(Default)]
pub struct Control {
    is_stopped: AtomicBool,
    line: Mutex<Line>,
}

#[derive(Default)]
struct Line {
    listener: Option<Sender<Signal>>,
    /// 聞き始める前に届いたもの。
    early: Vec<Order>,
}

impl Control {
    pub fn is_stopped(&self) -> bool {
        self.is_stopped.load(Relaxed)
    }

    pub fn stop(&self) {
        // 聞き始めるのと同時でも、印か知らせのどちらかは必ず届くよう、鍵の中で立てる
        let line = self.line.lock().unwrap_or_else(PoisonError::into_inner);
        self.is_stopped.store(true, Relaxed);
        if let Some(listener) = &line.listener {
            // もう終わった仕事なら、することが無い
            let _ = listener.send(Signal::Stop);
        }
    }

    pub fn tell(&self, order: Order) {
        let mut line = self.line.lock().unwrap_or_else(PoisonError::into_inner);
        match &line.listener {
            Some(listener) => _ = listener.send(Signal::Order(order)),
            None => line.early.push(order),
        }
    }

    pub(super) fn listen(&self, listener: Sender<Signal>) {
        let mut line = self.line.lock().unwrap_or_else(PoisonError::into_inner);
        if self.is_stopped() {
            let _ = listener.send(Signal::Stop);
        }
        for order in std::mem::take(&mut line.early) {
            let _ = listener.send(Signal::Order(order));
        }
        line.listener = Some(listener);
    }
}
