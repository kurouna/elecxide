use std::hint::black_box;
use std::thread;
use std::time::{Duration, Instant};

use stopwatch::{time, within};

const LONG: Duration = Duration::from_millis(300);

fn work(until: Duration) {
    let started = Instant::now();
    while started.elapsed() < until {
        black_box((0..1000).sum::<u64>());
    }
}

/// 待った時間と、ほかのスレッドの使った時間は入らない。混んでいても落ちないのは、このため。
#[test]
fn only_what_this_thread_computes_is_counted() {
    let ((), waited) = time(|| thread::sleep(LONG));
    let ((), others) = time(|| thread::spawn(|| work(LONG)).join().expect("no panic"));
    assert!(waited < LONG / 3 && others < LONG / 3, "{waited:?} {others:?}");
}

/// 計算した分は入る。入らなければ、どの試験も通ってしまう。
#[test]
fn computing_is_counted() {
    // 混んでいると、壁の時計より少なくなる。決めた量を使うまで続けて、進むことだけを確かめる
    let started = Instant::now();
    let mut used = Duration::ZERO;
    while used < LONG {
        used += time(|| work(LONG / 3)).1;
        assert!(started.elapsed() < Duration::from_secs(60), "{used:?}");
    }
    assert!(started.elapsed() + LONG / 3 >= used, "壁の時計より速くは進まない");
}

#[test]
#[should_panic(expected = ">=")]
fn too_much_is_refused() {
    // OS の時計の刻みより長く動かす
    within(Duration::from_millis(1), || work(LONG));
}
