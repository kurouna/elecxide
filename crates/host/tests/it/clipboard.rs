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
    /// この回数だけ、ほかのアプリが開いていて使えない。
    busy: AtomicU32,
    writes: AtomicU32,
    /// 立っている間、応答しない。
    stuck: AtomicBool,
    /// 番号を尋ねられた回数。
    asked: AtomicU32,
    /// 裏の仕事が触りに来た回数。
    entered: AtomicU32,
    /// 1 度書けた後、`busy` に入れる数。
    busy_after: AtomicU32,
    /// 書いた直後に、ほかのアプリが写す文字。
    overtaken: Mutex<Option<String>>,
}

impl Fake {
    /// 写した後の番号を返す。
    fn copied_elsewhere(&self, text: &str) -> u32 {
        let mut now = self.text.lock().expect("text");
        *now = Some(text.into());
        self.version.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn open(&self) -> io::Result<()> {
        self.entered.fetch_add(1, Ordering::SeqCst);
        let start = Instant::now();
        while self.stuck.load(Ordering::SeqCst) && start.elapsed() < crate::LIMIT {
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
        self.asked.fetch_add(1, Ordering::SeqCst);
        Some(self.version.load(Ordering::SeqCst))
    }

    fn read(&self) -> io::Result<Option<String>> {
        self.open()?;
        Ok(self.text())
    }

    fn write(&self, text: &str) -> io::Result<Option<u32>> {
        self.open()?;
        self.writes.fetch_add(1, Ordering::SeqCst);
        let version = self.copied_elsewhere(text);
        self.busy.store(self.busy_after.swap(0, Ordering::SeqCst), Ordering::SeqCst);
        if let Some(newer) = self.overtaken.lock().expect("newer").take() {
            self.copied_elsewhere(&newer);
            return Ok(None);
        }
        Ok(Some(version))
    }
}

/// 裏の仕事が追い付けば、ほかで写したものとして読める。
fn becomes_readable(clipboard: &Clipboard, text: &str) {
    let deadline = Instant::now() + crate::LIMIT;
    while clipboard.read_others().as_deref() != Some(text) {
        assert!(Instant::now() < deadline, "{text:?} を読めない");
        thread::yield_now();
    }
}

/// 裏の仕事が追い付いても、読めるものは無い。
fn stays_unreadable(clipboard: &Clipboard, fake: &Fake) {
    let deadline = Instant::now() + crate::LIMIT;
    loop {
        let before = fake.asked.load(Ordering::SeqCst);
        assert_eq!(clipboard.read_others(), None);
        // 書き終えるまでは、番号を尋ねずに断る。尋ねたなら、書き終えた後の答え
        if fake.asked.load(Ordering::SeqCst) > before {
            return;
        }
        assert!(Instant::now() < deadline, "書き終えない");
        thread::yield_now();
    }
}

/// 終わりまで待つ。手放すと、頼んだ分を書き終える。
fn finish(clipboard: Clipboard, fake: &Fake) -> Option<String> {
    drop(clipboard);
    fake.text()
}

#[test]
fn writing_does_not_wait_for_a_slow_application() {
    let fake = Arc::new(Fake { stuck: true.into(), ..Fake::default() });
    let clipboard = Clipboard::new(fake.clone());
    for i in 0..100 {
        clipboard.write(format!("{i}"));
        assert_eq!(clipboard.read_others(), None, "まだ書いていなくても、自分のものがいちばん新しい");
    }
    assert_eq!(fake.writes.load(Ordering::SeqCst), 0, "待たされていれば、書けている");
    fake.stuck.store(false, Ordering::SeqCst);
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
    stays_unreadable(&clipboard, &fake);
    assert_eq!(fake.text().as_deref(), Some("mine"));
    fake.copied_elsewhere("newer");
    // 書いた直後の後始末と重なっても、次には読める
    becomes_readable(&clipboard, "newer");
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
    stays_unreadable(&clipboard, &fake);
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
    // 混んでいると、試し終える前に諦めて戻る。決めた回数で止まることは、減り切ることで分かる
    while fake.busy.load(Ordering::SeqCst) > 0 {
        thread::yield_now();
    }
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
    becomes_readable(&clipboard, "newer");
}

/// 頼んでから書き始めるまでに写されたものも、頼んだものより新しい。
#[test]
fn what_is_copied_before_a_failing_write_begins_is_read() {
    let fake = Arc::new(Fake { stuck: true.into(), ..Fake::default() });
    fake.copied_elsewhere("old");
    let clipboard = Clipboard::new(fake.clone());
    // 応答しないアプリを待っている間に
    assert_eq!(clipboard.read_others(), None);
    clipboard.write("mine".into());
    fake.copied_elsewhere("newer");
    // 待っていた読みも、その後の書きも、最後まで失敗する
    fake.busy.store(2 * ATTEMPTS, Ordering::SeqCst);
    fake.stuck.store(false, Ordering::SeqCst);
    while fake.busy.load(Ordering::SeqCst) > 0 {
        thread::yield_now();
    }
    becomes_readable(&clipboard, "newer");
}

/// 前に頼んだものが、次を頼んだ後に書かれ、次は書けなかった。前のものを、ほかで写したものと取り違えない。
#[test]
fn an_older_text_of_ours_is_not_taken_for_theirs() {
    let fake = Arc::new(Fake { stuck: true.into(), busy_after: ATTEMPTS.into(), ..Fake::default() });
    let clipboard = Clipboard::new(fake.clone());
    clipboard.write("first".into());
    while fake.entered.load(Ordering::SeqCst) == 0 {
        thread::yield_now();
    }
    clipboard.write("second".into());
    fake.stuck.store(false, Ordering::SeqCst);
    while fake.entered.load(Ordering::SeqCst) < 1 + ATTEMPTS {
        thread::yield_now();
    }
    stays_unreadable(&clipboard, &fake);
    assert_eq!(fake.text().as_deref(), Some("first"));
}

/// 書いた直後に、ほかのアプリが写した。
#[test]
fn what_is_copied_right_after_a_write_is_read() {
    let fake = Arc::new(Fake { overtaken: Mutex::new(Some("newer".into())), ..Fake::default() });
    let clipboard = Clipboard::new(fake);
    clipboard.write("mine".into());
    becomes_readable(&clipboard, "newer");
}
