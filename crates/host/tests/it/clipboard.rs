//! 本物のクリップボードには触らず、応答の遅い代わりのもので確かめる。

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use constants::clipboard::{ATTEMPTS, FINISH_LIMIT, READ_LIMIT};
use host::clipboard::{Board, Clipboard};

#[derive(Default)]
struct Fake {
    text: Mutex<Option<String>>,
    version: AtomicU32,
    delay: Duration,
    /// この回数だけ、ほかのアプリが開いていて使えない。
    busy: AtomicU32,
    writes: AtomicU32,
    /// 立っている間、応答しない。
    stuck: AtomicBool,
}

impl Fake {
    fn copied_elsewhere(&self, text: &str) {
        *self.text.lock().expect("text") = Some(text.into());
        self.version.fetch_add(1, Ordering::SeqCst);
    }

    fn open(&self) -> io::Result<()> {
        thread::sleep(self.delay);
        while self.stuck.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(5));
        }
        let left = self.busy.load(Ordering::SeqCst);
        self.busy.store(left.saturating_sub(1), Ordering::SeqCst);
        if left > 0 { Err(io::Error::from(io::ErrorKind::PermissionDenied)) } else { Ok(()) }
    }

    fn text(&self) -> Option<String> {
        self.text.lock().expect("text").clone()
    }
}

impl Board for Fake {
    fn version(&self) -> Option<u32> {
        Some(self.version.load(Ordering::SeqCst))
    }

    fn read(&self) -> io::Result<Option<String>> {
        self.open()?;
        Ok(self.text())
    }

    fn write(&self, text: &str) -> io::Result<Option<u32>> {
        self.open()?;
        self.writes.fetch_add(1, Ordering::SeqCst);
        self.copied_elsewhere(text);
        Ok(self.version())
    }
}

/// 終わりまで待つ。手放すと、頼んだ分を書き終える。
fn finish(clipboard: Clipboard, fake: &Fake) -> Option<String> {
    drop(clipboard);
    fake.text()
}

#[test]
fn writing_does_not_wait_for_a_slow_application() {
    let fake = Arc::new(Fake { delay: Duration::from_millis(300), ..Fake::default() });
    let clipboard = Clipboard::new(fake.clone());
    let start = Instant::now();
    for i in 0..100 {
        clipboard.write(format!("{i}"));
        assert_eq!(clipboard.read_others(), None, "まだ書いていなくても、自分のものがいちばん新しい");
    }
    assert!(start.elapsed() < Duration::from_millis(150), "{:?}", start.elapsed());
    assert_eq!(finish(clipboard, &fake).as_deref(), Some("99"), "終わる前に、最後のものを書く");
    assert!(fake.writes.load(Ordering::SeqCst) <= 2, "間のものは書かない");
}

#[test]
fn only_what_others_copied_is_read() {
    let fake = Arc::new(Fake::default());
    fake.copied_elsewhere("theirs");
    let clipboard = Clipboard::new(fake.clone());
    assert_eq!(clipboard.read_others().as_deref(), Some("theirs"));
    clipboard.write("mine".into());
    while fake.text().as_deref() != Some("mine") {
        thread::yield_now();
    }
    assert_eq!(clipboard.read_others(), None);
    fake.copied_elsewhere("newer");
    // 書いた直後の後始末と重なっても、次には読める
    let deadline = Instant::now() + crate::LIMIT;
    while clipboard.read_others().as_deref() != Some("newer") && Instant::now() < deadline {
        thread::yield_now();
    }
    assert_eq!(clipboard.read_others().as_deref(), Some("newer"));
}

#[test]
fn a_busy_clipboard_is_tried_again() {
    let fake = Arc::new(Fake { busy: 2.into(), ..Fake::default() });
    let clipboard = Clipboard::new(fake.clone());
    clipboard.write("a".into());
    assert_eq!(finish(clipboard, &fake).as_deref(), Some("a"));
}

/// ずっと使えなければ、前にほかで写したものを、新しく切り取ったものの代わりに貼らせない。
#[test]
fn a_failed_write_is_still_the_newest() {
    let fake = Arc::new(Fake { busy: u32::MAX.into(), ..Fake::default() });
    fake.copied_elsewhere("old");
    let clipboard = Clipboard::new(fake.clone());
    clipboard.write("new".into());
    assert_eq!(clipboard.read_others(), None);
    assert_eq!(finish(clipboard, &fake).as_deref(), Some("old"));
}

/// 前に写したアプリが応答しなければ、貼り付けも終了も、決めた時間で諦める。
#[test]
fn an_application_that_never_answers_is_not_waited_for_long() {
    let fake = Arc::new(Fake { stuck: true.into(), ..Fake::default() });
    fake.copied_elsewhere("theirs");
    let clipboard = Clipboard::new(fake.clone());
    let start = Instant::now();
    assert_eq!(clipboard.read_others(), None);
    let waited = start.elapsed();
    assert!(waited >= READ_LIMIT && waited < crate::LIMIT, "{waited:?}");
    // 応答があれば、次には読める
    fake.stuck.store(false, Ordering::SeqCst);
    assert_eq!(clipboard.read_others().as_deref(), Some("theirs"));

    fake.stuck.store(true, Ordering::SeqCst);
    clipboard.write("mine".into());
    let start = Instant::now();
    drop(clipboard);
    let waited = start.elapsed();
    assert!(waited >= FINISH_LIMIT && waited < crate::LIMIT, "{waited:?}");
    assert_eq!(fake.text().as_deref(), Some("theirs"));
    fake.stuck.store(false, Ordering::SeqCst);
}

/// 読めなかったら、決めた回数でやめる。使えるようになれば、次には読める。
#[test]
fn a_failed_read_gives_nothing_and_does_not_break_the_next() {
    let fake = Arc::new(Fake { busy: ATTEMPTS.into(), ..Fake::default() });
    fake.copied_elsewhere("theirs");
    let clipboard = Clipboard::new(fake.clone());
    assert_eq!(clipboard.read_others(), None);
    assert_eq!(fake.busy.load(Ordering::SeqCst), 0, "決めた回数だけ試す");
    assert_eq!(clipboard.read_others().as_deref(), Some("theirs"));
}

/// 書けずに試し直している間に、ほかのアプリが写したものは、自分のものより新しい。
#[test]
fn what_is_copied_during_a_failing_write_is_read() {
    let fake = Arc::new(Fake { busy: ATTEMPTS.into(), ..Fake::default() });
    fake.copied_elsewhere("old");
    let clipboard = Clipboard::new(fake.clone());
    clipboard.write("mine".into());
    while fake.busy.load(Ordering::SeqCst) == ATTEMPTS {
        thread::yield_now();
    }
    fake.copied_elsewhere("newer");
    // 試し終えるまでは、自分のものが新しい
    let deadline = Instant::now() + crate::LIMIT;
    while clipboard.read_others().as_deref() != Some("newer") {
        assert!(Instant::now() < deadline, "読めない");
        thread::yield_now();
    }
}
