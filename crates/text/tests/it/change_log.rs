//! elecxzy: src/core/ChangeLog.test.ts

use constants::text::CHANGE_LOG_MAX_ENTRIES;
use text::{Change, ChangeLog, LineCol};

fn change(start: usize) -> Change {
    let at = LineCol { line: 0, col: start };
    Change {
        start,
        old_len: 0,
        new_len: 1,
        start_at: at,
        old_end_at: at,
        new_end_at: LineCol { line: 0, col: start + 1 },
    }
}

fn starts(log: &ChangeLog, seq: u64) -> Option<Vec<usize>> {
    log.since(seq).map(|c| c.map(|c| c.start).collect())
}

#[test]
fn since_returns_later_changes_oldest_first() {
    let mut log = ChangeLog::default();
    assert_eq!(log.seq(), 0);
    for i in 0..3 {
        log.push(change(i));
        assert_eq!(log.seq(), i as u64 + 1);
    }
    assert_eq!(starts(&log, 0), Some(vec![0, 1, 2]));
    assert_eq!(starts(&log, 2), Some(vec![2]));
    assert_eq!(starts(&log, 3), Some(vec![]));
    assert_eq!(starts(&log, 4), None);
}

#[test]
fn drops_the_older_half_and_tells_stale_readers() {
    let mut log = ChangeLog::default();
    for i in 0..=CHANGE_LOG_MAX_ENTRIES {
        log.push(change(i));
    }
    let dropped = CHANGE_LOG_MAX_ENTRIES / 2;
    assert_eq!(log.seq(), CHANGE_LOG_MAX_ENTRIES as u64 + 1);
    assert_eq!(starts(&log, dropped as u64 - 1), None);
    assert_eq!(starts(&log, dropped as u64).unwrap()[0], dropped);
}

#[test]
fn reset_makes_every_reader_start_over() {
    let mut log = ChangeLog::default();
    log.push(change(0));
    let seen = log.seq();
    log.reset();
    assert_eq!(starts(&log, seen), None);
    assert_eq!(starts(&log, log.seq()), Some(vec![]));
}

#[test]
fn shift_follows_the_edit() {
    let c = Change { start: 4, old_len: 3, new_len: 5, ..change(4) };
    assert_eq!([0, 3, 4, 6, 7, 10].map(|at| c.shift(at)), [0, 3, 9, 9, 9, 12]);
}
