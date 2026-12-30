use std::hash::{BuildHasher, RandomState};

use editor::DateTime;

/// その土地の今の時刻。
pub fn now() -> DateTime {
    let now = jiff::Zoned::now();
    let small = |n: i8| u8::try_from(n).unwrap_or(0);
    DateTime {
        year: now.year().into(),
        month: small(now.month()),
        day: small(now.day()),
        hour: small(now.hour()),
        minute: small(now.minute()),
        second: small(now.second()),
    }
}

/// 乱数の種。`RandomState` は作るたびに鍵が変わるので、何も渡さなくても違う値になる。
pub fn seed() -> u64 {
    RandomState::new().hash_one(())
}
