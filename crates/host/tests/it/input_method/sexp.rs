//! 元: elecxzy `electron/main/mozcProtocol{,.property,.monkey}.test.ts`

use host::input_method::sexp::{Framer, Sexp};
use proptest::prelude::*;

/// helper と同じ書き方。改行もタブも、そのまま流れてくる。
fn written(s: &Sexp) -> String {
    match s {
        Sexp::Atom(a) => {
            let a = a.replace('\\', "\\\\").replace('"', "\\\"");
            format!("\"{a}\"")
        }
        Sexp::List(items) => format!("({})", items.iter().map(written).collect::<Vec<_>>().join(" ")),
    }
}

fn lists() -> impl Strategy<Value = Sexp> {
    let atom = "[a()\"\\\\ \\n\\tあ]{0,6}".prop_map(Sexp::Atom);
    let any = atom.prop_recursive(4, 24, 4, |inner| prop::collection::vec(inner, 0..4).prop_map(Sexp::List));
    prop::collection::vec(any, 0..4).prop_map(Sexp::List)
}

#[test]
fn values_are_found_by_their_names() {
    let s =
        Sexp::parse(r#"((emacs-event-id . 7) (output . ((result . "a \"(b)\"") (none))) (words "あ" x))"#);
    let s = s.expect("sexp");
    assert_eq!((s.number("emacs-event-id"), s.number("none")), (Some(7), None));
    assert_eq!(s.get("output").map(|o| o.text("result")), Some("a \"(b)\""));
    assert_eq!(s.list("words").iter().map(Sexp::atom).collect::<Vec<_>>(), ["あ", "x"]);
}

#[test]
fn line_ends_are_read_either_way() {
    for s in ["(\"a\nb\tc\")", r#"("a\nb\tc")"#] {
        assert_eq!(Sexp::parse(s), Some(Sexp::List(vec![Sexp::Atom("a\nb\tc".into())])), "{s:?}");
    }
}

#[test]
fn what_is_cut_short_is_not_read() {
    for broken in ["", "(", "(a", "(a \"b", "(a \"b\\", ")", "  "] {
        assert_eq!(Sexp::parse(broken), None, "{broken:?}");
    }
}

proptest! {
    /// 括弧や引用符や `\` が文字の中にあっても、1 つずつに分かれ、元のとおりに読める。
    #[test]
    fn replies_are_told_apart_and_read_back(replies in prop::collection::vec(lists(), 1..4)) {
        let stream: String = replies.iter().map(|r| written(r) + "\n").collect();
        let (mut framer, mut frame, mut found) = (Framer::default(), Vec::new(), Vec::new());
        for byte in stream.bytes() {
            frame.push(byte);
            if framer.ends_with(byte) {
                let text = String::from_utf8(std::mem::take(&mut frame)).expect("utf-8");
                found.push(Sexp::parse(&text).expect("sexp"));
            }
        }
        prop_assert_eq!(found, replies);
    }

    #[test]
    fn nothing_panics(text in "[()\"\\\\ .a\\nあ]{0,40}") {
        let _ = Sexp::parse(&text);
        let mut framer = Framer::default();
        text.bytes().for_each(|b| _ = framer.ends_with(b));
    }
}
