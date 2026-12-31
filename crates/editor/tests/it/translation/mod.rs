//! 翻訳。元: elecxzy `src/keybinds/TranslateCommands.test.ts`。エンジンは、試験が演じる。

use editor::{Buffer, Effect, Input, Order, Reply, Request, Task};
use testkit::Harness;
use translate::{Event, Job, Order as Wish, Report, Style, Translation};

const OUTPUT: &str = "*Translation*";

/// エンジンの仕事と、これまでに伝えたこと。古い順。
fn told(h: &Harness) -> Vec<(Request, Wish)> {
    let told = h.effects.iter().filter_map(|effect| match effect {
        Effect::Tell(request, Order::Translation(wish)) => Some((*request, wish.clone())),
        _ => None,
    });
    told.collect()
}

fn starts(h: &Harness) -> usize {
    h.effects.iter().filter(|e| matches!(e, Effect::Start(_, Task::Translator))).count()
}

fn is_ended(h: &Harness, request: Request) -> bool {
    h.effects.iter().any(|e| matches!(e, Effect::Cancel(r) if *r == request))
}

/// 最後に頼んだ翻訳。
#[track_caller]
fn asked(h: &Harness) -> (Request, u64, Job) {
    let last = told(h).into_iter().rev().find_map(|(request, wish)| match wish {
        Wish::Translate(id, job) => Some((request, id, job)),
        Wish::Cancel(_) => None,
    });
    last.expect("nothing was asked")
}

fn count(h: &Harness) -> usize {
    told(h).iter().filter(|(_, wish)| matches!(wish, Wish::Translate(..))).count()
}

/// 前置引数を付けて頼む。
fn ask<'h>(h: &'h mut Harness, command: &str) -> &'h mut Harness {
    h.keys("C-u M-x").type_text(command).keys("Enter")
}

/// 最後に頼んだ翻訳に、起きた。
fn happen(h: &mut Harness, events: impl IntoIterator<Item = Event>) {
    let (request, job, _) = asked(h);
    report(h, request, job, events);
}

fn report(h: &mut Harness, request: Request, job: u64, events: impl IntoIterator<Item = Event>) {
    let reports = events.into_iter().map(|event| Report { job, event }).collect();
    h.answer_to(request, Reply::Translation(reports), false);
}

fn text(text: &str) -> Event {
    Event::Text(text.into())
}

fn done(text: &str) -> Event {
    Event::Finished(Ok(Translation { text: text.into(), ..Translation::default() }))
}

fn buffer<'h>(h: &'h Harness, name: &str) -> Option<&'h Buffer> {
    h.editor.buffers().find(|(_, buffer)| buffer.name == name).map(|(_, buffer)| buffer)
}

fn shown(h: &Harness) -> Option<String> {
    buffer(h, OUTPUT).map(|b| b.text().to_string())
}

// --- 待たせる前に断る ---

#[test]
fn what_cannot_be_translated_is_refused_at_once() {
    let long = "あ".repeat(20_001) + "|";
    for (state, command, why) in [
        ("ab|", "translate-region", "No region: use translate-buffer for the whole buffer"),
        ("a|¦b", "translate-region-replace", "No region: use translate-buffer for the whole buffer"),
        ("a¦ \n|b", "translate-region", "Nothing to translate"),
        (" \n　|", "translate-buffer", "Nothing to translate"),
        (&long, "translate-buffer", "Text is too long to translate (20001 characters, limit 20000)"),
    ] {
        let mut h = Harness::new(state);
        // 尋ねる前に
        ask(&mut h, command);
        assert_eq!((h.message(), count(&h), starts(&h)), (why, 0, 0), "{command}");
    }
}

#[test]
fn a_read_only_buffer_is_refused_only_when_it_is_replaced() {
    for (command, count_after) in [
        ("translate-region-replace", 0),
        ("translate-buffer-replace", 0),
        ("translate-region", 1),
        ("translate-buffer", 1),
    ] {
        let mut h = Harness::new("¦ab|");
        h.command("read-only-mode").command(command);
        assert_eq!(count(&h), count_after, "{command}");
        assert_eq!(h.message() == "Buffer is read-only", count_after == 0, "{command}");
    }
}

// --- 隣に見せる ---

#[test]
fn a_translation_flows_into_the_buffer_beside() {
    let mut h = Harness::new("x ¦Hello.| y");
    let here = h.window();
    h.command("translate-region");
    let (_, _, job) = asked(&h);
    assert_eq!((&*job.text, job.target.code, job.style), ("Hello.", "ja", None));
    assert_eq!(h.message(), "Translating… (C-g to cancel)");

    happen(&mut h, [Event::Starting]);
    assert_eq!(h.message(), "Starting the translation engine… (C-g to cancel)");
    happen(&mut h, [Event::Progress { done: 0, total: 1 }, text("\n  ")]);
    assert_eq!((h.message(), shown(&h)), ("Translating… (C-g to cancel)", None), "空白だけでは開かない");
    happen(&mut h, [text("こん")]);
    assert_eq!(shown(&h).as_deref(), Some("\n  こん"));
    happen(&mut h, [text("にちは")]);
    assert_eq!(shown(&h).as_deref(), Some("\n  こんにちは"));
    assert_eq!((h.window(), h.editor.windows().ids().len()), (here, 2));

    happen(&mut h, [done("こんにちは。")]);
    assert_eq!(shown(&h).as_deref(), Some("こんにちは。"));
    assert_eq!(h.message(), "Translated into Japanese");
    assert_eq!((h.text().as_str(), h.editor.windows().ids().len()), ("x Hello. y", 2));
    h.elapse();
    assert_eq!(h.message(), "Translated into Japanese", "秒数を出し続けない");
}

#[test]
fn the_whole_buffer_is_sent_and_japanese_goes_to_english() {
    let mut h = Harness::new("今日は|晴れ。\n");
    h.command("translate-buffer");
    let (_, _, job) = asked(&h);
    assert_eq!((&*job.text, job.target.code), ("今日は晴れ。\n", "en"));
}

#[test]
fn a_reason_is_told_without_opening_a_buffer() {
    let mut h = Harness::new("¦ab|");
    h.command("translate-region");
    happen(&mut h, [text(" \n"), Event::Finished(Err("elecdex not found".into()))]);
    assert_eq!((h.message(), shown(&h)), ("elecdex not found", None));
}

#[test]
fn a_translation_that_never_streamed_is_still_shown() {
    let mut h = Harness::new("¦ab|");
    h.command("translate-region");
    happen(&mut h, [done("x")]);
    assert_eq!(shown(&h).as_deref(), Some("x"));
}

#[test]
fn what_was_lost_is_told() {
    let mut h = Harness::new("¦ab|");
    h.command("translate-region");
    let lost = Translation { text: "x".into(), is_cut: true, untranslated: 1 };
    happen(&mut h, [Event::Finished(Ok(lost))]);
    assert!(h.message().ends_with("1 block came back empty and was left as is)"), "{}", h.message());
}

#[test]
fn a_closed_translation_is_shown_again_at_the_end() {
    let mut h = Harness::new("¦ab|");
    h.command("translate-region");
    happen(&mut h, [text("half")]);
    h.execute("kill-buffer", &[OUTPUT]);
    happen(&mut h, [text(" more")]);
    assert_eq!(shown(&h), None, "閉じたものを、勝手に開かない");
    happen(&mut h, [done("half more")]);
    assert_eq!(shown(&h).as_deref(), Some("half more"));
}

/// 隠したペインを、開き直さない。
#[test]
fn a_hidden_translation_stays_hidden() {
    let mut h = Harness::new("¦ab|");
    h.command("translate-region");
    happen(&mut h, [text("half")]);
    h.command("delete-other-windows");
    happen(&mut h, [text(" more"), done("half more.")]);
    assert_eq!(h.editor.windows().ids().len(), 1);
    assert_eq!(shown(&h).as_deref(), Some("half more."));
}

#[test]
fn the_cursor_follows_the_end_unless_it_reads_elsewhere() {
    let mut h = Harness::new("¦ab|");
    h.command("translate-region");
    happen(&mut h, [text("one\ntwo")]);
    h.keys("C-x o");
    assert_eq!(h.state(), "one\ntwo|");
    happen(&mut h, [text(" three")]);
    assert_eq!(h.state(), "one\ntwo three|");
    h.keys("M-<");
    happen(&mut h, [text("\nfour"), done("one\nTWO three\nfour")]);
    assert_eq!(h.state(), "|one\nTWO three\nfour");
    h.type_text("x");
    assert_eq!(h.text(), "one\nTWO three\nfour", "書き換えられない");
}

/// カーソルは終わりに残したまま、ホイールで読み返しているところも。
#[test]
fn the_view_follows_the_end_unless_it_was_scrolled_back() {
    let mut h = Harness::new("¦ab|");
    h.command("translate-region");
    let lines = |from: usize| (from..from + 200).map(|i| format!("line {i}\n")).collect::<String>();
    happen(&mut h, [text(&lines(0))]);
    let window = h.frame().windows[1].id;
    let top = |h: &Harness| h.frame().windows[1].rows[0].line;
    let first = top(&h);
    happen(&mut h, [text(&lines(200)), text(&lines(400))]);
    let second = top(&h);
    assert!(0 < first && first + 300 < second, "{first} {second}");
    let _ = h.send(Input::Scroll { window, rows: -150. });
    let read = top(&h);
    happen(&mut h, [text(&lines(600))]);
    assert_eq!(top(&h), read);
    let _ = h.send(Input::Scroll { window, rows: 1e6 });
    let end = top(&h);
    happen(&mut h, [text(&lines(800))]);
    assert!(top(&h) > end, "終わりに戻れば、また追う");
}

#[test]
fn a_new_translation_replaces_the_shown_one() {
    let mut h = Harness::new("¦ab|");
    for word in ["one", "two"] {
        h.command("translate-buffer");
        happen(&mut h, [text(word), done(word)]);
        assert_eq!(shown(&h).as_deref(), Some(word));
    }
    assert_eq!((h.editor.windows().ids().len(), starts(&h)), (2, 1), "エンジンは使い回す");
}

#[test]
fn blocks_and_seconds_are_told() {
    let mut h = Harness::new("¦ab|");
    h.command("translate-region");
    h.elapse();
    assert_eq!(h.message(), "Translating… 1s (C-g to cancel)");
    happen(&mut h, [Event::Progress { done: 1, total: 3 }]);
    assert_eq!(h.message(), "Translating… 1/3 blocks, 1s (C-g to cancel)");
    // 使う人が見ている知らせは、消さない
    h.execute("undo", &[]);
    let message = h.message().to_owned();
    happen(&mut h, [Event::Progress { done: 2, total: 3 }]);
    assert_eq!(h.message(), message);
    h.keys("C-b");
    h.elapse();
    assert_eq!(h.message(), "Translating… 2/3 blocks, 2s (C-g to cancel)");
}

// --- 訳先と文体 ---

#[test]
fn a_prefix_asks_for_the_language_and_the_style() {
    // そのまま Enter なら、既定の訳先。日本語なら文体も
    for (state, keys, code, style) in [
        ("¦ab|", "Enter Enter", "ja", None),
        ("¦あ|", "Enter", "en", None),
        ("¦ab|", "Enter p o l Enter", "ja", Some(Style::Polite)),
        ("¦ab|", "j a Enter p l a i n Enter", "ja", Some(Style::Plain)),
        ("¦ab|", "g e r m Enter", "de", None),
        ("¦ab|", "j a - e a s y Enter", "ja-easy", None),
        ("¦ab|", "h a n s Enter", "zh-hans", None),
    ] {
        let mut h = Harness::new(state);
        ask(&mut h, "translate-region");
        assert_eq!(count(&h), 0, "{keys}");
        h.keys(keys);
        assert_eq!(count(&h), 1, "{keys}: {}", h.message());
        let (_, _, job) = asked(&h);
        assert_eq!((job.target.code, job.style), (code, style), "{keys}");
    }
}

#[test]
fn an_unknown_answer_is_not_taken() {
    let mut h = Harness::new("¦ab|");
    ask(&mut h, "translate-region").type_text("klingon").keys("Enter");
    assert_eq!(count(&h), 0);
    h.keys("C-g");
    assert_eq!((count(&h), h.message()), (0, "Quit"));
    ask(&mut h, "translate-region").keys("Enter").type_text("rude").keys("Enter C-g");
    assert_eq!(count(&h), 0);
}

// --- 置き換える ---

#[test]
fn the_region_is_replaced_in_one_step() {
    let mut h = Harness::new("a |Hello.b");
    h.type_text("typed ").keys("C-Space C-e C-b").command("translate-region-replace");
    happen(&mut h, [text("こん"), done("こんにちは。")]);
    assert_eq!(h.state().replace('¦', ""), "a typed こんにちは。|b");
    assert_eq!((h.message(), shown(&h)), ("Translated into Japanese", None));
    h.keys("C-/");
    assert_eq!(h.text(), "a typed Hello.b");
}

#[test]
fn the_whole_buffer_is_replaced() {
    let mut h = Harness::new("One.\n\nT|wo.\n");
    h.command("translate-buffer-replace");
    happen(&mut h, [done("一。\n\n二。\n")]);
    assert_eq!(h.text(), "一。\n\n二。\n");
    h.keys("C-/");
    assert_eq!(h.text(), "One.\n\nTwo.\n");
}

/// 待つ間に別のバッファを見ていても、頼んだバッファが置き換わる。見ている方は動かない。
#[test]
fn a_buffer_out_of_sight_is_replaced() {
    let mut h = Harness::new("¦two| x");
    h.open("other.txt", "ab|c");
    h.execute("switch-to-buffer", &["test.txt"]);
    h.command("translate-region-replace");
    h.execute("switch-to-buffer", &["other.txt"]);
    happen(&mut h, [text("二"), done("二")]);
    assert_eq!((&*h.state(), h.message(), shown(&h)), ("ab|c", "Translated into Japanese", None));
    h.execute("switch-to-buffer", &["test.txt"]);
    assert_eq!(h.text(), "二 x");
    h.keys("C-/");
    assert_eq!(h.text(), "two x");
}

#[test]
fn a_translation_with_no_place_to_go_is_shown() {
    let start = |command| {
        let mut h = Harness::new("¦two| x");
        h.open("other.txt", "|");
        h.execute("switch-to-buffer", &["test.txt"]);
        h.command(command);
        h
    };
    let changed = "The text has changed meanwhile: translation shown in *Translation*";
    // 中が変わった
    let mut h = start("translate-region-replace");
    h.keys("C-Space Backspace").type_text("O");
    happen(&mut h, [done("二")]);
    assert_eq!((&*h.text(), shown(&h).as_deref(), h.message()), ("twO x", Some("二"), changed));
    // 全体は、前や後ろに足しただけでも
    for keys in ["M-< C-Space", "M-> C-Space"] {
        let mut h = start("translate-buffer-replace");
        h.keys(keys).type_text("!");
        let before = h.text();
        assert!(["!two x", "two x!"].contains(&&*before), "{before}");
        happen(&mut h, [done("二")]);
        assert_eq!((h.text(), shown(&h).as_deref(), h.message()), (before, Some("二"), changed));
    }
    // 選んだ所だけなら、ほかが変わってもよい
    let mut h = start("translate-region-replace");
    h.keys("M-> C-Space").type_text("!");
    happen(&mut h, [done("二")]);
    assert_eq!(h.text(), "二 x!");
    h.type_text("?").keys("C-/");
    assert_eq!(h.text(), "二 x!", "前の文字とは別に戻る");
    h.keys("C-/");
    assert_eq!(h.text(), "two x!");

    let mut h = start("translate-region-replace");
    h.execute("kill-buffer", &["test.txt"]);
    happen(&mut h, [done("二")]);
    assert_eq!(shown(&h).as_deref(), Some("二"));
    assert_eq!(h.message(), "The buffer is gone: translation shown in *Translation*");

    let mut h = start("translate-region-replace");
    h.command("read-only-mode");
    happen(&mut h, [done("二")]);
    assert_eq!((&*h.text(), shown(&h).as_deref()), ("two x", Some("二")));
    assert_eq!(h.message(), "Buffer is read-only: translation shown in *Translation*");
}

// --- やめる ---

#[test]
fn quitting_ends_the_translation_but_keeps_the_engine() {
    let mut h = Harness::new("¦ab|");
    h.command("translate-region-replace");
    let (request, id, _) = asked(&h);
    h.keys("C-g");
    assert_eq!(h.message(), "Canceled");
    assert_eq!(told(&h).last(), Some(&(request, Wish::Cancel(id))));
    assert!(!is_ended(&h, request));
    // 後から届いたものは、捨てる
    report(&mut h, request, id, [Event::Starting, text("x"), done("x")]);
    h.elapse();
    assert_eq!((h.message(), &*h.text(), shown(&h)), ("Canceled", "ab", None));
    h.keys("C-g");
    assert_eq!(h.message(), "Quit", "もう待っていない");

    // 前のものの知らせは、次の翻訳に混ざらない
    h.command("translate-buffer");
    assert_eq!((starts(&h), asked(&h).0), (1, request));
    report(&mut h, request, id, [text("old"), done("old")]);
    happen(&mut h, [text("new")]);
    assert_eq!(shown(&h).as_deref(), Some("new"));
}

/// 本文の改行は、いつも LF。途中でやめても、CR が残らない。
#[test]
fn a_streamed_translation_has_no_carriage_returns() {
    let mut h = Harness::new("¦ab|");
    h.command("translate-region");
    happen(&mut h, [text("\r\nひとつ\r\nふたつ"), text("\r\n\r\nみっつ\rよっつ")]);
    h.keys("C-g");
    assert_eq!(shown(&h).as_deref(), Some("\nひとつ\nふたつ\n\nみっつ\nよっつ"));
}

#[test]
fn what_was_shown_stays_after_quitting() {
    let mut h = Harness::new("¦ab|");
    h.command("translate-region");
    happen(&mut h, [text("half")]);
    h.keys("C-g");
    assert_eq!(shown(&h).as_deref(), Some("half"));
}

#[test]
fn one_is_translated_at_a_time() {
    let mut h = Harness::new("¦ab|");
    h.command("translate-region");
    let (request, first, _) = asked(&h);
    ask(&mut h, "translate-buffer-replace").type_text("n");
    h.elapse();
    assert_eq!((count(&h), h.message()), (1, "Translating… 1s (C-g to cancel)"), "ほかは尋ねない");
    h.type_text("z");
    assert_eq!(h.text(), "z", "もう尋ねていない");
    h.command("translate-buffer").type_text("y");
    let (again, second, _) = asked(&h);
    assert_eq!((count(&h), again, first != second), (2, request, true));
    report(&mut h, request, first, [done("one")]);
    assert_eq!(shown(&h), None);
    happen(&mut h, [done("two")]);
    assert_eq!(shown(&h).as_deref(), Some("two"));
    h.command("translate-buffer");
    assert_eq!(count(&h), 3, "終わった後は確かめない");
}

#[test]
fn one_that_ends_while_asked_about_is_not_missed() {
    for (answer, count_after) in [("n", 1), ("y", 2)] {
        let mut h = Harness::new("¦ab|");
        h.command("translate-region");
        h.command("translate-buffer");
        happen(&mut h, [done("one")]);
        h.type_text(answer);
        assert_eq!((count(&h), shown(&h).as_deref()), (count_after, Some("one")));
    }
}

// --- エンジン ---

#[test]
fn the_engine_can_be_stopped() {
    let mut h = Harness::new("¦ab|");
    h.command("translate-stop-engine");
    assert_eq!((h.message(), starts(&h)), ("Translation engine is not running", 0));

    h.command("translate-region");
    let request = asked(&h).0;
    h.command("translate-stop-engine");
    assert_eq!(h.message(), "Translation engine stopped");
    assert!(is_ended(&h, request));
    h.elapse();
    assert_eq!(h.message(), "Translation engine stopped", "訳すのもやめた");
    h.command("translate-stop-engine");
    assert_eq!(h.message(), "Translation engine is not running");
    // 次は、起こし直す
    h.command("translate-region");
    assert_eq!((starts(&h), count(&h)), (2, 2));
}

#[test]
fn an_engine_that_ended_unused_is_started_again() {
    let mut h = Harness::new("¦ab|");
    h.command("translate-region");
    happen(&mut h, [done("x")]);
    let message = h.message().to_owned();
    h.answer_to(asked(&h).0, Reply::Ended(Ok(())), true);
    assert_eq!(h.message(), message, "使う人には関わりが無い");
    h.command("translate-region");
    assert_eq!((starts(&h), count(&h)), (2, 2));

    // 頼むのと、すれ違った
    let (old, id, job) = asked(&h);
    h.answer_to(old, Reply::Ended(Ok(())), true);
    let (new, again, same) = asked(&h);
    assert_eq!((starts(&h), count(&h), again, same), (3, 3, id, job));
    assert_ne!(old, new);
    happen(&mut h, [text("y")]);
    assert_eq!(shown(&h).as_deref(), Some("y"));
}

/// 引き受けないまま終わり続けるエンジンに、頼み続けない。
#[test]
fn an_engine_that_never_takes_the_job_is_given_up() {
    let mut h = Harness::new("¦ab|");
    h.command("translate-region");
    h.answer_to(asked(&h).0, Reply::Ended(Ok(())), true);
    assert_eq!((starts(&h), count(&h)), (2, 2));
    h.answer_to(asked(&h).0, Reply::Ended(Ok(())), true);
    assert_eq!((h.message(), starts(&h), count(&h)), ("The translation engine ended", 2, 2));
    // 次に頼むときは、また 1 度は頼み直す
    h.command("translate-region");
    h.answer_to(asked(&h).0, Reply::Ended(Ok(())), true);
    assert_eq!((starts(&h), count(&h)), (4, 4));
}

#[test]
fn an_engine_that_falls_over_is_told_once() {
    for (reply, why) in
        [(Err("it fell over".to_owned()), "it fell over"), (Ok(()), "The translation engine ended")]
    {
        let mut h = Harness::new("¦ab|");
        h.command("translate-region");
        happen(&mut h, [Event::Progress { done: 0, total: 1 }]);
        h.answer_to(asked(&h).0, Reply::Ended(reply), true);
        assert_eq!((h.message(), starts(&h), count(&h)), (why, 1, 1));
        h.elapse();
        assert_eq!(h.message(), why);
    }
}

#[test]
fn a_rectangle_is_refused() {
    let mut h = Harness::new("|abc\ndef");
    h.keys("C-x Space C-f C-n");
    ask(&mut h, "translate-region-replace");
    assert_eq!((h.message(), count(&h)), ("Not available for a rectangle", 0));
}
