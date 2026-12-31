//! 裏の仕事を支える部品。

use std::sync::mpsc::channel;
use std::time::Duration;

use editor::Request;
use host::backlog::Backlog;
use host::shelf::Shelf;
use host::timers::Timers;

#[test]
fn timers_ring_in_order_and_cancelled_ones_stay_silent() {
    let (sender, rung) = channel();
    let timers = Timers::start(move |request| sender.send(request).is_ok());
    // 混んでいて頼む間が空いても、順が変わらない長さ
    timers.set(Request(1), Duration::from_millis(600));
    timers.set(Request(2), Duration::from_millis(5));
    timers.set(Request(3), Duration::from_millis(300));
    timers.cancel(Request(3));
    let next = || rung.recv_timeout(crate::LIMIT).expect("ring");
    assert_eq!([next(), next()], [Request(2), Request(1)]);
}

#[test]
fn the_shelf_drops_what_was_not_used_lately() {
    let mut shelf = Shelf::new(10);
    shelf.put("a", 4, 1);
    shelf.put("b", 4, 2);
    let a = shelf.take(&"a").expect("a");
    shelf.put("a", 4, a);
    shelf.put("c", 4, 3);
    assert_eq!((shelf.take(&"b"), shelf.take(&"a"), shelf.take(&"c")), (None, Some(1), Some(3)));
    shelf.put("big", 99, 4);
    assert_eq!(shelf.take(&"big"), Some(4), "1 つで上限を超えても、今のものは残す");
}

#[test]
fn waiting_jobs_for_the_same_thing_become_one() {
    let mut backlog = Backlog::default();
    let add = |n: i32| move |waiting: Option<i32>| waiting.unwrap_or(0) + n;
    backlog.put("a", add(1));
    backlog.put("b", add(2));
    backlog.put("a", add(4));
    assert_eq!(backlog.waiting(&"a"), Some(&5));
    assert_eq!([backlog.pop(), backlog.pop(), backlog.pop()], [Some(("a", 5)), Some(("b", 2)), None]);
}

/// 忘れた後に頼んだ仕事は、片付ける側が気付く前でも、消えない。
#[test]
fn a_job_asked_for_after_forgetting_is_not_lost() {
    let mut backlog = Backlog::default();
    backlog.put("a", |_| "古い仕事");
    backlog.forget("a");
    assert!(backlog.waiting(&"a").is_none() && backlog.is_gone(&"a"));
    backlog.put("a", |waiting| waiting.unwrap_or("新しい仕事"));
    assert_eq!(backlog.take_gone(), ["a"]);
    assert_eq!(backlog.pop(), Some(("a", "新しい仕事")));
    assert!(!backlog.is_gone(&"a"));
}
