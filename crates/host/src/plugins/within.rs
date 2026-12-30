//! 決めた時間のうちに終わらせるか、諦める。

use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use constants::plugin::POLL;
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
        result
    });
    match result {
        Err(_) if brake.is_pulled() && control.is_stopped() => Err("Canceled".into()),
        Err(_) if brake.is_pulled() => {
            Err(format!("It did not finish within {} s, so it was stopped", limit.as_secs()))
        }
        result => result,
    }
}

/// 途中で止められない `work` を、別のスレッドで動かす。時間が過ぎるか、やめるよう言われたら、置いて先へ進む。
///
/// 置いていったものは、終わるまで裏で動き続ける。ほかのプラグインと、編集は待たせない。
pub fn or_leave<T: Send + 'static>(
    limit: Duration,
    control: &Control,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let start = Instant::now();
    let (done, finished) = channel();
    thread::spawn(move || {
        // 置いていかれたら、聞く人はいない
        _ = done.send(work());
    });
    loop {
        match finished.recv_timeout(POLL) {
            Ok(result) => return result,
            Err(RecvTimeoutError::Disconnected) => return Err("It broke the compiler".into()),
            Err(RecvTimeoutError::Timeout) if control.is_stopped() => return Err("Canceled".into()),
            Err(RecvTimeoutError::Timeout) if start.elapsed() >= limit => {
                return Err(format!("It took over {} s to compile", limit.as_secs()));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}
