//! 編集の履歴。元: elecxzy `hooks/useUndoSidebar*.test.ts`、`components/UndoSidebar*.dom.test.tsx`

use editor::WindowFrame;
use proptest::prelude::*;
use settings::Settings;
use testkit::Harness;

fn panel(h: &Harness) -> WindowFrame {
    h.frame().windows.into_iter().find(|w| w.is_panel).expect("panel")
}

fn lines(h: &Harness) -> Vec<String> {
    panel(h)
        .rows
        .into_iter()
        .map(|r| [r.text.trim(), r.tail.as_ref().map_or("", |(tail, _)| tail)].join(" ").trim().to_owned())
        .collect()
}

fn line(h: &Harness) -> String {
    let w = panel(h);
    w.rows[w.cursor.expect("cursor").row].text.trim().to_owned()
}

/// 打ち、行ごと消し、また打った。
fn edited() -> Harness {
    let mut h = Harness::new("|");
    h.type_text("ab cd").keys("Backspace Backspace").type_text("xy");
    h
}

#[test]
fn edits_are_listed_from_the_newest() {
    let mut h = edited();
    h.keys("C-c u");
    assert_eq!(lines(&h), ["+xy ●", "−cd", "+cd", "+", "+ab", "Original text saved"], "● は今の本文");
    assert_eq!(line(&h), "+xy");
    h.keys("q C-/ C-/ C-c u");
    assert_eq!((line(&h).as_str(), lines(&h).len()), ("+cd", 6), "戻した先も残る");
}

#[test]
fn choosing_goes_there_and_back() {
    let mut h = edited();
    h.keys("C-c u j j j j Enter");
    assert_eq!(h.text(), "ab");
    h.keys("C-c u M-< Enter");
    assert_eq!(h.text(), "ab xy", "先へも進める");
    h.keys("C-c u M-> Enter");
    assert_eq!((h.text().as_str(), h.editor.buffer().is_modified()), ("", false));
    h.keys("M-_");
    assert_eq!(h.text(), "ab", "redo は 1 回ずつ");
    h.command("read-only-mode").keys("C-c u M-< Enter");
    assert_eq!((h.message(), h.text().as_str()), ("Buffer is read-only", "ab"));
}

#[test]
fn saving_and_long_edits_are_shown() {
    let mut h = Harness::new("|");
    h.type_text("a").keys("C-x C-s").type_text("b");
    h.execute("insert-kill", &["9"]);
    h.keys("C-c u");
    assert_eq!(lines(&h), ["+b ●", "+a saved", "Original text"]);
    let mut h = Harness::new(&format!("|{}\n{}", "x".repeat(5), "y".repeat(500)));
    h.keys("C-x h C-w C-c u");
    assert_eq!(lines(&h)[0], format!("−xxxxx⏎{}… ●", "y".repeat(54)));
}

proptest! {
    /// どの時点へ行っても、そこまで 1 回ずつ戻したときと同じ本文になる。
    #[test]
    fn any_moment_can_be_reached(typed in "[a ]{1,12}", hops in prop::collection::vec(0..14usize, 1..6)) {
        let mut h = Harness::new("|");
        h.type_text(&typed);
        let mut texts = vec![h.text()];
        while h.keys("C-/").message() == "Undo!" {
            texts.push(h.text());
        }
        for hop in hops {
            let hop = hop % texts.len();
            h.keys("C-c u M-<");
            (0..hop).for_each(|_| _ = h.keys("j"));
            h.keys("Enter");
            prop_assert_eq!(h.text(), &texts[hop][..]);
        }
    }
}

#[test]
fn a_moment_that_is_gone_is_refused() {
    let mut h = edited();
    for moment in ["99999", "-1", "x", ""] {
        h.execute("undo-go-to", &[moment]);
        assert_eq!(h.text(), "ab xy", "{moment:?}");
        assert!(!h.message().is_empty(), "{moment:?}");
    }
}

/// 上限を大きくしても、並べるのは今のまわりだけ。1 文字打つたびに並べ直す。
#[test]
fn a_long_history_is_listed_around_now() {
    let mut h = Harness::with_settings(Settings { max_undo: 5000, ..Settings::default() });
    h.open("a.txt", "|");
    for n in 0..1500 {
        h.type_text(&n.to_string()).keys("Enter");
    }
    let steps = h.editor.buffer().undo_steps();
    assert!(steps > 2000, "{steps}");
    h.keys("C-c u");
    let count = |h: &Harness| h.editor.buffer().text().line_count();
    assert_eq!((count(&h), lines(&h)[0].ends_with('●')), (1000, true));
    h.keys("q");
    for _ in 0..800 {
        h.keys("C-/");
    }
    h.keys("C-c u");
    let now = panel(&h);
    let tail = now.rows[now.cursor.expect("cursor").row].tail.as_ref().map(|(tail, _)| tail.as_str());
    assert_eq!((count(&h), tail), (1000, Some("●")));
}
