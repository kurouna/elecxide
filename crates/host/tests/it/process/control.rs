//! 止めることと、片付くのを待つこと。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use editor::Reply;
use host::process::control::Control;
use host::process::live;

/// 待った後には、子の後始末が済んでいる。だから、終わってよい。
#[test]
fn waiting_ends_after_the_children_are_cleared_away() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (control, is_over) = (Arc::new(Control::default()), Arc::new(AtomicBool::new(false)));
    let (started, is_started) = channel();
    let (root, heard, over) = (dir.path().to_owned(), control.clone(), is_over.clone());
    thread::spawn(move || {
        live::run(&root, None, &heard, |reply, _| match reply {
            Reply::Ended(_) => {
                // 後始末が長引いても
                thread::sleep(Duration::from_millis(100));
                over.store(true, SeqCst);
            }
            _ => _ = started.send(()),
        });
    });
    is_started.recv_timeout(crate::LIMIT).expect("the prompt");
    control.stop();
    assert!(control.wait(Instant::now() + crate::LIMIT));
    assert!(is_over.load(SeqCst));
}

#[test]
fn waiting_is_given_up_at_the_limit_and_needs_a_child() {
    let started = Instant::now();
    assert!(crate::stopped().wait(started + crate::LIMIT));
    assert!(started.elapsed() < crate::LIMIT, "子がいなければ待たない");

    let dir = tempfile::tempdir().expect("temp dir");
    let control = Control::default();
    thread::scope(|scope| {
        let (started, is_started) = channel();
        let control = &control;
        scope.spawn(move || live::run(dir.path(), None, control, |_, _| _ = started.send(())));
        is_started.recv_timeout(crate::LIMIT).expect("the prompt");
        // 止めていないので、終わらない
        assert!(!control.wait(Instant::now() + Duration::from_millis(50)));
        control.stop();
        assert!(control.wait(Instant::now() + crate::LIMIT), "もう 1 度待てる");
    });
}
