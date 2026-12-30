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
