//! 変換している途中に、ほかのことをしたとき。元: elecxzy `test/e2e/mozc.test.mjs`

use std::io;

use editor::{Action, HostEvent, Input, Pick, Preedit};
use host::ChooseEngine;
use host::input_method::{Engine, Reply, StartEngine};

use crate::session::{Running, start_with};

/// 打った文字を貯め、`enter` で `かな` を付けて確定し、`escape` で捨てるエンジン。
#[derive(Default)]
struct Hoard(String);

impl Engine for Hoard {
    fn name(&self) -> &'static str {
        "Hoard"
    }

    fn send(&mut self, key: &str) -> io::Result<Reply> {
        let mut reply = Reply { consumed: true, ..Reply::default() };
        match key {
            "enter" => reply.committed = format!("<{}>", std::mem::take(&mut self.0)),
            "escape" => self.0.clear(),
            _ => self.0.extend(key.parse().ok().and_then(char::from_u32)),
        }
        reply.preedit = Preedit { text: self.0.clone(), ..Preedit::default() };
        Ok(reply)
    }
}

fn composing(before: &str) -> Running {
    let start: StartEngine = Box::new(|_| Ok(Box::new(Hoard::default())));
    let mut start = Some(start);
    let engine: ChooseEngine = Box::new(move |_, _| Ok(start.take()));
    let mut r = start_with(&[("a.txt", "")], &["a.txt"], engine);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    r.keys("C-\\");
    r.until("起動", |s| s.is_composer_on());
    r.keys(before);
    r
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
