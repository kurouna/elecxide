//! 決めた時間のうちに終わらせるか、諦める。

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use constants::plugin::{MAX_LEFT_BEHIND, POLL};
use plugin::Brake;

use crate::process::control::Control;

/// `work` を動かし、時間が過ぎるか、やめるよう言われたら、ブレーキを引く。見張るスレッドは、動いている間だけある。
pub fn within<T>(
    limit: Duration,
    control: &Control,
    work: impl FnOnce(&Brake) -> Result<T, String>,
) -> Result<T, String> {
    let brake = Brake::default();
    let start = Instant::now();
    let is_over = || start.elapsed() >= limit;
    let result = thread::scope(|scope| {
        // `work` が落ちても、手放されて見張りが終わる
        let (running, ended) = channel::<()>();
        scope.spawn(|| {
            let ended = ended;
            while ended.recv_timeout(POLL) == Err(RecvTimeoutError::Timeout) {
                if is_over() || control.is_stopped() {
                    brake.pull();
                }
            }
        });
        if control.is_stopped() {
            return Err("Canceled".into());
        }
        let result = work(&brake);
        drop(running);
        // 間に合わなかったものは、できていても使わない
        if brake.is_pulled() { Err("It was stopped".into()) } else { result }
    });
    match result {
        Err(_) if brake.is_pulled() && control.is_stopped() => Err("Canceled".into()),
        Err(_) if brake.is_pulled() => {
            Err(format!("It did not finish within {} s, so it was stopped", limit.as_secs()))
        }
        result => result,
    }
}

/// 置いていかれたか。仕事ごとに別のものなので、終わった後に同じ `key` で始まったものと取り違えない。
type IsLeft = Arc<AtomicBool>;

/// 途中で止められない仕事をする所。同時にするのは `MAX_LEFT_BEHIND` まで。
///
/// 時間が過ぎたものは、終わるまで裏で動き続ける。ほかのプラグインと、編集は待たせない。
#[derive(Default)]
pub struct Workshop {
    working: Mutex<BTreeMap<u64, IsLeft>>,
}

/// プラグインを機械語に直す所。
pub static WORKSHOP: Workshop = Workshop::new();

/// 今しているもの 1 つ。終わるか落ちると、場所を空ける。
struct Place {
    shop: &'static Workshop,
    key: u64,
    is_left: IsLeft,
}

impl Drop for Place {
    fn drop(&mut self) {
        self.shop.working().remove(&self.key);
    }
}

impl Workshop {
    pub const fn new() -> Self {
        Self { working: Mutex::new(BTreeMap::new()) }
    }

    fn working(&self) -> MutexGuard<'_, BTreeMap<u64, IsLeft>> {
        self.working.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 同じ `key` のものか、上限いっぱいの数をしている途中なら `None`。そのすべてを置いていっていれば `Err`。
    fn enter(&'static self, key: u64) -> Result<Option<Place>, String> {
        let mut working = self.working();
        if working.contains_key(&key) {
            return Ok(None);
        }
        if working.len() >= MAX_LEFT_BEHIND {
            // 置いていっていないものは、じきに終わるか、置いていかれる
            return if working.values().all(|is_left| is_left.load(SeqCst)) {
                Err("Too many plugins that took too long are still being compiled".into())
            } else {
                Ok(None)
            };
        }
        let is_left = IsLeft::default();
        working.insert(key, is_left.clone());
        Ok(Some(Place { shop: self, key, is_left }))
    }

    /// `work` を、別のスレッドで動かす。時間が過ぎるか、やめるよう言われたら、置いて先へ進む。
    ///
    /// 同じ `key` のものは重ねて始めず、前のものが終わるのを待つので、何度読み直しても増えない。
    pub fn or_leave<T: Send + 'static>(
        &'static self,
        limit: Duration,
        control: &Control,
        key: u64,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let start = Instant::now();
        let late = || format!("It took over {} s to compile", limit.as_secs());
        let place = loop {
            if control.is_stopped() {
                return Err("Canceled".into());
            }
            match self.enter(key)? {
                Some(place) => break place,
                None if start.elapsed() >= limit => return Err(late()),
                None => thread::sleep(POLL),
            }
        };
        let is_left = place.is_left.clone();
        let (done, finished) = channel();
        thread::spawn(move || {
            let result = work();
            drop(place);
            // 置いていかれたら、聞く人はいない
            _ = done.send(result);
        });
        let why = loop {
            match finished.recv_timeout(POLL) {
                Ok(result) => return result,
                Err(RecvTimeoutError::Disconnected) => return Err("It broke the compiler".into()),
                Err(RecvTimeoutError::Timeout) if control.is_stopped() => break "Canceled".into(),
                Err(RecvTimeoutError::Timeout) if start.elapsed() >= limit => break late(),
                Err(RecvTimeoutError::Timeout) => {}
            }
        };
        is_left.store(true, SeqCst);
        Err(why)
    }
}
