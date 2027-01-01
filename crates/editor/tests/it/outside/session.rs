//! 終えたときの状態に戻す。

use editor::{Axis, Content, Effect, HostEvent, Input, Layout, OpenError, Reply, Store, Task, Weight};
use proptest::prelude::*;
use serde_json::{Map, Value, json};
use settings::Settings;
use testkit::{Harness, root};

fn full(name: &str) -> String {
    root().join(name).to_string_lossy().into_owned()
}

fn kept(h: &Harness) -> Option<Value> {
    h.effects.iter().rev().find_map(|e| match e {
        Effect::Remember { store: Store::State, key: "session", value } => Some(value.clone()),
        _ => None,
    })
}

fn quit(h: &mut Harness) -> Option<Value> {
    let _ = h.send(Input::Host(HostEvent::CloseRequested));
    kept(h)
}

/// 同じファイルのある所で、もう一度起動する。
fn again(h: &Harness, state: &Value) -> Harness {
    let mut next = Harness::default();
    next.files.clone_from(&h.files);
    start(&mut next, state);
    next
}

fn start(h: &mut Harness, state: &Value) {
    let state = Map::from_iter([("session".to_owned(), state.clone())]);
    h.editor.restore_session(&state);
    h.settle();
}

fn tabs(h: &Harness) -> Vec<(String, bool)> {
    h.editor.buffers().filter(|(_, b)| b.path.is_some()).map(|(_, b)| (b.name.clone(), b.is_unread)).collect()
}

fn loads(h: &Harness) -> usize {
    h.held.iter().filter(|e| matches!(e, Effect::Start(_, Task::Load { .. }))).count()
}

#[test]
fn files_and_panes_come_back() {
    let mut h = Harness::default();
    start(&mut h, &Value::Null);
    for name in ["a.txt", "b.txt", "c.txt"] {
        h.open(name, &format!("|{name}"));
    }
    h.keys("C-x 3 C-x b").type_text("a.txt").keys("Enter C-x ^ C-x o");
    let state = quit(&mut h).expect("state");
    let next = again(&h, &state);
    assert_eq!(next.text(), "c.txt", "選んでいたペイン");
    let unread = |name: &str, is_unread| (name.to_owned(), is_unread);
    assert_eq!(tabs(&next), [unread("a.txt", false), unread("b.txt", true), unread("c.txt", false)]);
    assert!(next.editor.windows().layout().same_shape(&two_panes(&next)));
    let shown: Vec<_> = next.frame().windows.iter().map(|w| w.rows[0].text.clone()).collect();
    assert_eq!(shown, ["a.txt", "c.txt"]);
}

fn two_panes(h: &Harness) -> Layout {
    let panes = h.editor.windows().ids().into_iter().map(Layout::window).collect();
    Layout { weight: Weight::default(), content: Content::Split(Axis::Row, panes) }
}

#[test]
fn a_hidden_file_is_read_when_shown() {
    let mut h = Harness::default();
    h.write("a.txt", "one\ntwo\nthree");
    h.write("b.txt", "b");
    let state = json!({ "files": [full("a.txt"), full("b.txt")], "layout": { "file": full("b.txt") } });
    let places = json!([{ "path": full("a.txt"), "line": 1, "column": 2 }]);
    h.editor.restore(places_of(places).as_object().expect("object"));
    start(&mut h, &state);
    h.hold = true;
    h.keys("C-x b").type_text("a.txt").keys("Enter");
    assert!(h.editor.is_opening(), "読み終わるまで打たせない");
    assert_eq!(loads(&h), 1);
    h.reply();
    assert_eq!((h.state().as_str(), h.editor.is_opening()), ("one\ntw|o\nthree", false));
    assert!(!h.editor.buffer().is_modified() && h.editor.buffer().stamp.is_some());
    h.type_text("X").keys("C-x C-s");
    assert_eq!(h.disk("a.txt"), "one\ntwXo\nthree");
}

fn places_of(places: Value) -> Value {
    json!({ "savedPlaces": places })
}

/// 検索の結果などから飛んだときも、行き先を失わない。
#[test]
fn opening_an_unread_file_fills_its_tab() {
    let mut h = Harness::default();
    h.write("a.txt", "a");
    h.write("b.txt", "b");
    start(&mut h, &json!({ "files": [full("a.txt"), full("b.txt")], "layout": { "file": full("a.txt") } }));
    h.keys("C-x C-f").type_text("b.txt").keys("Enter");
    assert_eq!((h.text().as_str(), tabs(&h).len()), ("b", 2));
}

#[test]
fn a_file_that_is_gone_is_dropped() {
    let mut h = Harness::default();
    h.write("a.txt", "a");
    let layout = json!({ "row": [{ "file": full("gone.txt") }, { "file": full("a.txt") }] });
    start(&mut h, &json!({ "files": [full("gone.txt"), full("a.txt")], "layout": layout, "focus": 0 }));
    assert_eq!(tabs(&h), [("a.txt".to_owned(), false)]);
    assert!(h.message().ends_with("gone.txt is no longer on disk"));
    assert!(!h.editor.is_opening());
}

/// つながっていなかっただけのファイルは次も試すが、開けたら、ほかと同じ扱いに戻る。
#[test]
fn a_file_reached_later_is_forgotten_when_closed() {
    let mut h = Harness::default();
    h.write("a.txt", "a");
    h.write("b.txt", "b");
    let layout = json!({ "file": full("a.txt") });
    h.hold = true;
    start(&mut h, &json!({ "files": [full("a.txt"), full("b.txt")], "layout": layout }));
    let away = |effect| match effect {
        Effect::Start(request, Task::Load { .. }) => HostEvent::Reply {
            request,
            reply: Reply::Loaded(Err(OpenError::Other("away".into()))),
            done: true,
        },
        other => panic!("{other:?}"),
    };
    let replies: Vec<_> = std::mem::take(&mut h.held).into_iter().map(away).collect();
    replies.into_iter().for_each(|reply| _ = h.send(Input::Host(reply)));
    h.reply();
    let files = |h: &mut Harness| quit(h).expect("kept")["files"].clone();
    assert_eq!(files(&mut h), json!([full("b.txt"), full("a.txt")]));
    h.keys("C-x C-f").type_text("a.txt").keys("Enter");
    assert_eq!(h.text(), "a");
    h.keys("C-x k Enter");
    assert_eq!(files(&mut h), json!([full("b.txt")]));
}

#[test]
fn waiting_can_be_given_up() {
    let mut h = Harness::default();
    h.write("a.txt", "a");
    h.hold = true;
    start(&mut h, &json!({ "files": [full("a.txt")], "layout": { "file": full("a.txt") } }));
    assert!(h.editor.is_opening());
    h.editor.stop_waiting();
    assert!(!h.editor.is_opening());
    h.reply();
    assert_eq!((tabs(&h).len(), h.text().as_str()), (0, ""));
}

#[test]
fn nothing_is_kept_when_not_wanted() {
    let mut h = Harness::new("|");
    assert_eq!(quit(&mut h), None, "ファイルを指定して始めたなら、前の状態に触らない");
    let mut h = Harness::with_settings(Settings { desktop_save: false, ..Settings::default() });
    h.write("a.txt", "a");
    start(&mut h, &json!({ "files": [full("a.txt")], "layout": { "file": full("a.txt") } }));
    assert_eq!((tabs(&h).len(), quit(&mut h)), (0, None));
}

#[test]
fn it_is_written_only_when_changed() {
    let mut h = Harness::default();
    start(&mut h, &Value::Null);
    h.open("a.txt", "|");
    let leave = |h: &mut Harness| _ = h.send(Input::Host(HostEvent::Activated(false)));
    leave(&mut h);
    assert_eq!(kept(&h).expect("session")["files"], json!([full("a.txt")]));
    h.effects.clear();
    leave(&mut h);
    assert_eq!(kept(&h), None);
}

/// 履歴を再生している間に離れても、次の起動で開くのは元のファイル。
#[test]
fn a_replay_is_not_remembered() {
    let mut h = Harness::default();
    start(&mut h, &Value::Null);
    h.open("a.txt", "|");
    h.type_text("x").command("playback-history");
    let _ = h.send(Input::Host(HostEvent::Activated(false)));
    assert_eq!(kept(&h).expect("session")["layout"]["file"], json!(full("a.txt")));
}

proptest! {
    #[test]
    fn broken_state_is_harmless(json in "[\\[\\]{}\":,0-9a-z.-]{0,60}", weight in any::<f64>(), focus in any::<i64>()) {
        let mut h = Harness::default();
        if let Ok(value) = serde_json::from_str::<Value>(&json) {
            start(&mut h, &value);
        }
        let leaf = json!({ "file": null, "weight": weight });
        start(&mut h, &json!({ "files": [1, "x"], "focus": focus, "layout": { "row": [leaf, { "column": [leaf, leaf] }] } }));
        h.keys("a C-x o b");
        prop_assert_eq!(h.editor.windows().ids().len(), 3);
    }
}

/// 重みが大きすぎても小さすぎても、ペインはつぶれず、境目も動かせる。
#[test]
fn panes_with_odd_weights_can_be_resized() {
    for weight in [f64::from(f32::MAX), 1e30, 1e-45, 1e-30, 1.] {
        let mut h = Harness::default();
        let leaf = json!({ "file": null, "weight": weight });
        let layout = json!({ "row": [leaf, { "column": [leaf, leaf], "weight": weight }] });
        start(&mut h, &json!({ "files": [], "layout": layout }));
        let check = |h: &Harness, what: &str| {
            let sizes: Vec<_> = h.frame().windows.iter().map(|w| w.rect.width * w.rect.height).collect();
            assert!(sizes.iter().all(|s| s.is_finite() && *s > 0.), "{weight} {what}: {sizes:?}");
        };
        check(&h, "opened");
        for _ in 0..2 {
            for border in h.frame().borders {
                let _ = h.send(Input::ResetBorder { border: border.id.clone() });
                check(&h, "reset");
                let _ = h.send(Input::DragBorder { border: border.id, at: 5., is_done: true });
                check(&h, "dragged");
            }
        }
    }
}

#[test]
fn a_file_out_of_reach_is_tried_again_next_time() {
    let mut h = Harness::default();
    start(&mut h, &Value::Null);
    h.open("a.txt", "|a");
    let state = quit(&mut h).expect("state");
    let mut next = Harness::default();
    next.files.clone_from(&h.files);
    next.unreadable.insert(root().join("a.txt"));
    start(&mut next, &state);
    assert_eq!(tabs(&next), []);
    next.open("b.txt", "|b");
    let state = quit(&mut next).expect("state");
    assert_eq!(tabs(&again(&next, &state)), [("b.txt".to_owned(), false), ("a.txt".to_owned(), true)]);
}

/// つながった後にレジスタから開けたものは、ほかと同じ扱いに戻る。閉じれば、次には出ない。
#[test]
fn a_file_reached_through_a_register_is_forgotten_when_closed() {
    let mut h = Harness::default();
    h.write("a.txt", "a");
    h.unreadable.insert(root().join("a.txt"));
    let place = json!({ "path": full("a.txt"), "line": 0, "column": 0 });
    let registers = json!({ "registers": { "w": { "layout": place, "focus": 0 } } });
    h.editor.restore(registers.as_object().expect("object"));
    start(&mut h, &json!({ "files": [full("a.txt")], "layout": { "file": full("a.txt") } }));
    h.unreadable.clear();
    h.keys("C-x r j w");
    assert_eq!(h.text(), "a");
    h.keys("C-x k Enter");
    assert_eq!(quit(&mut h).expect("kept")["files"], json!([]));
}

fn in_background(has_tray: bool) -> Harness {
    let settings = Settings { close_to_tray: true, ..Settings::default() };
    Harness::with_environment(settings, |env| env.has_tray = has_tray)
}

/// 閉じても裏で動き続けるとき。書いていないものも残るので、尋ねない。
#[test]
fn closing_can_hide_the_window() {
    let hides = |h: &Harness| h.effects.iter().any(|e| matches!(e, Effect::Hide));
    let run = |has_tray, event| {
        let mut h = in_background(has_tray);
        h.open("a.txt", "|");
        h.type_text("x");
        let _ = h.send(Input::Host(event));
        (hides(&h), h.editor.prompt().is_some())
    };
    assert_eq!(run(true, HostEvent::CloseRequested), (true, false));
    assert_eq!(run(false, HostEvent::CloseRequested), (false, true), "隠すと、出す方法が無い");
    assert_eq!(run(true, HostEvent::QuitRequested), (false, true));

    let mut h = in_background(true);
    h.keys("C-x C-c");
    assert!(hides(&h) && !h.has_quit());
    h.command("save-buffers-kill-emacs");
    assert!(h.has_quit());
}
