//! 元: elecxzy `utils/markdown/listContinuation.test.ts`

use proptest::prelude::*;
use transform::{NextItem, next_item};

/// `|` で改行したとき。始める項目の字下げと印か、終わるなら `end`、ふつうの改行なら `plain`。
fn at(marked: &str) -> String {
    let at = marked.find('|').expect("cursor");
    match next_item(&marked.replace('|', ""), at) {
        Some(NextItem::Start(head)) => head,
        Some(NextItem::End) => "end".into(),
        None => "plain".into(),
    }
}

#[test]
fn the_marker_is_carried_over() {
    for (line, next) in [
        ("- a|", "- "),
        ("* a|", "* "),
        ("+ a|", "+ "),
        ("  -   a|", "  -   "),
        ("\t- a|", "\t- "),
        ("- a|b", "- "),
        ("- |a", "- "),
        ("1. a|", "2. "),
        ("9) a|", "10) "),
        ("999999999. a|", "1000000000. "),
        ("- [ ] a|", "- [ ] "),
        ("1. [x] a|", "2. [ ] "),
        ("- [X] a|", "- [ ] "),
        ("- [link](a)|", "- "),
        ("- [x]a|", "- "),
        ("- あ|", "- "),
    ] {
        assert_eq!(at(line), next, "{line}");
    }
}

#[test]
fn an_empty_item_ends_the_list() {
    for line in ["- |", "- |  ", "- [ ] | ", "-  |", "  1. |", "- [ ] |", "- [x]|", "  * [ ]  |"] {
        assert_eq!(at(line), "end", "{line}");
    }
}

#[test]
fn elsewhere_it_is_an_ordinary_line() {
    for line in [
        "|",
        "a|",
        "|- a",
        "-| a",
        "- [|x] a",
        "- [x]| a",
        "-a|",
        "1.a|",
        "1 a|",
        "1234567890. a|",
        "> - a|",
        "---|",
        "- - -|",
        "* * *|",
        "***|",
        "-|",
        "あ. a|",
    ] {
        assert_eq!(at(line), "plain", "{line}");
    }
}

proptest! {
    /// どこで改行しても落ちず、続けた項目は、また続けられる。
    #[test]
    fn a_started_item_can_be_continued(line in r"[ \t]{0,2}([-*+]|[0-9]{1,10}[.)])[ \t]{0,2}(\[[ xX]\][ \t]{0,1})?[aあ*-]{0,3}") {
        for (at, _) in line.char_indices().chain([(line.len(), ' ')]) {
            if let Some(NextItem::Start(head)) = next_item(&line, at) {
                let next = format!("{head}a");
                // 10 桁になった番号は、もう箇条書きではない
                if head.trim_start().find(['.', ')']).is_none_or(|digits| digits < 10) {
                    prop_assert!(matches!(next_item(&next, next.len()), Some(NextItem::Start(_))), "{next:?}");
                }
                prop_assert_eq!(next_item(&head, head.len()), Some(NextItem::End));
            }
        }
    }
}

/// 位置が文字の途中でも落ちない。
#[test]
fn a_position_inside_a_letter_does_no_harm() {
    let line = "- 日本";
    for at in 0..=line.len() + 2 {
        let _ = next_item(line, at);
    }
    let _ = next_item("-　", 3);
}
