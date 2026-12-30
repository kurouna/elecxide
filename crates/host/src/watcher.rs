//! フォルダを見張り、変わったら知らせる。
//!
//! 1 度の保存でも OS は何度も知らせてくるので、静まるまで少し待って 1 度にまとめる。何がどう変わったかは伝えない。
//! 知らせは抜けることがあるので、受け取る側が自分で見て確かめる。

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Instant;

use constants::files::{WATCH_LIMIT, WATCH_QUIET};
use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};

enum Order {
    Watch(Vec<PathBuf>),
    Changed,
}

/// 初めて頼まれるまで、OS には何も頼まない。
pub struct Watcher(Sender<Order>);

impl Watcher {
    /// `notify` は裏のスレッドから呼ばれる。偽を返したら終わる。
    pub fn start(notify: impl Fn() -> bool + Send + 'static) -> Self {
        let (orders, inbox) = channel();
        let events = orders.clone();
        thread::spawn(move || run(&inbox, &events, notify));
        Self(orders)
    }

    /// これらのフォルダだけを見張る。中のフォルダまでは見ない。
    pub fn watch(&self, dirs: Vec<PathBuf>) {
        // 相手のスレッドは `notify` が断るまで終わらない。断られた後は、知らせる相手がいない
        let _ = self.0.send(Order::Watch(dirs));
    }
}

fn run(inbox: &Receiver<Order>, events: &Sender<Order>, notify: impl Fn() -> bool) {
    let mut watcher: Option<RecommendedWatcher> = None;
    let mut watched = BTreeSet::new();
    // 変わり始めた時
    let mut since: Option<Instant> = None;
    loop {
        let order = match since {
            // 変わり続けていても、いつまでも待たない
            Some(at) if at.elapsed() >= WATCH_LIMIT => Err(RecvTimeoutError::Timeout),
            Some(_) => inbox.recv_timeout(WATCH_QUIET),
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match order {
            Ok(Order::Changed) => _ = since.get_or_insert_with(Instant::now),
            Ok(Order::Watch(dirs)) => {
                let wanted: BTreeSet<_> = dirs.into_iter().collect();
                if watcher.is_none() {
                    let events = events.clone();
                    let changed = move |event: notify::Result<notify::Event>| {
                        if event.is_ok_and(|e| !e.kind.is_access()) {
                            let _ = events.send(Order::Changed);
                        }
                    };
                    // 見張れない所でも、ウィンドウに戻ったときには調べるので、困るほどではない
                    watcher = notify::recommended_watcher(changed).ok();
                }
                let Some(watcher) = &mut watcher else { continue };
                for dir in watched.difference(&wanted) {
                    let _ = watcher.unwatch(dir);
                }
                // 消えていたフォルダは覚えずにおき、次に頼まれたときにもう一度試す
                let is_watched = |dir: &PathBuf| {
                    watched.contains(dir) || watcher.watch(dir, RecursiveMode::NonRecursive).is_ok()
                };
                watched = wanted.into_iter().filter(is_watched).collect();
            }
            Err(RecvTimeoutError::Timeout) => {
                since = None;
                if !notify() {
                    return;
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}
