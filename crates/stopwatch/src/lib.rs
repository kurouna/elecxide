//! 試験のための、計算の量の測り方。
//!
//! 壁の時計で測ると、ほかの試験で混んでいるだけで落ちる。CPU を使った時間なら、待たされた分は入らない。
//! 測るのは呼んだスレッドだけなので、待つことや、ほかのスレッドに任せるものの試験には使えない。

use std::time::Duration;

/// `work` の答えと、このスレッドが CPU を使った時間。
pub fn time<R>(work: impl FnOnce() -> R) -> (R, Duration) {
    let started = platform::thread_time().expect("the clock of the thread");
    let result = work();
    // 仮想の PC では、わずかに戻ることがある
    (result, platform::thread_time().expect("the clock of the thread").saturating_sub(started))
}

/// `limit` より長く掛かったら、試験を落とす。
#[track_caller]
pub fn within<R>(limit: Duration, work: impl FnOnce() -> R) -> R {
    let (result, took) = time(work);
    assert!(took < limit, "{took:?} >= {limit:?}");
    result
}
