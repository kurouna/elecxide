//! 元: elecxzy `utils/dateTimeFormat.test.ts`

use proptest::prelude::*;
use transform::{DateTime, format_datetime};

const MORNING: DateTime =
    DateTime { year: 2026, month: 3, day: 4, hour: 5, minute: 6, second: 7, millisecond: 0 };
const AFTERNOON: DateTime =
    DateTime { year: 2026, month: 12, day: 25, hour: 13, minute: 45, second: 59, millisecond: 0 };

#[test]
fn every_token() {
    let all = "YYYY YY MM M DD D HH H hh h mm m ss s a";
    assert_eq!(format_datetime(&MORNING, all), "2026 26 03 3 04 4 05 5 05 5 06 6 07 7 AM");
    assert_eq!(format_datetime(&AFTERNOON, all), "2026 26 12 12 25 25 13 13 01 1 45 45 59 59 PM");
    assert_eq!(format_datetime(&MORNING, "YYYYMMDDHHmmss"), "20260304050607");
}

#[test]
fn midnight_and_noon_are_twelve() {
    let at = |hour| format_datetime(&DateTime { hour, ..MORNING }, "hh h a");
    assert_eq!((at(0), at(12)), ("12 12 AM".into(), "12 12 PM".into()));
}

#[test]
fn brackets_keep_the_text() {
    let f = |s| format_datetime(&MORNING, s);
    assert_eq!(f("YYYY[年]M[月]D[日]"), "2026年3月4日");
    assert_eq!(f("[Today is] YYYY-MM-DD"), "Today is 2026-03-04");
    assert_eq!((f("[]YYYY"), f("[YYYY"), f("YYYY] MM")), ("2026".into(), "[2026".into(), "2026] 03".into()));
}

proptest! {
    #[test]
    fn other_text_is_left_alone(s in "[^YMDHhmsa\\[\\]]{0,20}", literal in "[^\\]]{0,20}") {
        prop_assert_eq!(format_datetime(&MORNING, &s), s);
        prop_assert_eq!(format_datetime(&MORNING, &format!("[{literal}]")), literal);
    }
}
