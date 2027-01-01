//! 起動や読み込みを待つ間に打ったもの。順を変えず、後から出る問いの答えにもしない。

use std::fs;
use std::time::Instant;

use editor::{Action, Chord, Handled, HostEvent, Input, Key};
use host::{ChooseEngine, Request, Session};
use testkit::SIZES;

use crate::session::{Running, slow_engine, start, start_with};

fn content(s: &Session, name: &str) -> String {
    let found = s.editor().buffers().find(|(_, b)| b.name == name);
    found.map(|(_, b)| b.text().to_string()).unwrap_or_default()
}

fn resized() -> Input {
    Input::Resize { width: 640.0, height: 480.0, line_height: 20.0, sizes: SIZES }
}

#[test]
fn nothing_overtakes_the_keys_held_for_the_engine() {
    let (engine, go) = slow_engine();
    let mut r = start_with(&[("a.txt", ""), ("b.txt", "")], &["a.txt", "b.txt"], engine);
    r.until("読み込み", |s| s.editor().buffer().name == "b.txt");
    r.keys("C-\\ x y");
    let a = r.session.editor().buffers().find(|(_, b)| b.name == "a.txt").expect("a.txt").0;
    let tab = Input::Press { window: None, action: Action::Show(a) };
    let _ = r.session.handle(tab, &mut r.host);
    r.keys("z");
    r.run("newline");
    go.send(()).expect("engine");
    r.until("起動", Session::is_composer_on);
    assert_eq!((content(&r.session, "b.txt"), content(&r.session, "a.txt")), ("XY".into(), "Z\n".into()));
}

/// 待つ間に打った文字にも、Caps Lock は効く。キーとして読むものには効かない。
#[test]
fn caps_lock_is_kept_while_a_file_opens() {
    let (engine, go) = slow_engine();
    let mut r = start_with(&[("a.txt", "")], &["a.txt"], engine);
    r.keys("C-\\");
    let key = |r: &mut Running, c: char| {
        let _ = r.session.key(Chord::plain(Key::Char(c)), Some(c.to_ascii_uppercase()), &mut r.host);
    };
    r.keys("C-\\");
    key(&mut r, 'a');
    r.keys("C-x");
    key(&mut r, 'h');
    r.keys("C-w");
    key(&mut r, 'b');
    go.send(()).expect("engine");
    r.until("文字", |s| content(s, "a.txt") == "B");
}

/// OS の IME に任せたキーも同じ。文字になって届いても、コマンドになるキーなら、Caps Lock は効かない。
#[test]
fn caps_lock_does_not_change_a_key_that_came_as_text() {
    let mut r = start(&[("a.txt", "")], &["a.txt"]);
    let mut key = |c: char, text: &str| {
        let chord = Chord::plain(Key::Char(c));
        assert_eq!(r.session.key(chord, Some(c.to_ascii_uppercase()), &mut r.host), Handled::No);
        let _ = r.session.handle(Input::Text(text.into()), &mut r.host);
    };
    key('b', "B");
    key('k', "か");
    r.keys("C-x");
    let _ = r.session.key(Chord::plain(Key::Char('h')), Some('H'), &mut r.host);
    let _ = r.session.handle(Input::Text("H".into()), &mut r.host);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt" && !content(s, "a.txt").is_empty());
    assert_eq!(content(&r.session, "a.txt"), "Bか");
    assert!(r.session.editor().view().is_mark_active(), "`C-x h` で全体を選ぶ");
}

/// キーと、それが文字になって届くまでの間に、待つ理由が無くなることもある。
#[test]
fn a_key_that_comes_as_text_after_the_wait_is_still_a_key() {
    for (keys, text, wanted) in
        [("C-x", "H", ("one", true)), ("C-x", "か", ("one", false)), ("", "H", ("Hone", false))]
    {
        let mut r = start(&[("a.txt", "one")], &["a.txt"]);
        if !keys.is_empty() {
            r.keys(keys);
        }
        let key = Chord::plain(Key::Char('h'));
        assert_eq!(r.session.key(key, Some('H'), &mut r.host), Handled::No);
        r.until("読み込み", |s| s.editor().buffer().name == "a.txt" && !s.editor().is_opening());
        let _ = r.session.handle(resized(), &mut r.host);
        let _ = r.session.handle(Input::Text(text.into()), &mut r.host);
        let found = (content(&r.session, "a.txt"), r.session.editor().view().is_mark_active());
        assert_eq!((found.0.as_str(), found.1), wanted, "{keys} {text}");
        // 前に待っていたときのキーを、次の文字と組にしない
        let _ = r.session.handle(Input::Text("h".into()), &mut r.host);
        assert!(r.text().contains('h'), "{keys} {text}: {}", r.text());
    }
}

#[test]
fn turning_the_input_method_on_while_a_file_opens() {
    let (engine, go) = slow_engine();
    let mut r = start_with(&[("a.txt", "")], &["a.txt"], engine);
    r.keys("a C-\\ q r");
    go.send(()).expect("engine");
    r.until("文字", |s| content(s, "a.txt").len() == 3);
    assert_eq!(content(&r.session, "a.txt"), "aQR");
    assert!(r.session.is_composer_on());

    let mut r = start_with(&[("a.txt", "")], &["a.txt"], Box::new(|_, _| Ok(None)));
    r.keys("C-\\");
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    assert_eq!(r.session.take_requests(), [Request::ToggleOsInputMethod]);
}

#[test]
fn typing_ahead_waits_for_the_file() {
    let mut r = start(&[("a.txt", "a"), ("b.txt", "b")], &["a.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    r.keys("C-x C-f b . t x t Enter x C-e C-x h");
    assert_eq!(r.text(), "a", "まだ開いていない間の打鍵は、前のファイルに入れない");
    r.until("読み込み", |s| !s.editor().is_opening());
    assert_eq!(r.text(), "xb");
    assert!(r.session.editor().view().is_mark_active());
}

#[test]
fn opening_can_be_cancelled() {
    let mut r = start(&[("a.txt", "a")], &["a.txt"]);
    r.keys("x C-g y");
    assert_eq!((r.session.editor().buffer().name.as_str(), r.text().as_str()), ("*scratch*", "y"));
}

/// 前のキーがまだ効いていない状態を見て、変換に回してはいけない。
#[test]
fn keys_typed_ahead_reach_the_engine_only_as_text() {
    let mut r = start_with(&[("a.txt", "one")], &[], instant_engine());
    r.keys("C-\\");
    r.until("起動", Session::is_composer_on);
    r.keys("C-x C-f a . t x t Enter C-x h z");
    r.until("読み込み", |s| s.editor().buffer().name.eq_ignore_ascii_case("a.txt"));
    assert_eq!(r.text(), "Z", "C-x h は全体の選択。h は文字ではなく、z が全体と入れ替わる");
}

#[test]
fn closing_waits_for_the_typed_text_only() {
    let mut r = start(&[("a.txt", "a")], &["a.txt"]);
    let _ = r.session.handle(Input::Host(HostEvent::CloseRequested), &mut r.host);
    assert_eq!(r.session.take_requests(), [Request::Quit], "打った文字が無ければ、すぐに閉じる");

    let mut r = start(&[("a.txt", "a")], &["a.txt"]);
    r.keys("x");
    let _ = r.session.handle(Input::Host(HostEvent::CloseRequested), &mut r.host);
    r.until("問い", |s| s.editor().prompt().is_some());
    assert_eq!((r.text().as_str(), r.session.take_requests().len()), ("xa", 0));
}

/// 開き終わらないファイルがあっても、閉じるときの問いには答えられる。
#[test]
fn the_question_of_closing_is_answered_while_a_file_is_still_opening() {
    // `poll` を呼ぶまで、開き終わらない
    let opening = || {
        let mut r = start(&[("a.txt", "a"), ("b.txt", "b")], &["a.txt"]);
        r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
        r.keys("x C-x C-f C-a C-k");
        let path = r.dir.path().join("b.txt").display().to_string();
        let _ = r.session.handle(Input::Text(path), &mut r.host);
        r.keys("Enter");
        assert!(r.session.editor().is_opening() && r.session.editor().prompt().is_none());
        r
    };
    let mut r = opening();
    let _ = r.session.handle(Input::Host(HostEvent::CloseRequested), &mut r.host);
    assert!(r.session.editor().prompt().is_some());
    r.keys("Escape z");
    assert!(r.session.editor().prompt().is_none(), "やめられる");
    r.until("読み込み", |s| s.editor().buffer().name == "b.txt");
    assert_eq!(r.text(), "zb", "問いを閉じた後に打ったものは、開いてから入る");

    let mut r = opening();
    let _ = r.session.handle(Input::Host(HostEvent::CloseRequested), &mut r.host);
    r.keys("n");
    assert_eq!(r.session.take_requests(), [Request::Quit]);

    // 問いが出る前に打ったキーの文字が後から届いても、答えにならない
    for is_loaded_first in [false, true] {
        let mut r = opening();
        assert_eq!(r.session.key(Chord::plain(Key::Char('n')), Some('n'), &mut r.host), Handled::No);
        let _ = r.session.handle(Input::Host(HostEvent::CloseRequested), &mut r.host);
        if is_loaded_first {
            r.until("読み込み", |s| !s.editor().is_opening());
        }
        let _ = r.session.handle(Input::Text("n".into()), &mut r.host);
        r.until("読み込み", |s| !s.editor().is_opening());
        assert_eq!(r.session.take_requests(), []);
        assert!(r.session.editor().prompt().is_some(), "問いは出たまま");
        r.keys("n");
        assert_eq!(r.session.take_requests(), [Request::Quit], "見てから打ったものは、答えになる");
    }
    // 文字が来なかったキーがあっても、答えは 1 度で届く
    let mut r = opening();
    assert_eq!(r.session.key(Chord::plain(Key::Char('n')), Some('n'), &mut r.host), Handled::No);
    let _ = r.session.handle(Input::Host(HostEvent::CloseRequested), &mut r.host);
    r.keys("n");
    assert_eq!(r.session.take_requests(), [Request::Quit]);

    // 問いが出る前に打ったものは、答えにならない
    let mut r = opening();
    r.keys("n");
    let _ = r.session.handle(Input::Host(HostEvent::CloseRequested), &mut r.host);
    r.until("問い", |s| s.editor().prompt().is_some());
    assert_eq!((r.text().as_str(), r.session.take_requests().len()), ("nb", 0));
}

/// 打鍵と、その文字が届くまでの間に、何が挟まっても、後から出た問いの答えにはならない。
#[test]
fn a_letter_never_answers_a_question_that_came_after_its_key() {
    #[derive(Clone, Copy, Debug)]
    enum Between {
        Close,
        Loaded,
        Resized,
    }
    use Between::{Close, Loaded, Resized};

    let orders: [&[Between]; 6] = [
        &[Close],
        &[Close, Loaded],
        &[Loaded, Close],
        &[Loaded, Resized, Close],
        &[Close, Loaded, Resized],
        &[Resized, Close, Resized, Loaded],
    ];
    // 開く途中か、待つものが無いか、先に打ったものが待っているか。`y` は、待っていれば本文に入る
    for (is_opening, ahead) in [(true, ""), (false, ""), (true, "y")] {
        for order in orders {
            let case = format!("{is_opening} {ahead:?} {order:?}");
            let mut r = start(&[("a.txt", "a"), ("b.txt", "b")], &["a.txt"]);
            r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
            r.keys("x");
            if is_opening {
                r.keys("C-x C-f C-a C-k");
                let path = r.dir.path().join("b.txt").display().to_string();
                let _ = r.session.handle(Input::Text(path), &mut r.host);
                r.keys("Enter");
            }
            if !ahead.is_empty() {
                r.keys(ahead);
            }
            assert_eq!(r.session.key(Chord::plain(Key::Char('n')), Some('n'), &mut r.host), Handled::No);
            for between in order {
                let _ = match between {
                    Close => r.session.handle(Input::Host(HostEvent::CloseRequested), &mut r.host),
                    Resized => r.session.handle(resized(), &mut r.host),
                    Loaded => {
                        r.until("読み込み", |s| !s.editor().is_opening());
                        Handled::Yes
                    }
                };
            }
            let _ = r.session.handle(Input::Text("n".into()), &mut r.host);
            r.until("問い", |s| !s.editor().is_opening() && s.editor().prompt().is_some());
            assert_eq!(r.session.take_requests(), [], "{case}");
            r.keys("n");
            assert_eq!(r.session.take_requests(), [Request::Quit], "{case}");
        }
    }
}

/// 閉じるように頼んだ後でも、問いが画面に出る前に打ったものは、答えにならない。
#[test]
fn keys_held_after_a_request_to_close_do_not_answer_its_question() {
    for request in [HostEvent::CloseRequested, HostEvent::QuitRequested] {
        let mut r = start(&[("a.txt", "a")], &["a.txt"]);
        r.keys("x");
        let _ = r.session.handle(Input::Host(request), &mut r.host);
        r.keys("n Enter");
        r.until("問い", |s| s.editor().prompt().is_some());
        assert_eq!((r.text().as_str(), r.session.take_requests()), ("xa", vec![]));
        assert!(r.session.editor().prompt().is_some(), "見ていない問いには答えない");
        r.keys("n");
        assert_eq!(r.session.take_requests(), [Request::Quit]);
    }
}

fn press(r: &mut Running, action: Action) {
    let _ = r.session.handle(Input::Press { window: None, action }, &mut r.host);
}

/// 待つ間に押したもの。入力欄が出るなら、打った続きはそこへ入る。はいかいいえの問いなら、見ていないので答えない。
#[test]
fn keys_held_after_a_click_reach_a_prompt_but_answer_no_question() {
    let mut r = start(&[("a.txt", "a"), ("b.txt", "b")], &["a.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    r.keys("x C-x C-f b . t x t Enter");
    let a = r.session.editor().buffers().find(|(_, b)| b.name == "a.txt").expect("a.txt").0;
    press(&mut r, Action::Close(a));
    r.keys("y");
    r.until("問い", |s| s.editor().prompt().is_some());
    assert_eq!(content(&r.session, "a.txt"), "xa", "変えたものを捨てない");

    let mut r = start(&[("a.txt", "a")], &["a.txt"]);
    press(&mut r, Action::Command("switch-to-buffer"));
    r.keys("z");
    r.until("問い", |s| s.editor().prompt().is_some());
    assert_eq!(r.session.editor().prompt().map(|(_, typed)| typed).as_deref(), Some("z"));
}

/// 打鍵とその文字の間に押したもので出た問いにも、答えない。
#[test]
fn a_letter_never_answers_a_question_that_a_click_opened() {
    let mut r = start(&[("a.txt", "a")], &["a.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    r.keys("x");
    assert_eq!(r.session.key(Chord::plain(Key::Char('n')), Some('n'), &mut r.host), Handled::No);
    press(&mut r, Action::Command("quit"));
    assert!(r.session.editor().prompt().is_some());
    let _ = r.session.handle(Input::Text("n".into()), &mut r.host);
    assert_eq!(r.session.take_requests(), []);
    assert!(r.session.editor().prompt().is_some());
}

/// 出ている問いが、別の問いに替わったときも、前の問いへの打鍵を、後の問いの答えにしない。
#[test]
fn a_letter_for_one_question_does_not_answer_another() {
    let mut r = start(&[("a.txt", "a")], &["a.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    r.keys("x C-x C-f");
    assert_eq!(r.session.key(Chord::plain(Key::Char('n')), Some('n'), &mut r.host), Handled::No);
    let _ = r.session.handle(Input::Host(HostEvent::CloseRequested), &mut r.host);
    let _ = r.session.handle(Input::Text("n".into()), &mut r.host);
    assert_eq!(r.session.take_requests(), []);
    assert!(r.session.editor().prompt().is_some());
}

/// 文字が届くのが遅れても、打った順は変わらない。
#[test]
fn a_late_letter_keeps_its_place_in_the_queue() {
    let mut r = start(&[("a.txt", "a"), ("b.txt", "b")], &["a.txt", "b.txt"]);
    r.until("読み込み", |s| s.editor().buffer().name == "b.txt");
    let a = r.session.editor().buffers().find(|(_, b)| b.name == "a.txt").expect("a.txt").0;
    fs::write(r.dir.path().join("c.txt"), "c").expect("write");
    r.keys("C-x C-f c . t x t Enter");
    assert!(r.session.editor().is_opening());
    assert_eq!(r.session.key(Chord::plain(Key::Char('h')), Some('h'), &mut r.host), Handled::No);
    let _ = r.session.handle(Input::Press { window: None, action: Action::Show(a) }, &mut r.host);
    let _ = r.session.handle(Input::Text("h".into()), &mut r.host);
    r.until("読み込み", |s| !s.editor().is_opening());
    assert_eq!((content(&r.session, "c.txt").as_str(), content(&r.session, "a.txt").as_str()), ("hc", "a"));
}

/// 自分で開いた入力欄なら、開く前に打った文字も、そこへ入る。
#[test]
fn a_letter_typed_ahead_reaches_the_prompt_it_was_meant_for() {
    let mut r = start(&[("a.txt", "a")], &["a.txt"]);
    r.keys("C-x C-f C-a C-k");
    assert_eq!(r.session.key(Chord::plain(Key::Char('b')), Some('b'), &mut r.host), Handled::No);
    r.until("読み込み", |s| s.editor().prompt().is_some());
    let _ = r.session.handle(Input::Text("b".into()), &mut r.host);
    let typed = r.session.editor().prompt().map(|(_, typed)| typed.to_owned());
    assert_eq!(typed.as_deref(), Some("b"));
}

/// 待たせている打鍵は、後から出る問いを見ずに打ったもの。上書きの問いは、それを入れ終えて、手が止まってから出す。
#[test]
fn keys_typed_ahead_do_not_answer_a_question() {
    let (engine, go) = slow_engine();
    let mut r = start_with(&[("a.txt", "one")], &["a.txt"], engine);
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    let path = r.dir.path().join("a.txt");
    fs::write(&path, "changed by others").expect("write");
    r.keys("x C-x C-s C-\\ y");
    let quiet = Instant::now() + constants::files::QUESTION_PAUSE * 2;
    while let Some(left) = quiet.checked_duration_since(Instant::now()) {
        let _ = r.woken.recv_timeout(left);
        r.session.poll(&mut r.host);
        assert!(r.session.editor().prompt().is_none(), "待たせている打鍵がある間は、尋ねない");
    }
    go.send(()).expect("engine");
    r.until("問い", |s| s.editor().prompt().is_some());
    assert_eq!(r.text(), "xYone");
    assert_eq!(fs::read_to_string(&path).expect("read"), "changed by others");
}

fn instant_engine() -> ChooseEngine {
    let (engine, go) = slow_engine();
    go.send(()).expect("go");
    engine
}
