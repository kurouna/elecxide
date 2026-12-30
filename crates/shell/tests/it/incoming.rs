//! 届いた文字の取り込み。elecxzy は指示の列をそのまま見せるので、元の試験は無い。

use constants::shell::LINE_MAX_BYTES;
use proptest::prelude::*;
use shell::{Added, Incoming};

/// 順に取り込んだ後の本文。
fn shown<'a>(chunks: impl IntoIterator<Item = &'a str>) -> String {
    let (mut incoming, mut text) = (Incoming::default(), String::new());
    for chunk in chunks {
        let Added { back, text: added } = incoming.take(chunk);
        text.truncate(text.len() - back);
        text.push_str(&added);
    }
    text
}

#[test]
fn plain_text_is_only_added() {
    let mut incoming = Incoming::default();
    let added = |text: &str| Added { back: 0, text: text.into() };
    assert_eq!(incoming.take("C:\\>"), added("C:\\>"));
    assert_eq!(incoming.take("one\r\ntwo\tあ\n"), added("one\ntwo\tあ\n"));
    assert_eq!(incoming.take("\r"), added(""));
    assert_eq!(incoming.take("\n"), added("\n"), "CR と LF が分かれて届く");
}

#[test]
fn a_line_that_is_written_again_stays_one_line() {
    let mut incoming = Incoming::default();
    incoming.take("log\n 10%");
    assert_eq!(incoming.take("\r 20%"), Added { back: 3, text: "20%".into() }, "同じ所は変えない");
    assert_eq!(shown(["10%\r100%\n"]), "100%\n");
    assert_eq!(shown(["進み 10\r進み 9\n"]), "進み 90\n", "消さなければ、前の文字が残る");
    assert_eq!(shown(["long line\r\u{1b}[Kok\n"]), "ok\n");
    assert_eq!(shown(["long line\u{1b}[2Kok\n"]), "ok\n");
    assert_eq!(shown(["abc\u{8}\u{8}X\u{8}\u{8}\u{8}\u{8}Y"]), "YXc");
    assert_eq!(shown(["abc\u{1b}[1GX\u{1b}[9G!"]), "Xbc!");
    assert_eq!(shown(["あいう\u{1b}[2Dx\u{1b}[Cy"]), "あxうy");
}

#[test]
fn the_users_line_is_not_written_over() {
    let mut incoming = Incoming::default();
    incoming.take("C:\\>");
    incoming.start_line();
    assert_eq!(incoming.take("\rout\n"), Added { back: 0, text: "out\n".into() });
}

#[test]
fn colours_and_titles_are_dropped() {
    assert_eq!(shown(["\u{1b}[1;31mred\u{1b}[0m \u{1b}(Bx\u{1b}=y"]), "red xy");
    assert_eq!(shown(["\u{1b}]0;title\u{7}a\u{1b}]8;;http://x\u{1b}\\link\u{1b}]8;;\u{1b}\\b"]), "alinkb");
    assert_eq!(shown(["a\u{7}\u{0}\u{7f}\u{c}b"]), "ab");
    assert_eq!(shown(["\u{1b}[12", ";4", "mx"]), "x", "分かれて届いても");
    assert_eq!(shown(["\u{1b}]never ends\nnext\u{1b}[99\nlast"]), "\nnext\nlast", "次の行は飲み込まない");
}

#[test]
fn an_order_that_is_broken_off_does_not_leak() {
    assert_eq!(shown(["a\u{1b}\u{1b}[31mb"]), "ab", "続けて届いた ESC");
    assert_eq!(shown(["a\u{1b}[3\u{1b}[31mb\u{1b}(\u{1b}[0mc"]), "abc", "途中で始まり直す");
    assert_eq!(shown(["a\u{1b}\nb\u{1b}(\nc\u{1b}]t\u{1b}\nd"]), "a\nb\nc\nd");
}

#[test]
fn only_plain_orders_erase() {
    assert_eq!(shown(["abc\r\u{1b}[?2Kd"]), "dbc", "`?` の付いたものは別の指示");
    assert_eq!(shown(["abc\r\u{1b}[1;2Kd"]), "dbc", "頭から今の所まで消す指示には従わない");
    assert_eq!(shown(["abc\r\u{1b}[;2Kd"]), "d");
    assert_eq!(shown(["abc\r\u{1b}[2;5Kd"]), "d");
}

#[test]
fn a_move_can_be_as_far_as_it_likes() {
    for n in [usize::MAX.to_string(), "9".repeat(30)] {
        assert_eq!(shown([&*format!("ab\u{1b}[D\u{1b}[{n}Cc")]), "abc");
        assert_eq!(shown([&*format!("ab\u{1b}[{n}Dc\u{1b}[{n}Gd")]), "cbd");
    }
}

fn piece() -> impl Strategy<Value = String> {
    let orders = [
        "\r",
        "\n",
        "\r\n",
        "\u{8}",
        "\u{1b}[K",
        "\u{1b}[2K",
        "\u{1b}[31m",
        "\u{1b}[2G",
        "\u{1b}[D",
        "\u{1b}]0;t\u{7}",
        "\u{1b}",
        "\u{1b}[",
        "\u{1b}[18446744073709551615C",
        "\u{1b}[?2K",
    ];
    prop_oneof![proptest::sample::select(orders.to_vec()).prop_map(str::to_owned), "[a-zあ-お漢😀 ]{1,6}"]
}

/// 改行の来ない行は、終わりの方だけを覚える。覚えている所は、まだ書き直せる。
#[test]
fn a_line_without_an_end_is_not_remembered_forever() {
    let mut incoming = Incoming::default();
    let mut most = 0;
    for _ in 0..100 {
        incoming.take(&"あ".repeat(LINE_MAX_BYTES / 9));
        // 行をまるごと消させると、覚えている長さが分かる
        most = most.max(incoming.clone().take("\u{1b}[2K").back);
    }
    assert!(most < LINE_MAX_BYTES * 3 / 2, "{most}");
    assert_eq!(incoming.take("\u{8}\u{8}x"), Added { back: 6, text: "xあ".into() });
}

proptest! {
    /// どこで切れて届いても、同じ本文になる。
    #[test]
    fn where_it_is_split_does_not_matter(
        pieces in proptest::collection::vec(piece(), 0..30),
        cuts in proptest::collection::vec(any::<proptest::sample::Index>(), 0..10),
    ) {
        let whole = pieces.concat();
        let mut at: Vec<_> = cuts.iter().map(|c| {
            let at = c.index(whole.len() + 1);
            (0..=at).rev().find(|i| whole.is_char_boundary(*i)).unwrap_or(0)
        }).collect();
        at.sort_unstable();
        let starts = std::iter::once(0).chain(at.iter().copied());
        let ends = at.iter().copied().chain([whole.len()]);
        let parts: Vec<_> = starts.zip(ends).map(|(a, b)| &whole[a..b]).collect();
        let text = shown(parts);
        prop_assert_eq!(&text, &shown([whole.as_str()]));
        prop_assert!(!text.contains(|c: char| c.is_control() && c != '\n'));
        prop_assert_eq!(text.matches('\n').count(), whole.matches('\n').count());
    }
}
