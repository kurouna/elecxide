//! レジスタを、次に起動したときも覚えている。
//!
//! 元: elecxzy `core/Register.test.ts`、`core/LayoutSnapshot.test.ts`

use editor::{Axis, Content, Effect, HostEvent, Input, OpenError, Reply, Store, Task};
use proptest::prelude::*;
use serde_json::{Map, Value, json};
use settings::Settings;
use testkit::{Harness, root};

const LIMIT: usize = constants::editing::KEPT_REGISTER_BYTES;
const ALL: usize = constants::editing::KEPT_REGISTERS_BYTES;

fn full(name: &str) -> String {
    root().join(name).to_string_lossy().into_owned()
}

fn writes(h: &Harness) -> Vec<Value> {
    let kept = h.effects.iter().filter_map(|e| match e {
        Effect::Remember { store: Store::State, key: "registers", value } => Some(value.clone()),
        _ => None,
    });
    kept.collect()
}

fn kept(h: &Harness) -> Value {
    writes(h).pop().unwrap_or(Value::Null)
}

fn leave(h: &mut Harness) {
    let _ = h.send(Input::Host(HostEvent::Activated(false)));
}

/// 同じファイルのある所で、もう一度起動する。
fn again(h: &mut Harness) -> Harness {
    let _ = h.send(Input::Host(HostEvent::CloseRequested));
    assert!(h.has_quit());
    let mut next = Harness::default();
    next.files.clone_from(&h.files);
    start(&mut next, &kept(h));
    next
}

fn start(h: &mut Harness, registers: &Value) {
    h.editor.restore(&Map::from_iter([("registers".to_owned(), registers.clone())]));
    h.settle();
}

fn lines(h: &mut Harness) -> Vec<String> {
    h.command("browse-registers");
    let frame = h.frame();
    let panel = frame.windows.iter().find(|w| w.is_panel).expect("panel");
    let lines = panel.rows.iter().map(|r| r.text.clone()).collect();
    h.command("browse-registers");
    lines
}

/// 見えているペインの、ファイルの名前とカーソルの行。
fn panes(h: &Harness) -> Vec<(String, usize)> {
    let windows = h.editor.windows();
    let view = |id| windows.view(id).expect("view");
    let pane = |id| {
        let (_, buffer) = h.editor.buffers().find(|(b, _)| *b == view(id).buffer).expect("buffer");
        (buffer.name.clone(), buffer.text().line_of(view(id).cursor()))
    };
    windows.ids().into_iter().map(pane).collect()
}

#[test]
fn text_and_rectangles_come_back() {
    let mut h = Harness::new("¦ab|c\ndef");
    h.keys("C-x r s t M-< C-x Space C-n C-f C-x r s r");
    assert_eq!(
        kept(&h),
        json!({ "r": { "text": "a\nd", "rectangle": true }, "t": { "text": "ab" } }),
        "覚えたときに書く。落ちても残る"
    );
    let mut next = again(&mut h);
    next.open("new.txt", "|12\n34");
    next.keys("C-x r i r");
    assert_eq!(next.text(), "a12\nd34", "矩形のまま入る");
    next.keys("M-> C-x r i t");
    assert_eq!(next.text(), "a12\nd34ab");
}

#[test]
fn a_position_opens_its_file() {
    let mut h = Harness::default();
    h.open("a.txt", "one\nt日wo|\nthree");
    h.keys("C-b C-x r Space p");
    assert_eq!(kept(&h), json!({ "p": { "path": full("a.txt"), "line": 1, "column": 5 } }));
    let mut next = again(&mut h);
    assert_eq!(lines(&mut next), ["p  a.txt:2"]);
    next.keys("C-x r j p");
    assert_eq!(next.state(), "one\nt日w|o\nthree");
}

/// 位置は本文の編集に付いて動く。書き残すのも、動いた後の行。
#[test]
fn a_moved_position_is_kept_where_it_is() {
    let mut h = Harness::default();
    h.open("a.txt", "one\n|two");
    h.keys("C-x r Space p M-<").type_text("0\n").keys("C-x C-s");
    let before = writes(&h).len();
    leave(&mut h);
    assert_eq!(kept(&h)["p"]["line"], 2);
    leave(&mut h);
    assert_eq!(writes(&h).len(), before + 1, "動いていなければ書かない");
    assert_eq!(again(&mut h).keys("C-x r j p").state(), "0\none\n|two");
}

/// 閉じたファイルの位置も、開けば戻れる。開き直した後は、また編集に付いて動く。
#[test]
fn a_position_outlives_its_buffer() {
    let mut h = Harness::default();
    h.open("a.txt", "one\n|two");
    h.keys("C-x r Space p C-x k Enter");
    assert_eq!(lines(&mut h), ["p  a.txt:2"]);
    h.keys("C-x C-f").type_text("a.txt").keys("Enter M-<").type_text("0\n").keys("C-x r j p");
    assert_eq!(h.state(), "0\none\n|two");
}

/// 行が無い間に開いても、覚えた所を失わない (別のブランチにいるときなど)。
#[test]
fn a_shorter_file_does_not_spoil_the_place() {
    let mut h = Harness::default();
    h.write("a.txt", "one");
    start(&mut h, &json!({ "p": { "path": full("a.txt"), "line": 7, "column": 1 } }));
    h.keys("C-x r j p");
    assert_eq!(h.state(), "o|ne", "最後の行まで");
    h.keys("C-Space C-e C-x r s t");
    assert_eq!(kept(&h)["p"]["line"], 7);
}

#[test]
fn a_file_that_is_gone_does_not_spoil_the_place() {
    let mut h = Harness::default();
    let place = json!({ "path": full("gone.txt"), "line": 3, "column": 0 });
    start(&mut h, &json!({ "p": place }));
    h.keys("C-x r j p");
    h.keys("C-x k Enter");
    assert_eq!(lines(&mut h), ["p  gone.txt:4"]);
}

/// ファイルの無いバッファは、次に起動したときには無い。
#[test]
fn a_position_without_a_file_lasts_until_the_end() {
    let mut h = Harness::default();
    h.keys("C-x r Space p").type_text("x").keys("C-x h C-x r s t");
    assert_eq!(kept(&h), json!({ "t": { "text": "x" } }));
    assert_eq!(h.keys("C-x r i p").message(), "Register does not contain text");
}

#[test]
fn a_layout_comes_back() {
    let mut h = Harness::default();
    h.open("a.txt", "1\n2\n|3\n4");
    h.keys("C-x 3 M-<");
    h.open("b.txt", "1\n|2");
    h.keys("C-x 2 C-x ^ C-x o C-x b").type_text("a.txt").keys("Enter M-> C-x r w w");
    let before = panes(&h);
    assert_eq!(before.len(), 3, "{before:?}");
    let shape = h.editor.windows().layout().clone();
    let mut next = again(&mut h);
    assert_eq!(lines(&mut next), ["w  Window layout (b.txt, a.txt, a.txt)"]);
    next.keys("C-x r j w");
    assert_eq!(panes(&next), before, "同じファイルでも、ペインごとの所に戻る");
    assert_eq!(next.editor.buffer().name, "a.txt", "選んでいたペイン");
    assert_eq!(*next.editor.windows().layout(), renamed(&next, &shape), "大きさの比も");
    next.keys("C-x 3 C-x o");
    let ids = next.editor.windows().ids();
    let unique: std::collections::BTreeSet<_> = ids.iter().collect();
    assert_eq!((ids.len(), unique.len()), (4, 4), "ペインの番号が重ならない");
}

/// 番号だけを、`h` のペインに合わせる。
fn renamed(h: &Harness, shape: &editor::Layout) -> editor::Layout {
    fn walk(shape: &editor::Layout, ids: &mut impl Iterator<Item = editor::WindowId>) -> editor::Layout {
        let content = match &shape.content {
            Content::Window(_) => Content::Window(ids.next().expect("window")),
            Content::Split(axis, children) => {
                Content::Split(*axis, children.iter().map(|c| walk(c, ids)).collect())
            }
        };
        editor::Layout { weight: shape.weight, content }
    }
    walk(shape, &mut h.editor.windows().ids().into_iter())
}

/// 閉じたファイルは開き直し、ファイルの無いものには `*scratch*` を見せる。
#[test]
fn a_layout_reopens_what_was_closed() {
    let mut h = Harness::default();
    h.open("a.txt", "1\n|2");
    h.keys("C-x 3");
    h.open("b.txt", "|b");
    h.keys("C-x r w w C-x 1 C-x b").type_text("a.txt").keys("Enter M-< C-x k Enter C-x r j w");
    assert_eq!(panes(&h), [("b.txt".into(), 0), ("a.txt".into(), 1)]);

    let mut h = Harness::default();
    h.write("b.txt", "b");
    // ほかのものを見せてあった
    let layout = json!({ "row": [{ "weight": 1 }, { "path": full("b.txt"), "line": 0, "column": 0 }] });
    start(&mut h, &json!({ "w": { "layout": layout, "focus": 0 } }));
    h.keys("C-x r j w");
    assert_eq!(panes(&h), [("*scratch*".into(), 0), ("b.txt".into(), 0)]);
}

/// 覚えた後に本文が変わっても、ペインは同じ所を見ている。
#[test]
fn a_layout_follows_the_text() {
    let mut h = Harness::default();
    h.open("a.txt", "1\n2\n|3");
    h.keys("C-x r w w M-<").type_text("0\n").keys("C-x r j w");
    assert_eq!(h.state(), "0\n1\n2\n|3");
    h.keys("C-x C-s");
    leave(&mut h);
    assert_eq!(kept(&h)["w"]["layout"]["line"], 3);
}

/// 後でまとめて追うと、編集の記録が先に捨てられている。
#[test]
fn a_layout_follows_many_edits() {
    let mut h = Harness::new("1\n2\n|3");
    h.keys("C-x r w w M-<");
    for _ in 0..constants::text::CHANGE_LOG_MAX_ENTRIES {
        h.type_text("0\n");
    }
    h.keys("C-x r j w");
    assert!(h.state().ends_with("1\n2\n|3"));
}

/// 開けなかったファイルがあっても、残りのペインは出し、レジスタも失わない。
#[test]
fn a_layout_survives_a_file_that_cannot_be_read() {
    let mut h = Harness::default();
    h.write("b.txt", "b");
    let pane = |name| json!({ "path": full(name), "line": 0, "column": 0 });
    let saved = json!({ "w": { "layout": { "column": [pane("gone.txt"), pane("b.txt")] }, "focus": 1 } });
    start(&mut h, &saved);
    h.keys("C-x r j w");
    assert_eq!(h.editor.windows().ids().len(), 2);
    assert_eq!(h.editor.buffer().name, "b.txt");
    let Content::Split(axis, _) = &h.editor.windows().layout().content else { panic!("split") };
    assert_eq!(*axis, Axis::Column);
    assert!(lines(&mut h)[0].contains("gone.txt"));
}

/// 読んでいる間に覚え直しても、読む前の空の本文の位置にしない。
#[test]
fn a_layout_taken_while_reading_keeps_the_places() {
    let mut h = Harness::default();
    h.write("a.txt", "1\n2\n3");
    h.write("b.txt", "b");
    let pane = |name, line| json!({ "path": full(name), "line": line, "column": 0 });
    let layout = json!({ "row": [pane("a.txt", 2), pane("b.txt", 0)] });
    start(&mut h, &json!({ "w": { "layout": layout, "focus": 1 } }));
    h.hold = true;
    h.keys("C-x r j w");
    let (b, a): (Vec<_>, Vec<_>) = std::mem::take(&mut h.held)
        .into_iter()
        .partition(|e| matches!(e, Effect::Start(_, Task::Load { path, .. }) if path.ends_with("b.txt")));
    h.held = b;
    h.reply();
    h.keys("C-x r w v");
    assert_eq!(kept(&h)["v"]["layout"]["row"][0]["line"], 2, "{}", kept(&h));
    for effect in a {
        let Effect::Start(request, Task::Load { .. }) = effect else { continue };
        let reply = Reply::Loaded(Err(OpenError::NotFound));
        let _ = h.send(Input::Host(HostEvent::Reply { request, reply, done: true }));
    }
    leave(&mut h);
    assert_eq!(kept(&h)["v"]["layout"]["row"][0]["line"], 2);
}

/// 大きなものまで書くと、ほかのことを覚えるたびに、全部を書き直すことになる。
#[test]
fn a_huge_text_is_not_kept() {
    let mut h = Harness::new("|");
    h.open("big.txt", &format!("|{}", "x".repeat(LIMIT + 1)));
    h.keys("C-x h C-x r s b");
    assert_eq!(h.message(), "Saved to register b (too large to keep after quitting)");
    assert_eq!(kept(&h), json!({}));
    h.keys("M-< C-f C-Space M-> C-x r s s");
    assert_eq!(h.message(), "Saved to register s");
    assert_eq!(kept(&h)["s"]["text"].as_str().map(str::len), Some(LIMIT));
}

/// 1 つずつは小さくても、合わせた量には上限がある。先に覚えたものは、そのまま残る。
#[test]
fn many_large_texts_are_kept_up_to_a_limit() {
    let mut h = Harness::new("|");
    h.open("big.txt", &format!("|{}", "x".repeat(LIMIT)));
    let names: Vec<char> = ('a'..='z').take(ALL / LIMIT).collect();
    for name in &names {
        h.keys(&format!("C-x h C-x r s {name}"));
        assert_eq!(h.message(), format!("Saved to register {name}"));
    }
    h.keys("M-< C-Space C-f C-x r s z");
    assert_eq!(h.message(), "Saved to register z (no room to keep it after quitting)");
    let of = |h: &Harness| kept(h).as_object().expect("object").keys().cloned().collect::<String>();
    assert_eq!(of(&h), names.iter().collect::<String>());
    h.keys("M-> C-x r i z");
    assert_eq!(h.text().len(), LIMIT + 1, "終えるまでは使える");
    // 同じ名前に小さいものを入れ直せば、空く
    h.keys("M-< C-Space C-f C-x r s a M-< C-Space C-f C-x r s z");
    assert_eq!(h.message(), "Saved to register z");
    assert!(of(&h).ends_with('z'));
    // 手で大きくしたファイルも、上限までしか残さない
    let many: Map<_, _> =
        ('a'..='z').map(|c| (c.to_string(), json!({ "text": "x".repeat(LIMIT) }))).collect();
    let mut h = Harness::new("|a");
    start(&mut h, &Value::Object(many));
    h.keys("C-Space C-f C-x r s 1");
    assert_eq!(of(&h), "abcd", "1 は、もう入らない");
}

/// 別の窓が覚えたものを、触っていない窓が古いもので上書きしない。
#[test]
fn nothing_is_written_until_something_changes() {
    let mut h = Harness::default();
    h.write("a.txt", "1\n2");
    let place = json!({ "path": full("a.txt"), "line": 1, "column": 0 });
    start(&mut h, &json!({ "p": place, "t": { "text": "t" }, "w": { "layout": place, "focus": 0 } }));
    h.keys("C-x C-f").type_text("a.txt").keys("Enter C-x r j p C-x r j w");
    leave(&mut h);
    let _ = h.send(Input::Host(HostEvent::CloseRequested));
    assert_eq!(writes(&h), [Value::Null; 0]);
}

/// マクロは何度も繰り返すので、そのたびには書かない。
#[test]
fn a_macro_does_not_write_each_time() {
    let mut h = Harness::new("|abcdef");
    h.keys("C-x ( C-Space C-f C-x r s t C-x )");
    let before = writes(&h).len();
    h.keys("C-u 3 C-x e");
    assert_eq!(writes(&h).len(), before);
    leave(&mut h);
    assert_eq!((writes(&h).len(), &kept(&h)["t"]["text"]), (before + 1, &json!("d")));
}

/// 手で書き換えたものや、違う版が書いたもの。読めるものだけを使う。
#[test]
fn what_cannot_be_read_is_left_out() {
    for broken in [json!(3), json!([1]), Value::Null] {
        let mut h = Harness::default();
        start(&mut h, &broken);
        assert!(lines(&mut h)[0].starts_with("No registers yet"));
    }
    let mut h = Harness::default();
    let place = json!({ "path": full("a.txt"), "line": -1, "column": 0 });
    let gone = json!({ "path": full("gone.txt"), "line": 0, "column": 0 });
    let split = json!({ "layout": { "row": [3, { "row": [] }] }, "focus": 0 });
    start(
        &mut h,
        &json!({
            "ab": { "text": "x" }, "": { "text": "x" }, "1": 1, "2": {}, "3": { "text": 3 }, "4": place,
            "5": split, "6": { "layout": { "row": [{ "path": 3, "weight": "x" }, gone] }, "focus": 9 }, "7": { "text": "a\r\nb" },
            "8": { "path": "", "line": 0, "column": 0 }, "9": { "path": "a.txt", "line": 0, "column": 0 },
            "\n": { "text": "x" }, "\r": { "text": "x" }, "\0": { "text": "x" }, "\u{7f}": { "text": "x" }, "\u{85}": { "text": "x" },
        }),
    );
    let names: Vec<_> = lines(&mut h).iter().map(|l| l.chars().next().expect("name")).collect();
    assert_eq!(names, ['6', '7']);
    h.keys("C-x r j 6");
    assert_eq!(
        (h.editor.buffer().name.as_str(), panes(&h).len()),
        ("*scratch*", 2),
        "選ぶものが無ければ先頭"
    );
    h.keys("C-x r i 7");
    assert_eq!(h.text(), "a\nb");
}

/// ほかのアプリへ移らずに終えても、隠しても、動いた後の位置を残す。
#[test]
fn positions_are_kept_when_leaving_for_good() {
    for (close_to_tray, event) in [(false, HostEvent::CloseRequested), (true, HostEvent::CloseRequested)] {
        let settings = Settings { close_to_tray, ..Settings::default() };
        let mut h = Harness::with_environment(settings, |env| env.has_tray = true);
        h.open("a.txt", "one\n|two");
        h.keys("C-x r Space p M-<").type_text("0\n").keys("C-x C-s");
        let _ = h.send(Input::Host(event));
        assert_eq!(h.has_quit(), !close_to_tray);
        assert_eq!(kept(&h)["p"]["line"], 2);
    }
}

/// 捨てた編集の分だけ、ずれた所へ戻らない。
#[test]
fn discarded_edits_do_not_move_a_place() {
    let edited = || {
        let mut h = Harness::default();
        h.open("a.txt", "one\n|two\nthree\nfour\nfive");
        h.keys("C-x r Space p C-x r w w M-<").type_text("0\n").keys("C-x C-s").type_text("0\n0\n");
        h
    };
    let mut h = edited();
    leave(&mut h);
    let kept = kept(&h);
    assert_eq!((&kept["p"]["line"], &kept["w"]["layout"]["line"]), (&json!(2), &json!(2)), "保存した所まで");

    let mut h = edited();
    h.keys("C-x k Enter y").type_text("es").keys("Enter");
    for jump in ["C-x r j p", "C-x r j w"] {
        h.keys(jump);
        assert_eq!(h.state(), "0\none\n|two\nthree\nfour\nfive", "{jump}");
        h.keys("C-x k Enter");
    }
}

/// 短くなったファイルを開いただけでは、覚えた所を変えない。桁も、分け方も。
#[test]
fn looking_at_a_changed_file_spoils_nothing() {
    for (line, column) in [(1, 5), (7, 1)] {
        let mut h = Harness::default();
        h.write("a.txt", "1\n2");
        let place = json!({ "path": full("a.txt"), "line": line, "column": column });
        start(&mut h, &json!({ "p": place, "w": { "layout": place, "focus": 0 } }));
        h.keys("C-x r j p C-x r j w");
        assert_eq!(h.state(), "1\n2|");
        leave(&mut h);
        assert_eq!(writes(&h), [Value::Null; 0]);
        h.keys("C-Space C-b C-x r s t");
        assert_eq!((&kept(&h)["p"], &kept(&h)["w"]["layout"]["line"]), (&place, &json!(line)));
    }
}

/// 分け方に戻しても、それまで見ていた所を忘れない。
#[test]
fn a_layout_does_not_forget_where_the_others_were() {
    let mut h = Harness::default();
    h.write("b.txt", "b");
    let place = json!({ "path": full("b.txt"), "line": 0, "column": 0 });
    start(&mut h, &json!({ "w": { "layout": place, "focus": 0 }, "s": { "layout": {}, "focus": 0 } }));
    h.type_text("abc").keys("C-x r j s");
    assert_eq!(h.state(), "abc|");
    h.open("c.txt", "1\n|2");
    h.keys("C-x 3");
    h.open("a.txt", "1\n2\n|3");
    h.keys("C-x r j w");
    for (name, state) in [("a.txt", "1\n2\n|3"), ("c.txt", "1\n|2")] {
        h.keys("C-x b").type_text(name).keys("Enter");
        assert_eq!(h.state(), state);
    }
}

#[test]
fn going_back_from_a_layout() {
    let mut h = Harness::default();
    h.write("b.txt", "b");
    let place = json!({ "path": full("b.txt"), "line": 0, "column": 0 });
    start(&mut h, &json!({ "w": { "layout": { "row": [place, place] }, "focus": 0 } }));
    h.open("a.txt", "1\n|2");
    h.keys("C-x r j w C-c ArrowLeft");
    assert_eq!((panes(&h), h.state().as_str()), (vec![("a.txt".into(), 1)], "1\n|2"));
}

/// 開けなかったファイルは、次に起動したとき、開いていたことにならない。
#[test]
fn a_file_out_of_reach_does_not_join_the_session() {
    let mut h = Harness::default();
    h.write("a.txt", "a");
    h.unreadable.insert(root().join("a.txt"));
    h.editor.restore_session(&Map::new());
    let place = json!({ "path": full("a.txt"), "line": 0, "column": 0 });
    start(&mut h, &json!({ "w": { "layout": place, "focus": 0 } }));
    h.keys("C-x r j w C-x r j w");
    assert!(h.message().contains("Cannot open"));
    leave(&mut h);
    let session = h.effects.iter().rev().find_map(|e| match e {
        Effect::Remember { key: "session", value, .. } => Some(value["files"].clone()),
        _ => None,
    });
    assert_eq!(session, Some(json!([])));
}

/// 覚えたときにはまだ無かったファイルも、保存すれば残る。
#[test]
fn a_file_saved_later_is_kept() {
    let mut h = Harness::default();
    h.keys("C-x C-f").type_text("new.txt").keys("Enter").type_text("x").keys("C-x r Space p");
    assert_eq!(kept(&h), json!({}));
    h.keys("C-x C-s");
    leave(&mut h);
    assert_eq!(kept(&h)["p"]["path"], json!(full("new.txt")));
}

/// 閉じたファイルも、サイドバーから使える。打鍵は本文へ行く。
#[test]
fn the_panel_opens_what_is_closed() {
    let place = json!({ "path": full("a.txt"), "line": 1, "column": 0 });
    for register in [place.clone(), json!({ "layout": place, "focus": 0 })] {
        let mut h = Harness::default();
        h.write("a.txt", "1\n2");
        start(&mut h, &json!({ "r": register }));
        h.keys("C-c r Enter").type_text("x");
        assert_eq!(h.state(), "1\nx|2");
    }
}

fn a_layout() -> impl Strategy<Value = Value> {
    let number = prop_oneof![0..4u64, Just(u64::MAX), any::<u64>()];
    let file = prop_oneof!["a.txt", "gone.txt"];
    let pane = (file, number.clone(), number, any::<f64>()).prop_map(|(file, line, column, weight)| {
        json!({ "path": full(&file), "line": line, "column": column, "weight": weight })
    });
    pane.prop_recursive(3, 8, 3, |inside| {
        ("row|column", prop::collection::vec(inside, 2..4), any::<f64>())
            .prop_map(|(axis, children, weight)| json!({ axis: children, "weight": weight }))
    })
}

proptest! {
    /// 何が書いてあっても落ちず、使っても、読んだものを失わない。
    #[test]
    fn any_register_can_be_used(layout in a_layout(), place in a_layout(), text in any::<String>(), focus in any::<i64>()) {
        let mut h = Harness::default();
        h.write("a.txt", "one\n日本\nthree");
        let state = json!({ "p": place, "t": { "text": text }, "w": { "layout": layout, "focus": focus } });
        start(&mut h, &state);
        lines(&mut h);
        h.keys("C-x r j p C-x r j w C-x r i t C-x r j p");
        lines(&mut h);
        h.keys("C-x r w v");
        let once = kept(&h);
        let mut next = Harness::default();
        next.files.clone_from(&h.files);
        start(&mut next, &once);
        next.keys("M-x").type_text("browse-registers").keys("Enter q C-Space C-u 0 C-x r Space z");
        let mut twice = kept(&next);
        twice.as_object_mut().expect("object").remove("z");
        prop_assert_eq!(once, twice);
    }
}

/// 起動したときに、ほかの都合で先に読まれていても、選んでいないペインも覚えた所を見せる。
#[test]
fn every_pane_of_a_layout_shows_its_place() {
    let long: String = (0..500).map(|n| format!("{n}\n")).collect();
    let place = |name, line| json!({ "path": full(name), "line": line, "column": 0 });
    for is_read_before in [false, true] {
        let mut h = Harness::default();
        h.write("a.txt", &long);
        h.write("b.txt", "b");
        let layout = json!({ "row": [place("a.txt", 300), place("b.txt", 0)] });
        start(&mut h, &json!({ "w": { "layout": layout, "focus": 1 } }));
        if is_read_before {
            h.keys("C-x C-f").type_text("a.txt").keys("Enter");
        }
        h.keys("C-x r j w");
        let frame = h.frame();
        let rows: Vec<_> = frame.windows[0].rows.iter().map(|r| r.text.as_str()).collect();
        assert!(rows.contains(&"300"), "{is_read_before}: {rows:?}");
    }
}

/// 読んでいる間に消したペインも、戻せば覚えた所を見ている。
#[test]
fn a_pane_closed_while_reading_comes_back_to_its_place() {
    let mut h = Harness::default();
    h.write("a.txt", &(0..500).map(|n| format!("{n}\n")).collect::<String>());
    h.write("b.txt", "b");
    let pane = |name, line| json!({ "path": full(name), "line": line, "column": 0 });
    let layout = json!({ "row": [pane("a.txt", 300), pane("b.txt", 0)] });
    start(&mut h, &json!({ "w": { "layout": layout, "focus": 1 } }));
    h.hold = true;
    h.keys("C-x r j w");
    let is_b = |e: &Effect| matches!(e, Effect::Start(_, Task::Load { path, .. }) if path.ends_with("b.txt"));
    let (b, a): (Vec<_>, Vec<_>) = std::mem::take(&mut h.held).into_iter().partition(is_b);
    h.held = b;
    h.reply();
    h.keys("C-x 1");
    h.held = a;
    h.reply();
    h.keys("C-c ArrowLeft");
    assert_eq!(panes(&h), [("a.txt".into(), 300), ("b.txt".into(), 0)]);
    assert!(h.frame().windows[0].rows.iter().any(|r| r.text == "300"), "画面にも出る");
}

/// 一覧を出したまま名前を変えても、古い名前を見せない。
#[test]
fn the_panel_shows_the_new_name() {
    let mut h = Harness::default();
    h.open("a.txt", "|a");
    h.keys("C-x r Space p C-c r s C-x o C-x C-w C-a C-k").type_text("b.txt").keys("Enter");
    let frame = h.frame();
    let panel = frame.windows.iter().find(|w| w.is_panel).expect("panel");
    assert_eq!(panel.rows[0].text, "p  b.txt:1");
}

/// カーソルから離れた所を読んでいたペインは、読んでいた所のまま戻る。
#[test]
fn a_scrolled_pane_comes_back_as_it_was() {
    let long: String = (0..500).map(|n| format!("{n}\n")).collect();
    let mut h = Harness::default();
    h.open("a.txt", &format!("|{long}"));
    h.keys("C-x 3 C-x o");
    let window = h.editor.windows().ids()[0];
    let _ = h.send(Input::Scroll { window, rows: 100. });
    let first = |h: &Harness| h.frame().windows[0].rows[0].text.clone();
    let before = first(&h);
    assert_ne!(before, "0");
    h.keys("C-x r w w C-x 1 C-x r j w");
    assert_eq!(first(&h), before);
}

/// 名前に改行のあるファイル (Linux では作れる) があっても、後ろの行は、自分のものを指す。
#[test]
fn a_line_break_in_a_name_does_not_shift_the_panel() {
    let mut h = Harness::new("|");
    let place = json!({ "path": full("a\nb\r"), "line": 0, "column": 0 });
    start(&mut h, &json!({ "p": place, "q": { "text": "x" } }));
    assert_eq!(lines(&mut h), ["p  a b :1", "q  x"]);
    h.command("browse-registers").keys("C-n Enter");
    assert_eq!(h.text(), "x");
}
