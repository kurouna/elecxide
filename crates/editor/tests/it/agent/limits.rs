//! 動かす数と、開いておく数。どれを休ませるか。

use agent::{Event, Later, Opening};
use editor::Reply;
use testkit::Harness;

use super::several::*;
use super::{TOGGLE, asks, finished, message, said, started, trusting};

/// 5 つ目が要るときは、いちばん前に使った、休ませられるものを休ませる。
#[test]
fn the_oldest_idle_conversation_makes_room() {
    let mut h = working(4);
    hear(&mut h, 1, vec![Event::Titled("Alpha".into()), Event::Knobs(mode("plan")), finished()]);
    hear(&mut h, 2, vec![Event::Titled("Beta".into()), finished()]);
    h.type_text("half").command(NEW);
    let gone: Vec<_> = (0..4).map(|n| is_cancelled(&h, started(&h)[n].0)).collect();
    assert_eq!(gone, [false, true, false, false]);
    assert!(h.message().contains(PAUSED) && h.message().contains("keeps working"), "{}", h.message());
    let all = listed(&mut h);
    assert!(all.iter().any(|line| line.starts_with("paused") && line.contains("Alpha")), "{all:?}");
    switch(&mut h, "Alpha");
    assert!(said(&h).contains("Paused to make room: it continues when you send a message."), "{}", said(&h));
    // 送ると、同じ会話を、設定も戻して起こす。また 1 つ休む
    h.type_text("on").keys("Enter");
    let expected = Opening::Again { id: "s1".into(), replays: false, knobs: mode("plan") };
    assert_eq!(openings(&h).last(), Some(&expected));
    assert!(is_cancelled(&h, started(&h)[2].0) && h.message().contains(PAUSED), "{}", h.message());
}

/// 休ませたのは、落ちたのではない。まだ見ていない終わりは、そのまま残す。
#[test]
fn a_paused_conversation_has_not_exited() {
    for (rest, mark) in [
        (finished(), "[Claude done]"),
        (Event::Rested(agent::Rest::CutShort("no".into())), "[Claude failed]"),
    ] {
        let mut h = working(4);
        hear(&mut h, 0, vec![rest]);
        h.command(NEW).command(TOGGLE);
        for n in 1..4 {
            hear(&mut h, n, vec![Event::Withdrawn(0)]);
        }
        assert!(is_cancelled(&h, started(&h)[0].0));
        let segments = h.frame().windows[0].mode_line.segments().concat();
        // 働いているものもあるが、急ぐものから
        assert!(segments.iter().any(|s| s.text == mark), "{mark}");
    }
}

/// 働いているもの、問いのあるもの、後で開けないものは、休ませない。何も変えずに断る。
#[test]
fn nobody_is_paused_who_would_lose_something() {
    let mut h = working(3);
    hear(&mut h, 1, vec![asks(1)]);
    h.command(NEW);
    work(&mut h, 3, false);
    hear(&mut h, 3, vec![finished()]);
    h.type_text("half").command(NEW);
    let full = "4 conversations are running: switch to one with C-c C-b and close it with M-x agent-close-conversation";
    assert_eq!((h.message(), started(&h).len()), (full, 4));
    assert_eq!((title(&h).as_str(), message(&h).as_str()), ("Claude  4/4", "half"));
    // 書きかけを送る所でも、閉じれば始められる
    h.command(CLOSE).keys("y").command(NEW);
    assert_eq!(started(&h).len(), 5, "{}", h.message());
}

#[test]
fn there_is_a_limit_to_open_conversations() {
    let mut h = trusting();
    h.command(TOGGLE);
    for n in 0..16 {
        if n > 0 {
            h.command(NEW);
        }
        work(&mut h, n, true);
        // 手が空いていれば休ませられるが、見せている間に次を始めると入れ替わる
        let previous = n.checked_sub(1);
        previous.into_iter().for_each(|n| hear(&mut h, n, vec![finished()]));
    }
    assert_eq!(title(&h), "Claude  16/16");
    h.command(NEW);
    assert_eq!(h.message(), "16 conversations are open: close one with M-x agent-close-conversation");
    assert_eq!((started(&h).len(), title(&h).as_str()), (16, "Claude  16/16"));
}

/// 休ませるのは、番号で開き直せるものも。閉じるか入れ替えるときは、一覧に出ないので、失わせない。
#[test]
fn a_conversation_that_is_never_listed_can_be_paused_but_not_dropped() {
    let mut h = trusting();
    h.command(TOGGLE);
    for (n, later) in [Later::ById, Later::Never, Later::Listed, Later::Listed].into_iter().enumerate() {
        if n > 0 {
            h.command(NEW);
        }
        hear(&mut h, n, vec![opened_as(&format!("s{n}"), later), Event::Ready]);
        h.type_text("task").keys("Enter");
    }
    // 裏にあり、いちばん前に使ったのに、開き直せない
    hear(&mut h, 1, vec![Event::Titled("Beta".into()), finished()]);
    h.command(NEW);
    assert!(h.message().starts_with("4 conversations are running"), "{}", h.message());
    hear(&mut h, 0, vec![Event::Titled("Alpha".into()), finished()]);
    h.command(NEW);
    let gone: Vec<_> = (0..4).map(|n| is_cancelled(&h, started(&h)[n].0)).collect();
    assert_eq!(gone, [true, false, false, false]);

    // 見せているときは、入れ替えず、閉じる前に尋ねる
    let mut h = trusting();
    h.command(TOGGLE);
    hear(&mut h, 0, vec![opened_as("s0", Later::ById), Event::Ready]);
    h.type_text("task").keys("Enter");
    hear(&mut h, 0, vec![finished()]);
    h.command(CLOSE);
    assert!(label(&h).is_some());
    h.keys("n").command(NEW);
    assert_eq!(title(&h), "Claude  2/2");
}

/// 見せている会話は、手が空いていても、休ませない。
#[test]
fn the_conversation_now_shown_is_not_paused() {
    let mut h = trusting();
    h.command(TOGGLE);
    for n in 0..4 {
        if n > 0 {
            h.command(NEW);
        }
        hear(&mut h, n, vec![opened_as(&format!("s{n}"), Later::ById), Event::Ready]);
        h.type_text("task").keys("Enter");
    }
    hear(&mut h, 3, vec![finished()]);
    h.command(NEW);
    assert!(h.message().starts_with("4 conversations are running"), "{}", h.message());
    assert!(!is_cancelled(&h, started(&h)[3].0));
}

/// 順は、始めた順ではなく、最後に見せたか送った順。
#[test]
fn the_order_is_that_of_use() {
    let mut h = working(4);
    for (n, name) in ["Alpha", "Beta", "Gamma", "Delta"].into_iter().enumerate() {
        hear(&mut h, n, vec![Event::Titled(name.into()), finished()]);
    }
    // 見せた
    switch(&mut h, "Alpha");
    switch(&mut h, "Delta");
    let order = |h: &mut Harness| -> Vec<&str> {
        let all = listed(h);
        let name = |line: &String| ["Alpha", "Beta", "Gamma", "Delta"].into_iter().find(|n| line.contains(n));
        all.iter().filter_map(name).collect()
    };
    assert_eq!(order(&mut h), ["Alpha", "Gamma", "Beta", "Delta"]);
    h.type_text("on").keys("Enter").command(NEW);
    let gone: Vec<_> = (0..4).map(|n| is_cancelled(&h, started(&h)[n].0)).collect();
    assert_eq!(gone, [false, true, false, false], "いちばん前に使ったのは Beta");
}

/// 休んだ会話は、送れば、休んでいない。
#[test]
fn a_paused_conversation_comes_back() {
    let mut h = working(4);
    hear(&mut h, 0, vec![Event::Titled("Alpha".into()), finished()]);
    hear(&mut h, 1, vec![Event::Titled("Beta".into()), finished()]);
    h.command(NEW);
    switch(&mut h, "Alpha");
    h.type_text("on").keys("Enter");
    let all = listed(&mut h);
    let paused: Vec<_> = all.iter().filter(|line| line.starts_with("paused")).collect();
    assert!(paused.len() == 1 && paused[0].contains("Beta"), "{all:?}");
}

/// 起こせないなら、依頼と一緒の保存もしない。
#[test]
fn nothing_is_saved_when_no_agent_can_start() {
    let mut h = working(1);
    h.answer_to(started(&h)[0].0, Reply::Ended(Ok(())), true);
    for n in 1..5 {
        h.command(NEW);
        if n == 1 {
            // 落ちた会話は、残さず入れ替わる。もう 1 つ、落ちたものを残す
            work(&mut h, n, false);
            h.answer_to(started(&h)[n].0, Reply::Ended(Ok(())), true);
            hear(&mut h, n, vec![Event::Titled("Broken".into())]);
        } else {
            work(&mut h, n, false);
        }
    }
    h.command(NEW);
    work(&mut h, 5, false);
    h.keys("C-x o").type_text("edited");
    switch(&mut h, "exited");
    h.type_text("go").keys("Enter");
    assert_eq!(label(&h), None, "尋ねる前に断る");
    assert!(h.message().starts_with("4 conversations are running"), "{}", h.message());
    assert_eq!(message(&h), "go");
    assert!(h.editor.buffers().any(|(_, buffer)| buffer.is_modified()), "保存していない");
}

/// 始められないなら、信頼してよいかを尋ねる前に断る。空けば、尋ねる。
#[test]
fn nothing_is_asked_when_no_conversation_can_start() {
    let mut h = trusting();
    h.command(TOGGLE);
    for n in 0..4 {
        if n > 0 {
            h.command(NEW);
        }
        work(&mut h, n, false);
    }
    h.execute("add-folder-to-workspace", &[&testkit::root().join("new").to_string_lossy()]);
    h.command(NEW);
    assert_eq!(label(&h), None);
    assert!(h.message().starts_with("4 conversations are running"), "{}", h.message());
    h.command(CLOSE).keys("y").command(NEW);
    assert!(label(&h).is_some_and(|label| label.starts_with("Let Claude")), "{}", h.message());
}
