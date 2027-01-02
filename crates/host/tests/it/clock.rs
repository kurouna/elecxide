//! 時刻を、その土地のものに直す。

use host::local_time;

#[test]
fn a_time_is_read_wherever_it_was_written() {
    let utc = local_time("2027-01-02T03:04:05Z").expect("a time");
    assert_eq!(local_time("2027-01-02T12:04:05+09:00"), Some(utc));
    assert_eq!(
        local_time("2027-01-02T03:04:05.123Z").map(|at| (at.minute, at.second)),
        Some((utc.minute, 5))
    );
    assert!(local_time("2027-01-02T03:05:05Z") > Some(utc), "新しいものほど大きい");
    for junk in ["", "yesterday", "2027-01-02", "2027-13-02T03:04:05Z"] {
        assert_eq!(local_time(junk), None, "{junk}");
    }
}
