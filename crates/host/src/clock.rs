use std::hash::{BuildHasher, RandomState};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use editor::DateTime;

/// その土地の今の時刻。
pub fn now() -> DateTime {
    local(&jiff::Zoned::now())
}

/// ISO 8601 の時刻を、その土地の時刻に直す。
pub fn local_time(time: &str) -> Option<DateTime> {
    let time: jiff::Timestamp = time.parse().ok()?;
    Some(local(&time.to_zoned(jiff::tz::TimeZone::system())))
}

fn local(now: &jiff::Zoned) -> DateTime {
    let small = |n: i8| u8::try_from(n).unwrap_or(0);
    DateTime {
        year: now.year().into(),
        month: small(now.month()),
        day: small(now.day()),
        hour: small(now.hour()),
        minute: small(now.minute()),
        second: small(now.second()),
        millisecond: now.millisecond().try_into().unwrap_or_default(),
    }
}

static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);

/// 初めて呼んだときからの時間。`Session` が、始まるときに 1 度呼ぶ。
pub fn uptime() -> Duration {
    STARTED.elapsed()
}

/// 乱数の種。`RandomState` は作るたびに鍵が変わるので、何も渡さなくても違う値になる。
pub fn seed() -> u64 {
    RandomState::new().hash_one(())
}
