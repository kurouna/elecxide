//! 元: elecxzy `components/avy/useAvy.test.ts`、`utils/avyCandidates.test.ts`

use editor::{Bottom, Handled, Input, Preedit};
use testkit::{Harness, SIZES};

/// 見えているラベル。段・段の中の位置・文字。
fn labels(h: &Harness) -> Vec<(usize, usize, String)> {
    let frame = h.frame();
    let tags = frame.windows.iter().flat_map(|w| &w.labels);
    tags.map(|l| (l.row, l.byte, l.text.clone())).collect()
}

fn started(marked: &str, query: &str) -> Harness {
    let mut h = Harness::new(marked);
    h.keys("C-'").type_text(query);
    h.elapse();
    h
}

#[test]
fn one_character_labels_every_occurrence() {
    let mut h = started("banana\nAx|", "a");
    let expected = [(0, 1, "a"), (0, 3, "b"), (0, 5, "c"), (1, 0, "d")];
    assert_eq!(labels(&h), expected.map(|(r, b, s)| (r, b, s.to_owned())));
    assert!(!h.editor.accepts_text(), "変換を通さずに打つ");
    h.keys("c");
    assert_eq!(h.state(), "banan|a\nAx");
    assert_eq!(labels(&h), []);
}

#[test]
fn more_characters_label_word_starts() {
    let h = started("foo xfoo Foo_ 日本 foobar|", "fo");
    let at: Vec<_> = labels(&h).into_iter().map(|(_, byte, _)| byte).collect();
    assert_eq!(at, [0, 9, 21]);
}

/// 選ぶ間に別のバッファが出たペインには、前の本文のラベルを付けない。
#[test]
fn labels_are_not_shown_on_another_text() {
    let mut h = Harness::new("aaaa\naaaa|");
    h.write("other.txt", "bbbb\nbbbb");
    h.hold = true;
    h.execute("find-file", &["other.txt"]).keys("C-'").type_text("a").elapse();
    assert_eq!(labels(&h).len(), 8);
    h.reply();
    assert_eq!((h.frame().windows[0].rows[0].text.as_str(), labels(&h)), ("bbbb", vec![]));
}

#[test]
fn enter_does_not_wait() {
    let mut h = Harness::new("ab ab|");
    h.keys("C-'").type_text("b").keys("Enter b");
    assert_eq!(h.state(), "ab a|b");
}

#[test]
fn nothing_to_label() {
    let mut h = started("ab|", "z");
    assert_eq!((h.message(), h.editor.prompt()), ("Avy: No candidates for 'z'", None));
    h.keys("C-'");
    h.elapse();
    assert!(h.editor.prompt().is_some(), "何も打っていなければ待つ");
    h.keys("Enter");
    assert_eq!(h.state(), "ab|");
}

#[test]
fn many_places_get_longer_labels() {
    let mut h = started(&("a".repeat(30) + "|"), "a");
    let all = labels(&h);
    assert_eq!((all[0].2.as_str(), all[26].2.as_str(), all.len()), ("aa", "ba", 30));
    h.keys("b");
    assert_eq!(labels(&h).iter().map(|l| l.2.as_str()).collect::<String>(), "abcd", "残りだけを見せる");
    h.keys("Backspace");
    assert_eq!(labels(&h).len(), 30);
    h.keys("b z");
    assert_eq!((h.frame().bottom, labels(&h).len()), (Bottom::Echo("Avy: No match (reset)".into()), 30));
    h.keys("b c");
    assert_eq!(h.editor.view().cursor(), 28);
}

#[test]
fn quitting_leaves_the_cursor() {
    for key in ["C-g", "Escape"] {
        let mut h = started("ab ab|", "a");
        h.keys(key);
        assert_eq!((h.state().as_str(), labels(&h).len(), h.editor.accepts_text()), ("ab ab|", 0, true));
    }
}

#[test]
fn other_panes_are_labelled_too() {
    let mut h = Harness::new("ax\nb|");
    h.open("b.txt", "|none a");
    h.keys("C-x 2 C-x b").type_text("test.txt").keys("Enter C-x o C-'").type_text("a");
    h.elapse();
    assert_eq!(labels(&h).len(), 2);
    h.keys("a");
    assert_eq!(h.state(), "|ax\nb");
}

#[test]
fn a_selection_grows_to_the_place() {
    let mut h = Harness::new("ab cd|");
    h.keys("C-a C-Space C-'").type_text("c");
    h.elapse();
    h.keys("a");
    assert_eq!(h.state(), "¦ab |cd");
}

#[test]
fn a_search_hands_over_its_words() {
    let mut h = Harness::new("|xfoo foo foo");
    h.keys("C-s").type_text("fo").keys("C-'");
    assert_eq!(labels(&h).len(), 2);
    h.keys("b");
    assert_eq!(h.state(), "xfoo foo |foo");
    h.keys("C-M-s").type_text("fo").keys("C-'");
    assert_eq!(h.message(), "Avy cannot take a regexp search");
}

#[test]
fn a_pause_does_not_break_a_conversion() {
    let mut h = Harness::new("日本|");
    h.keys("C-'").type_text("日");
    let _ = h.send(Input::Preedit(Preedit { text: "ほん".into(), ..Preedit::default() }));
    h.elapse();
    assert!(h.editor.prompt().is_some());
}

#[test]
fn an_old_pause_is_ignored() {
    let mut h = Harness::new("ab|");
    h.keys("C-'").type_text("a").keys("C-g M-x").type_text("goto");
    h.elapse();
    assert_eq!(h.editor.prompt().expect("prompt").1, "goto");
}

#[test]
fn a_macro_repeats_the_jump() {
    let mut h = Harness::new("ab ab|");
    h.keys("C-x ( C-'").type_text("b");
    h.elapse();
    h.keys("a").type_text("-").keys("C-x ) M-> C-x e");
    assert_eq!(h.text(), "a--b ab");
}

#[test]
fn letters_are_taken_as_keys() {
    let mut h = started("ab ab|", "a");
    assert_eq!(h.send(Input::Text("b".into())), Handled::Yes);
    assert_eq!(h.state(), "ab |ab");
}

/// 薄く見せている続きや、折り返しの切れ目に、惑わされない。
#[test]
fn labels_come_from_the_text() {
    let mut h = Harness::new("|abcdef xy ab");
    h.editor.configure(settings::Settings { completion_preview: true, ..Default::default() });
    h.keys("C-e Backspace Backspace").type_text("abc").keys("C-'").type_text("a").keys("Enter b");
    assert_eq!(h.state(), "abcdef xy |abc");

    let mut h = Harness::new("|abc x abcdef");
    h.editor.configure(settings::Settings { completion_preview: true, ..Default::default() });
    h.keys("C-f C-f C-f Backspace").type_text("c").keys("C-'").type_text("x").keys("Enter");
    assert_eq!(labels(&h), [(0, 4, "a".to_owned())]);
    h.keys("a");
    assert_eq!(h.state(), "abc |x abcdef");
}

/// 折り返さない長い行の、画面の外の文字に、ラベルを使い切らない。
#[test]
fn only_letters_on_the_screen_are_labelled() {
    let settings = settings::Settings { line_wrapping: false, ..settings::Settings::default() };
    let mut h = Harness::with_settings(settings);
    h.open("long.txt", &format!("{}|\nba", "a".repeat(2_000)));
    let width = h.frame().windows[0].body.width as usize;
    h.keys("C-'").type_text("a");
    h.elapse();
    let found = labels(&h);
    let first: Vec<_> = found.iter().filter(|(row, ..)| *row == 0).map(|(_, byte, _)| *byte).collect();
    let scrolled = h.frame().windows[0].rows[0].scroll_x as usize;
    assert!(first.len() > width / 4 && first.len() < width, "{}", first.len());
    assert!(scrolled > 0 && first[0] > scrolled, "{} {scrolled}", first[0]);
    assert_eq!(found.iter().filter(|(row, ..)| *row == 1).count(), 1, "下の行にも付く");
}

/// 右から左へ書く長い行でも、見えている側に付ける。見えているのは、右端に収まるまでの、行の終わりの側。
#[test]
fn letters_from_right_to_left_are_labelled_where_they_are_seen() {
    let settings = settings::Settings { line_wrapping: false, ..settings::Settings::default() };
    let mut h = Harness::with_settings(settings);
    h.open("long.txt", &format!("x|\n{}", "א".repeat(1_000)));
    h.host.is_leftward = true;
    h.keys("C-'").type_text("א");
    h.elapse();
    let found = labels(&h);
    assert!(!found.is_empty() && found.iter().all(|(row, byte, _)| *row == 1 && *byte > 1_500), "{found:?}");
}

/// 左右の向きが混じっていても、収まっている行の字にはすべて付ける。本文の端の字は、行の途中にあることがある。
#[test]
fn letters_of_both_directions_are_labelled() {
    for line in ["abc אבגד", "אבגד abc"] {
        for letter in ["א", "ב", "ד", "a", "c"] {
            let mut h = Harness::new(&format!("x|\n{line}"));
            h.host.is_leftward = true;
            h.keys("C-'").type_text(letter);
            h.elapse();
            let at = line.find(letter).expect("letter");
            assert!(labels(&h).iter().any(|(row, byte, _)| (*row, *byte) == (1, at)), "{line} {letter}");
        }
    }
}

/// 切れた長い行でも、向きの変わり目が途中にあれば、そこまで付ける。
#[test]
fn a_cut_row_of_both_directions_is_labelled_over_its_width() {
    let settings = settings::Settings { line_wrapping: false, ..settings::Settings::default() };
    let mut h = Harness::with_settings(settings);
    h.open("long.txt", "x|");
    let width = h.frame().windows[0].body.width as usize;
    // 画面の左端にあるのは、ヘブライ文字の終わり。始まりは、画面の真ん中にある
    let line = format!("{}{}", "א".repeat(width / 2), "q".repeat(width));
    h.open("b.txt", &format!("x|\n{line}"));
    h.host.is_leftward = true;
    h.keys("C-'").type_text("א");
    h.elapse();
    // 左の端は切れていない
    let found = labels(&h).len();
    assert!(found + width / 16 > width / 2, "{found} {width}");
}

/// 切れた印のほかに何も入らない幅では、どの字も見えていない。印の裏の字に付けない。
#[test]
fn nothing_is_labelled_where_only_the_marks_fit() {
    let settings = settings::Settings { line_wrapping: false, ..settings::Settings::default() };
    let mut h = Harness::with_settings(settings);
    for width in 1..30 {
        h.open(&format!("{width}.txt"), &format!("{}|{}", "a".repeat(300), "a".repeat(300)));
        let _ = h.send(Input::Resize { width: width as f32, height: 24., line_height: 1., sizes: SIZES });
        h.keys("C-'").type_text("a");
        h.elapse();
        let f = h.frame();
        let w = f.windows.iter().find(|w| w.is_active).expect("a pane");
        let (row, mark) = (&w.rows[0], 1.);
        for label in w.labels.iter().filter(|label| label.row == 0) {
            let x = label.byte as f32 - row.scroll_x;
            let room = w.body.width - w.gutter - w.right;
            assert!(x + 1. > mark && x < room, "{width}: {x} {room}");
        }
        h.keys("C-g");
    }
}
