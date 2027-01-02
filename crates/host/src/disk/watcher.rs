//! フォルダを見張り、変わったら知らせる。
//!
//! 1 度の保存でも OS は何度も知らせてくるので、静まるまで少し待って 1 度にまとめる。何がどう変わったかは伝えない。
//! 知らせは抜けることがあるので、受け取る側が自分で見て確かめる。見張り始めたときにも 1 度知らせる。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use constants::files::{WATCH_LIMIT, WATCH_QUIET, WATCH_RETRY, WATCH_RETRY_MAX};
use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};
use platform::{IGNORE_PATH_CASE, WATCH_BLOCKS_RENAME};

enum Order {
    Watch(Vec<PathBuf>),
    Changed(Vec<PathBuf>),
    /// 見張る側も送り口を持っているので、手放されただけでは終わりが分からない。
    Stop,
}

/// 比べるための形。打ち込んだ大文字と小文字は、OS の知らせてくるものと違うことがある。
fn key(path: &Path) -> PathBuf {
    if IGNORE_PATH_CASE { path.to_string_lossy().to_lowercase().into() } else { path.to_owned() }
}

/// 見張りたいフォルダ。比べるための形から、頼まれたとおりのパスを引く。
type Wanted = BTreeMap<PathBuf, PathBuf>;

/// 中に見張りたいフォルダが無ければ、中までは頼まない。
fn mode(dir: &Path, wanted: &Wanted) -> RecursiveMode {
    let is_above = |other: &PathBuf| other != dir && other.starts_with(dir);
    if WATCH_BLOCKS_RENAME && dir.parent().is_some() && wanted.keys().any(is_above) {
        RecursiveMode::Recursive
    } else {
        RecursiveMode::NonRecursive
    }
}

/// 初めて頼まれるまで、OS には何も頼まない。手放すと、見張るのをやめる。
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

impl Drop for Watcher {
    fn drop(&mut self) {
        // もう終わっていれば、することが無い
        let _ = self.0.send(Order::Stop);
    }
}

/// OS に見張ってもらうフォルダと、中まで見張ってもらうか。中のフォルダを別に見張ると上の名前を変えられなくなる OS では、
/// 上のフォルダだけを、中まで見張ってもらう。
fn outermost(wanted: &Wanted) -> BTreeMap<PathBuf, RecursiveMode> {
    // ドライブの根は名前を変えられない。中まで見張ると、ドライブのすべての変更が届く
    let covers = |above: &Path| above.parent().is_some() && wanted.contains_key(above);
    let is_covered = |dir: &Path| dir.ancestors().skip(1).any(covers);
    let outer = wanted.iter().filter(|(key, _)| !WATCH_BLOCKS_RENAME || !is_covered(key));
    outer.map(|(key, dir)| (dir.clone(), mode(key, wanted))).collect()
}

/// 変わったもの。空なら、どこかが変わったが、どこかは分からない。何も変わっていなければ `None`。
///
/// 変更が多すぎて、OS が知らせきれないことがある。知らせきれなかったことを、変わっていないことにしない。
pub fn changed_paths(event: notify::Result<notify::Event>) -> Option<Vec<PathBuf>> {
    match event {
        Ok(event) if event.need_rescan() => Some(Vec::new()),
        Ok(event) => (!event.kind.is_access()).then_some(event.paths),
        Err(_) => Some(Vec::new()),
    }
}

/// 見張っているものと、見張りたいもの。
struct Watch {
    events: Sender<Order>,
    watcher: Option<RecommendedWatcher>,
    watched: BTreeMap<PathBuf, RecursiveMode>,
    wanted: Wanted,
    /// まだ見張れていないフォルダを試し直す時と、その次までの間。
    retry: Option<(Instant, Duration)>,
}

impl Watch {
    /// 頼んだフォルダのすぐ中か、そのフォルダ自身。中まで見張ると、ほかの変更も届く。
    fn concerns(&self, path: &Path) -> bool {
        let path = key(path);
        !WATCH_BLOCKS_RENAME
            || self.wanted.contains_key(&path)
            || path.parent().is_some_and(|dir| self.wanted.contains_key(dir))
    }

    /// 見張りを `wanted` に合わせる。新しく見張り始めたら `true`。
    fn cover(&mut self) -> bool {
        let outer = outermost(&self.wanted);
        if self.watcher.is_none() {
            let events = self.events.clone();
            let changed = move |event: notify::Result<notify::Event>| {
                if let Some(paths) = changed_paths(event) {
                    let _ = events.send(Order::Changed(paths));
                }
            };
            // 見張れない所でも、ウィンドウに戻ったときには調べるので、困るほどではない
            self.watcher = notify::recommended_watcher(changed).ok();
        }
        let wait = self.retry.map_or(WATCH_RETRY, |(_, wait)| (wait * 2).min(WATCH_RETRY_MAX));
        let retry = Some((Instant::now() + wait, wait));
        let Some(watcher) = &mut self.watcher else {
            self.retry = retry.filter(|_| !outer.is_empty());
            return false;
        };
        for (dir, _) in self.watched.iter().filter(|(dir, mode)| outer.get(*dir) != Some(mode)) {
            let _ = watcher.unwatch(dir);
        }
        let (count, mut is_new) = (outer.len(), false);
        let is_watched = |(dir, mode): &(PathBuf, RecursiveMode)| {
            self.watched.get(dir) == Some(mode) || {
                let is_ok = watcher.watch(dir, *mode).is_ok();
                is_new |= is_ok;
                is_ok
            }
        };
        self.watched = outer.into_iter().filter(is_watched).collect();
        // 消えていて見張れないフォルダが戻っても、OS は知らせてこない
        self.retry = retry.filter(|_| self.watched.len() < count);
        is_new
    }

    /// 見張っているフォルダそのものに何かあった。消えて作り直されると、見張りは前のものに付いたまま、何も知らせてこない。
    fn doubt(&mut self, paths: &[PathBuf]) {
        let named: Vec<_> = paths.iter().map(|path| key(path)).collect();
        let lost: Vec<_> = self.watched.keys().filter(|dir| named.contains(&key(dir))).cloned().collect();
        for dir in lost {
            let _ = self.watcher.as_mut().map(|watcher| watcher.unwatch(&dir));
            self.watched.remove(&dir);
            self.retry = Some((Instant::now() + WATCH_RETRY, WATCH_RETRY));
        }
    }
}

fn run(inbox: &Receiver<Order>, events: &Sender<Order>, notify: impl Fn() -> bool) {
    let mut watch = Watch {
        events: events.clone(),
        watcher: None,
        watched: BTreeMap::new(),
        wanted: Wanted::new(),
        retry: None,
    };
    // 変わり始めた時
    let mut since: Option<Instant> = None;
    loop {
        let order = match (since, watch.retry) {
            // 変わり続けていても、いつまでも待たない
            (Some(at), _) if at.elapsed() >= WATCH_LIMIT => Err(RecvTimeoutError::Timeout),
            (Some(_), _) => inbox.recv_timeout(WATCH_QUIET),
            (None, Some((at, _))) => inbox.recv_timeout(at.saturating_duration_since(Instant::now())),
            (None, None) => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let is_new = match order {
            // どこが変わったか分からない知らせも、逃さない
            Ok(Order::Changed(paths)) => {
                watch.doubt(&paths);
                paths.is_empty() || paths.iter().any(|path| watch.concerns(path))
            }
            Ok(Order::Watch(dirs)) => {
                watch.wanted = dirs.into_iter().map(|dir| (key(&dir), dir)).collect();
                watch.retry = None;
                watch.cover()
            }
            Err(RecvTimeoutError::Timeout) if since.is_some() => {
                since = None;
                if !notify() {
                    return;
                }
                false
            }
            Err(RecvTimeoutError::Timeout) => watch.cover(),
            Ok(Order::Stop) | Err(RecvTimeoutError::Disconnected) => return,
        };
        // 見張り始める前に変わったものは、OS が知らせてこない。始めたところで、見てもらう
        if is_new {
            since.get_or_insert_with(Instant::now);
        }
    }
}
