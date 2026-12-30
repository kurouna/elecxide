//! どう編集しても、undo と redo で本文が行き来できる。

use editor::{Edits, HostEvent, Input, Request};
use proptest::prelude::*;
use testkit::Harness;

/// 同じバッファにとどまり、本文を変えるか、カーソルを動かすキー。
const EDIT_KEYS: &[&str] = &[
    "a",
    "b",
    "あ",
    "(",
    ")",
    "「",
    "。",
    "Space",
    "Enter",
    "Tab",
    "Backspace",
    "Delete",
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
    "M-l",
    "M-c",
    "M-;",
    "M-^",
    "C-j",
    "C-o",
    "C-/",
    "M-_",
    "C-x C-t",
    "C-x C-o",
    "M-q",
    "C-x Tab",
    "C-M-\\",
    "C-x h",
    "C-x C-x",
    "C-u",
    "3",
    "-",
    "C-x Space",
    "C-x r k",
    "C-x r y",
    "C-x r t x Enter",
    "C-x (",
    "C-x )",
    "C-x e",
    "C-g",
    "M-z a",
    "M-w",
    "Insert",
    // 続きを残すと、次の `C-x C-x` と `C-s` から `C-x C-s` ができて、途中で保存する
    "C-q C-x",
    "M-% a Enter b Enter",
    "y",
    "n",
    "!",
    "q",
    "C-s a",
    "C-r a",
    "M-k",
    "C-x r s a",
    "C-x r i a",
    "M-/",
    "C-x * e",
];

const START: &str = "fn main() {\n    let 日本 = \"語\"; // x\n}\n\n(a [b] c) e\u{301}👨‍👩‍👧 \tz\n終わり";

fn outside_edit(h: &mut Harness, seed: usize) {
    let text = h.editor.buffer().text();
    let at = |n: usize| text.floor(text.len() * (seed % n) / n);
    let (from, to) = (at(3).min(at(7)), at(3).max(at(7)));
    let edits = Edits {
        request: Request(0),
        buffer: h.editor.view().buffer,
        seq: h.editor.buffer().log().seq(),
        edits: vec![(from..to, "外\r\n".to_owned())],
    };
    let _ = h.send(Input::Host(HostEvent::Edits(edits)));
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

    /// どう編集しても、undo し切れば元の本文に戻り、redo し切れば最後の本文に戻る。
    #[test]
    fn undo_all_restores_the_text_and_redo_all_brings_it_back(
        keys in prop::collection::vec(0..EDIT_KEYS.len() + 4, 0..80),
    ) {
        let mut h = Harness::new(START);
        let id = h.editor.view().buffer;
        for k in keys {
            match EDIT_KEYS.get(k) {
                Some(key) => _ = h.keys(key),
                None => outside_edit(&mut h, k),
            }
            let (text, view) = (h.editor.buffer().text(), h.editor.view());
            prop_assert_eq!(text.floor(view.cursor()), view.cursor());
            prop_assert!(view.cursor() <= text.len());
            prop_assert!(!h.text().contains('\r'));
        }
        h.keys("C-g C-g C-g");
        prop_assert_eq!(h.editor.view().buffer, id);
        prop_assert_eq!(h.editor.buffer().text().structure_errors(), Vec::<String>::new());
        // 途中で undo していれば、redo し切った本文は最後の本文より先になる。だから、往復で比べる
        let all = |h: &mut Harness, key: &str, said: &str| {
            let mut steps = 0;
            while h.keys(key).message() == said && steps < 10_000 {
                steps += 1;
            }
            steps
        };
        let undone = all(&mut h, "C-/", "Undo!");
        prop_assert_eq!(h.text(), START.to_owned());
        prop_assert!(!h.editor.buffer().is_modified());
        let redone = all(&mut h, "M-_", "Redo!");
        prop_assert!(redone >= undone);
        let ahead = h.text();
        prop_assert_eq!(all(&mut h, "C-/", "Undo!"), redone);
        prop_assert_eq!(h.text(), START.to_owned());
        prop_assert_eq!(all(&mut h, "M-_", "Redo!"), redone);
        prop_assert_eq!(h.text(), ahead);
    }
}
