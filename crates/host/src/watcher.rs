//! フォルダを見張り、変わったら知らせる。
//!
//! 1 度の保存でも OS は何度も知らせてくるので、静まるまで少し待って 1 度にまとめる。何がどう変わったかは伝えない。
//! 知らせは抜けることがあるので、受け取る側が自分で見て確かめる。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Instant;

use constants::files::{WATCH_LIMIT, WATCH_QUIET};
use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};
use platform::WATCH_BLOCKS_RENAME;

enum Order {
    Watch(Vec<PathBuf>),
    Changed(Vec<PathBuf>),
}

/// 中に見張りたいフォルダが無ければ、中までは頼まない。
fn mode(dir: &Path, wanted: &BTreeSet<PathBuf>) -> RecursiveMode {
    let is_above = |other: &PathBuf| other != dir && other.starts_with(dir);
    if WATCH_BLOCKS_RENAME && dir.parent().is_some() && wanted.iter().any(is_above) {
        RecursiveMode::Recursive
    } else {
        RecursiveMode::NonRecursive
    }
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

/// OS に見張ってもらうフォルダ。中のフォルダを別に見張ると上の名前を変えられなくなる OS では、
/// 上のフォルダだけを、中まで見張ってもらう。
fn outermost(wanted: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    // ドライブの根は名前を変えられない。中まで見張ると、ドライブのすべての変更が届く
    let covers = |above: &Path| above.parent().is_some() && wanted.contains(above);
    let is_covered = |dir: &&PathBuf| dir.ancestors().skip(1).any(covers);
    wanted.iter().filter(|dir| !WATCH_BLOCKS_RENAME || !is_covered(dir)).cloned().collect()
}

fn run(inbox: &Receiver<Order>, events: &Sender<Order>, notify: impl Fn() -> bool) {
    let mut watcher: Option<RecommendedWatcher> = None;
    let mut watched: BTreeMap<PathBuf, RecursiveMode> = BTreeMap::new();
    let mut wanted = BTreeSet::new();
    // 頼んだフォルダのすぐ中か、そのフォルダ自身。中まで見張ると、ほかの変更も届く
    let concerns = |wanted: &BTreeSet<PathBuf>, path: &Path| {
        !WATCH_BLOCKS_RENAME || wanted.contains(path) || path.parent().is_some_and(|dir| wanted.contains(dir))
    };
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
            // どこが変わったか分からない知らせも、逃さない
            Ok(Order::Changed(paths)) => {
                if paths.is_empty() || paths.iter().any(|path| concerns(&wanted, path)) {
                    since.get_or_insert_with(Instant::now);
                }
            }
            Ok(Order::Watch(dirs)) => {
                wanted = dirs.into_iter().collect();
                let outer = outermost(&wanted);
                if watcher.is_none() {
                    let events = events.clone();
                    let changed = move |event: notify::Result<notify::Event>| {
                        if let Ok(event) = event
                            && !event.kind.is_access()
                        {
                            let _ = events.send(Order::Changed(event.paths));
                        }
                    };
                    // 見張れない所でも、ウィンドウに戻ったときには調べるので、困るほどではない
                    watcher = notify::recommended_watcher(changed).ok();
                }
                let Some(watcher) = &mut watcher else { continue };
                let outer: BTreeMap<_, _> =
                    outer.into_iter().map(|dir| (dir.clone(), mode(&dir, &wanted))).collect();
                for (dir, _) in watched.iter().filter(|(dir, mode)| outer.get(*dir) != Some(mode)) {
                    let _ = watcher.unwatch(dir);
                }
                // 消えていたフォルダは覚えずにおき、次に頼まれたときにもう一度試す
                let is_watched = |(dir, mode): &(PathBuf, RecursiveMode)| {
                    watched.get(dir) == Some(mode) || watcher.watch(dir, *mode).is_ok()
                };
                watched = outer.into_iter().filter(is_watched).collect();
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
