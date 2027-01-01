//! マクロの再生は、同じキーを手で打ち直すのと同じ。

use editor::{Chord, Input, Key};
use proptest::prelude::*;
use testkit::Harness;

const START: &str = "fn main() {\n    let 日本 = \"語\"; // x\n}\n\n(a [b] c) e\u{301}👨‍👩‍👧 \tz\n終わり";

/// マクロに記録しても意味の変わらないキー。undo と、マクロそのものは除く。
const MACRO_KEYS: &[&str] = &[
    "a",
    "b",
    "あ",
    "(",
    ")",
    "。",
    "Space",
    "Enter",
    "Tab",
    "Backspace",
    "C-d",
    "C-k",
    "C-w",
    "C-y",
    "M-y",
    "M-d",
    "M-Backspace",
    "C-f",
    "C-b",
    "C-n",
    "C-p",
    "C-a",
    "C-e",
    "M-f",
    "M-b",
    "M-<",
    "M->",
    "C-Space",
    "C-t",
    "M-t",
    "M-u",
    "M-c",
    "M-;",
    "M-^",
    "C-j",
    "C-o",
    "C-x C-t",
    "M-q",
    "C-x Tab",
    "C-x h",
    "C-x C-x",
    "C-u",
    "3",
    "C-x Space",
    "C-x r k",
    "C-x r y",
    "M-z a",
    "M-w",
    "C-q",
    "M-% a Enter b Enter",
    "y",
    "n",
    "!",
    "C-s a",
    "C-s",
    "C-r b",
    "M-x u p c a s e - w o r d Enter",
    "M-g g 2 Enter",
    "C-x r s a",
    "C-x r i a",
    "M-/",
    "C-M-\\",
];

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    /// 記録したマクロを再生した結果は、同じキーを手で打ち直した結果と同じで、1 回の undo で再生の前に戻る。
    #[test]
    fn replaying_a_macro_equals_typing_it_again(
        keys in prop::collection::vec(0..MACRO_KEYS.len(), 1..25),
        at in 0..60usize,
    ) {
        let record = |h: &mut Harness| {
            h.editor.select(None, h.editor.buffer().text().floor(at), &mut h.host);
            h.keys("C-x (");
            for k in &keys {
                h.keys(MACRO_KEYS[*k]);
            }
            h.keys("C-x )");
        };
        let (mut replayed, mut typed) = (Harness::new(START), Harness::new(START));
        record(&mut replayed);
        record(&mut typed);
        prop_assume!(replayed.message() == "Keyboard macro defined");
        prop_assert_eq!(replayed.state(), typed.state());
        let before = replayed.text();
        let name = replayed.editor.buffer().name.clone();
        replayed.keys("C-x e");
        // 失敗したコマンドで再生は止まる (Emacs と同じ)。だから、手で打った途中のどこかと同じならよい
        let mut states = vec![typed.state()];
        for k in &keys {
            typed.keys(MACRO_KEYS[*k]);
            states.push(typed.state());
        }
        let now = replayed.state();
        prop_assert!(states.contains(&now), "{} / {} / {:?}", now, replayed.message(), states.last());
        replayed.keys("C-g C-g");
        // `C-q` が続くキーの頭を食べると、残りが `C-x b` になることがある。undo はバッファごと
        let is_same_buffer = replayed.editor.buffer().name == name;
        if is_same_buffer && replayed.text() != before {
            replayed.keys("C-/");
            prop_assert_eq!(replayed.text(), before);
        }
    }
}

/// 問い、検索、前置引数、`C-q`、`M-x` を含むマクロも、手で打ったのと同じになる。
#[test]
fn macros_with_prompts_searches_and_arguments_replay_exactly() {
    for keys in [
        "M-% a Enter b Enter y n q",
        "M-% a Enter b Enter y . C-a",
        "C-s a C-s Enter x",
        "C-s l e t Enter C-k C-y C-y",
        "C-r n Enter C-u 3 z",
        "C-u 2 C-n C-q Tab C-u C-Space",
        "M-x u p c a s e - w o r d Enter C-f",
        "C-Space M-f C-w C-e C-y M-y",
        "C-x Space C-n C-f C-f C-x r k C-e C-x r y",
        "M-g g 2 Enter C-k C-k M-> C-y",
        "C-Space C-f C-f C-x r s a C-e C-x r i a",
        "C-s 日 Enter あ い Enter",
        "M-z x a",
        "C-x 2 C-x o a C-x 1 b",
    ] {
        let record = |h: &mut Harness| {
            h.host.clipboard = None;
            h.keys("C-x (").keys(keys).keys("C-x )");
            assert_eq!(h.message(), "Keyboard macro defined", "{keys}");
        };
        let start = START.repeat(4);
        let (mut replayed, mut typed) = (Harness::new(&start), Harness::new(&start));
        record(&mut replayed);
        record(&mut typed);
        replayed.keys("C-x e");
        typed.keys(keys);
        assert_eq!(replayed.state(), typed.state(), "{keys}: {}", replayed.message());
        assert_eq!(replayed.editor.is_searching(), typed.editor.is_searching(), "{keys}");
        assert_eq!(replayed.editor.prompt().is_some(), typed.editor.prompt().is_some(), "{keys}");
    }
}

/// 記録したときはキーとして使われた文字も、再生で使われなければ、打った文字として入る。
#[test]
fn a_key_becomes_text_when_nothing_takes_it() {
    // 記録のとき: 置換の途中なので `x` はキーとして使われ、文字は続かない。
    // 再生のとき: 一致が 1 つで置換は終わっているので、`x` は文字として入る。
    let keys = "M-% a Enter b Enter y x q";
    let (mut replayed, mut typed) = (Harness::new("|a a\n.\na\n"), Harness::new("|a a\n.\na\n"));
    for h in [&mut replayed, &mut typed] {
        h.keys("C-x (").keys(keys).keys("C-x ) M-g g 2 Enter");
    }
    replayed.keys("C-x e");
    typed.keys(keys);
    assert_eq!(replayed.state(), typed.state(), "a typed character is dropped");
}

/// 上の逆。記録のときは文字として入ったキーが、再生では 2 度働く。
#[test]
fn one_key_answers_only_once() {
    // 記録のとき: 一致が 1 つで、2 つ目の `y` は文字として入る。
    // 再生のとき: 一致が 3 つあるので、2 つ目の `y` は置換に使われ、文字としては入らない。
    let keys = "M-% a Enter b Enter y y";
    let (mut replayed, mut typed) = (Harness::new("a a a |a"), Harness::new("a a a |a"));
    for h in [&mut replayed, &mut typed] {
        h.keys("C-x (").keys(keys).keys("C-x ) M-<");
    }
    replayed.keys("C-x e");
    typed.keys(keys);
    assert_eq!(replayed.state(), typed.state(), "one key answers twice");
}

/// 変換して届いた文字は、打ったキーではなく、届いたとおりに再生する。
#[test]
fn converted_text_replays_as_it_arrived() {
    let mut h = Harness::new("|");
    h.keys("C-x (");
    for text in ["á", "語"] {
        // デッドキーや IME では、キーと違う文字が届く。使われなかったキーの後に、何も届かないこともある
        let _ = h.send(Input::Key(Chord::plain(Key::Char('a'))));
        let _ = h.send(Input::Text(text.into()));
        let _ = h.send(Input::Key(Chord::plain(Key::Char('b'))));
    }
    h.keys("C-x )").keys("C-x e");
    assert_eq!(h.text(), "á語á語");
}
