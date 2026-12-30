//! 裏の仕事を支える部品。

use std::sync::mpsc::channel;
use std::time::Duration;

use editor::Request;
use host::shelf::Shelf;
use host::timers::Timers;

#[test]
fn timers_ring_in_order_and_cancelled_ones_stay_silent() {
    let (sender, rung) = channel();
    let timers = Timers::start(move |request| sender.send(request).is_ok());
    timers.set(Request(1), Duration::from_millis(60));
    timers.set(Request(2), Duration::from_millis(5));
    timers.set(Request(3), Duration::from_millis(30));
    timers.cancel(Request(3));
    let next = || rung.recv_timeout(Duration::from_secs(20)).expect("ring");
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
