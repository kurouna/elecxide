use std::fs;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use constants::files::WATCH_QUIET;
use host::watcher::Watcher;

/// 何も届かないことを確かめる長さ。まとめる時間より長い。
const QUIET: Duration = Duration::from_millis(600);

fn start() -> (Watcher, Receiver<()>) {
    let (sender, told) = channel();
    (Watcher::start(move || sender.send(()).is_ok()), told)
}

#[test]
fn changes_in_a_folder_are_told_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (watcher, told) = start();
    watcher.watch(vec![dir.path().join("none"), dir.path().to_owned()]);
    // 見張り始めるのを待つ
    let file = dir.path().join("a.txt");
    while told.recv_timeout(Duration::from_millis(300)).is_err() {
        fs::write(&file, "x").expect("write");
    }
    // 書く間が空いた回は、まとまらないのが正しい。混んだ機械では起きるので、続けて書けるまでやり直す
    loop {
        while told.recv_timeout(QUIET).is_ok() {}
        let start = Instant::now();
        for n in 0..5 {
            fs::write(&file, n.to_string()).expect("write");
        }
        if start.elapsed() < WATCH_QUIET / 2 {
            break;
        }
    }
    assert_eq!(told.recv_timeout(crate::LIMIT), Ok(()));
    assert_eq!(told.recv_timeout(QUIET), Err(RecvTimeoutError::Timeout), "1 度にまとめる");
    watcher.watch(Vec::new());
    std::thread::sleep(QUIET);
    while told.try_recv().is_ok() {}
    fs::write(&file, "y").expect("write");
    assert_eq!(told.recv_timeout(QUIET), Err(RecvTimeoutError::Timeout), "もう見張らない");
}

#[test]
fn watched_folders_can_still_be_renamed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (upper, lower, other) =
        (dir.path().join("a"), dir.path().join("a").join("b"), dir.path().join("a/b/c/d"));
    fs::create_dir_all(&other).expect("dir");
    let (watcher, told) = start();
    watcher.watch(vec![dir.path().to_owned(), upper.clone(), lower.clone()]);
    while told.recv_timeout(Duration::from_millis(300)).is_err() {
        fs::write(lower.join("x.txt"), "x").expect("write");
    }
    while told.recv_timeout(QUIET).is_ok() {}
    fs::write(other.join("x.txt"), "xy").expect("write");
    assert_eq!(told.recv_timeout(QUIET), Err(RecvTimeoutError::Timeout), "頼んでいないフォルダ");
    fs::rename(&upper, dir.path().join("renamed")).expect("rename");
    assert_eq!(told.recv_timeout(crate::LIMIT), Ok(()));
}

#[test]
fn letting_go_ends_the_watch() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (watcher, told) = start();
    watcher.watch(vec![dir.path().to_owned()]);
    drop(watcher);
    assert_eq!(told.recv_timeout(crate::LIMIT), Err(RecvTimeoutError::Disconnected), "裏のスレッドも終わる");
}

/// 打ち込んだ大文字と小文字は、ディスクの上のものと違うことがある。
#[test]
fn a_folder_is_watched_however_it_is_written() {
    if !platform::IGNORE_PATH_CASE {
        return;
    }
    let dir = tempfile::tempdir().expect("temp dir");
    fs::create_dir(dir.path().join("Sub")).expect("dir");
    let (watcher, told) = start();
    watcher.watch(vec![dir.path().to_owned(), dir.path().join("sub")]);
    let ready = dir.path().join("a.txt");
    while told.recv_timeout(Duration::from_millis(300)).is_err() {
        fs::write(&ready, "x").expect("write");
    }
    while told.recv_timeout(QUIET).is_ok() {}
    fs::write(dir.path().join("Sub").join("x.txt"), "x").expect("write");
    // 中のフォルダの時刻が変わった知らせだけでは、足りない OS がある
    while told.recv_timeout(QUIET).is_ok() {}
    fs::write(dir.path().join("Sub").join("x.txt"), "xyz").expect("write");
    assert_eq!(told.recv_timeout(crate::LIMIT), Ok(()));
}
