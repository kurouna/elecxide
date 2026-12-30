//! elecxzy: src/core/ChangeLog.test.ts

use constants::text::{CHANGE_LOG_MAX_CHANGES, CHANGE_LOG_MAX_ENTRIES};
use text::{ChangeLog, Patch, Text};

/// `start` に 1 文字入れる編集。
fn insert(start: usize) -> Patch {
    Text::from(" ".repeat(start)).edit(&[(start..start, "x")])
}

fn starts(log: &ChangeLog, seq: u64) -> Option<Vec<usize>> {
    log.since(seq).map(|p| p.flat_map(Patch::changes).map(|c| c.start).collect())
}

#[test]
fn since_returns_later_edits_oldest_first() {
    let mut log = ChangeLog::default();
    assert_eq!(log.seq(), 0);
    for i in 0..3 {
        log.push(insert(i));
        assert_eq!(log.seq(), i as u64 + 1);
    }
    assert_eq!(starts(&log, 0), Some(vec![0, 1, 2]));
    assert_eq!(starts(&log, 2), Some(vec![2]));
    assert_eq!(starts(&log, 3), Some(vec![]));
    assert_eq!(starts(&log, 4), None);
}

#[test]
fn trimming_keeps_the_newer_half_and_tells_stale_readers() {
    let mut log = ChangeLog::default();
    let count = CHANGE_LOG_MAX_ENTRIES + 7;
    (0..count).for_each(|i| _ = log.push(insert(i)));
    assert_eq!(starts(&log, 0).map(|s| s.len()), Some(count), "捨てるのは trim だけ");
    log.trim();
    let dropped = count - CHANGE_LOG_MAX_ENTRIES / 2;
    assert_eq!(log.seq(), count as u64);
    assert_eq!(starts(&log, dropped as u64 - 1), None);
    assert_eq!(starts(&log, dropped as u64).unwrap()[0], dropped);
}

#[test]
fn reset_makes_every_reader_start_over() {
    let mut log = ChangeLog::default();
    log.push(insert(0));
    let seen = log.seq();
    log.reset();
    assert_eq!(starts(&log, seen), None);
    assert_eq!(starts(&log, log.seq()), Some(vec![]));
}

/// 1 度に何十万か所も変えると、件数が少なくてもメモリを使う。
#[test]
fn large_edits_are_forgotten_sooner() {
    let mut text = Text::from("a ".repeat(CHANGE_LOG_MAX_CHANGES));
    let edits: Vec<_> = (0..CHANGE_LOG_MAX_CHANGES).map(|i| (i * 2..i * 2 + 1, "b")).collect();
    let mut log = ChangeLog::default();
    log.push(insert(0));
    log.push(text.edit(&edits));
    log.push(insert(1));
    log.trim();
    assert_eq!((log.seq(), starts(&log, 1)), (3, None));
    assert_eq!(starts(&log, 2), Some(vec![1]), "新しいものは残す");
}
