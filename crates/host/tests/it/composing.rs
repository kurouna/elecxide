//! 変換している途中に、ほかのことをしたとき。元: elecxzy `test/e2e/mozc.test.mjs`

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use editor::{Action, HostEvent, Input, Pick, Preedit};
use host::input_method::{Engine, Reply, StartEngine};
use host::{ChooseEngine, Request};

use crate::session::{Running, start_with};

/// 打った文字を貯め、`enter` で `かな` を付けて確定し、`escape` で捨てるエンジン。
#[derive(Default)]
struct Hoard {
    text: String,
    /// 立つと、応えなくなる。
    is_dead: Arc<AtomicBool>,
}

impl Engine for Hoard {
    fn name(&self) -> &'static str {
        "Hoard"
    }

    fn send(&mut self, key: &str) -> io::Result<Reply> {
        if self.is_dead.load(Relaxed) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let mut reply = Reply { consumed: true, ..Reply::default() };
        match key {
            "enter" => reply.committed = format!("<{}>", std::mem::take(&mut self.text)),
            "escape" => self.text.clear(),
            _ => self.text.extend(key.parse().ok().and_then(char::from_u32)),
        }
        reply.preedit = Preedit { text: self.text.clone(), ..Preedit::default() };
        Ok(reply)
    }
}

fn composing(before: &str) -> Running {
    breakable(before).0
}

/// 立てるとエンジンが応えなくなる印も返す。
fn breakable(before: &str) -> (Running, Arc<AtomicBool>) {
    let is_dead = Arc::new(AtomicBool::new(false));
    let hoard = Hoard { is_dead: is_dead.clone(), ..Hoard::default() };
    let start: StartEngine = Box::new(|_| Ok(Box::new(hoard)));
    let mut start = Some(start);
    let engine: ChooseEngine = Box::new(move |_, _| Ok(start.take()));
    let mut r = start_with(&[("a.txt", "")], &["a.txt"], engine);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    r.keys("C-\\");
    r.until("起動", |s| s.is_composer_on());
    if !before.is_empty() {
        r.keys(before);
    }
    (r, is_dead)
}

fn send(r: &mut Running, input: Input) {
    let _ = r.session.handle(input, &mut r.host);
}

/// 候補を押すのは、打ちかけの文字をやめて、そちらにすること。次のバッファに、変換中の文字を持ち込まない。
#[test]
fn pressing_a_candidate_drops_what_was_being_composed() {
    let mut r = composing("C-x b a b");
    assert_eq!(r.session.editor().preedit().text, "ab");
    send(&mut r, Input::Candidate(Pick::Turn(1)));
    assert_eq!(r.session.editor().preedit().text, "ab", "見ているだけなら、続けられる");
    send(&mut r, Input::Candidate(Pick::Accept(0)));
    assert!(r.session.editor().prompt().is_none());
    assert_eq!((r.session.editor().preedit().text.as_str(), r.text().contains('a')), ("", false));
    r.keys("c Enter");
    assert!(r.text().contains("<c>"), "前の文字が残らない: {}", r.text());
}

/// タブや題名のボタンを押すと、確定してから働く。
#[test]
fn pressing_a_button_commits_first() {
    let mut r = composing("a b");
    send(&mut r, Input::Press { window: None, action: Action::Command("split-window-right") });
    assert_eq!((r.text().as_str(), r.session.editor().preedit().text.as_str()), ("<ab>", ""));
    assert_eq!(r.session.frame(&testkit::FakeHost::default()).windows.len(), 2);
}

/// 閉じるときも、打った文字を捨てずに、保存するかを尋ねる。
#[test]
fn closing_commits_first() {
    let mut r = composing("a b");
    send(&mut r, Input::Host(HostEvent::CloseRequested));
    assert_eq!(r.text(), "<ab>");
    assert!(r.session.editor().prompt().is_some_and(|(label, _)| label.contains("a.txt")));
}

/// 候補が減って選べなかったときと、マクロの記録中で断ったときは、変換を続けられる。
#[test]
fn a_refused_candidate_keeps_the_composition() {
    let mut r = composing("C-x b a b");
    send(&mut r, Input::Candidate(Pick::Accept(999)));
    assert_eq!(r.session.editor().preedit().text, "ab");
    let mut r = composing("C-x ( C-x b a b");
    send(&mut r, Input::Candidate(Pick::Accept(0)));
    assert!(r.session.editor().prompt().is_some());
    assert_eq!(r.session.editor().preedit().text, "ab");
}

/// 応えなくなっても、見えていた文字は残る。変換のためのキーは、本文には効かない。
#[test]
fn a_dead_engine_loses_nothing_that_was_typed() {
    for (key, left) in [
        ("c", "abc"),
        ("Enter", "ab"),
        ("Backspace", "ab"),
        ("Delete", "ab"),
        ("Tab", "ab"),
        ("Space", "ab"),
        ("F7", "ab"),
        ("Left", "ab"),
        ("C-g", ""),
        ("C-a", "ab"),
        ("C-x", "ab"),
    ] {
        let (mut r, is_dead) = breakable("a b");
        is_dead.store(true, Relaxed);
        r.keys(key);
        assert_eq!((r.text().as_str(), r.session.editor().preedit().text.as_str()), (left, ""), "{key}");
        assert!(r.session.editor().message().is_some_and(|m| m.contains("using the system")), "{key}");
    }
    let (mut r, is_dead) = breakable("");
    is_dead.store(true, Relaxed);
    r.keys("a b");
    assert_eq!(r.text(), "ab", "初めの 1 字も入る");
}

/// 確定してから働くものは、確定に応えなくても、文字を残して働く。
#[test]
fn whatever_commits_first_keeps_the_text_of_a_dead_engine() {
    let press = || Input::Press { window: None, action: Action::Command("split-window-right") };
    let restart = || Input::Press { window: None, action: Action::Command("mozc-restart") };
    let close = || Input::Host(HostEvent::CloseRequested);
    let quit = || Input::Host(HostEvent::QuitRequested);
    for input in [press(), restart(), close(), quit()] {
        let (mut r, is_dead) = breakable("a b");
        is_dead.store(true, Relaxed);
        let shown = format!("{input:?}");
        send(&mut r, input);
        assert_eq!((r.text().as_str(), r.session.editor().preedit().text.as_str()), ("ab", ""), "{shown}");
    }
}

/// 入力欄を押したら、変換中の文字を確定してから、カーソルを動かす。
#[test]
fn words_being_converted_in_the_field_are_kept() {
    let mut r = start_with(&[("a.txt", "")], &["a.txt"], Box::new(|_, _| Ok(None)));
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    r.keys("M-s o");
    send(&mut r, Input::Preedit(Preedit { text: "漢字".into(), ..Preedit::default() }));
    send(&mut r, Input::ClickField { x: 0. });
    send(&mut r, Input::Text("a".into()));
    assert_eq!(r.session.editor().prompt().map(|(_, input)| input).as_deref(), Some("a漢字"));
}

/// 1 文字で答える問いでは、確定がそのまま答えになる。押しただけで答えたことにしない。
#[test]
fn a_click_does_not_answer_with_a_letter_being_converted() {
    let mut r = start_with(&[("a.txt", "one k two")], &["a.txt"], Box::new(|_, _| Ok(None)));
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    r.keys("M-z");
    send(&mut r, Input::Preedit(Preedit { text: "k".into(), ..Preedit::default() }));
    send(&mut r, Input::ClickField { x: 0. });
    assert!(r.session.editor().prompt().is_some());
    assert_eq!((r.text().as_str(), r.session.editor().preedit().text.as_str()), ("one k two", "k"));
}

/// OS の IME で変換している途中でも、同じ。見えている文字で確定し、IME には捨てさせる。
#[test]
fn the_system_input_method_is_settled_first() {
    let shown = |text: &str| Input::Preedit(Preedit { text: text.into(), ..Preedit::default() });
    let press = || Input::Press { window: None, action: Action::Command("split-window-right") };
    for input in [press(), Input::Host(HostEvent::CloseRequested), Input::Host(HostEvent::QuitRequested)] {
        let mut r = start_with(&[("a.txt", "")], &["a.txt"], Box::new(|_, _| Ok(None)));
        r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
        send(&mut r, shown("漢字"));
        send(&mut r, Input::Candidate(Pick::Turn(1)));
        assert_eq!(r.session.editor().preedit().text, "漢字", "見ているだけなら、続けられる");
        let name = format!("{input:?}");
        send(&mut r, input);
        assert_eq!((r.text().as_str(), r.session.editor().preedit().text.as_str()), ("漢字", ""), "{name}");
        assert!(r.session.take_requests().iter().any(|q| matches!(q, Request::DropOsComposition)), "{name}");
    }
}
