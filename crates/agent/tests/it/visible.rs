use agent::visible;

#[test]
fn ordinary_text_is_left_alone() {
    for text in [
        "ls -la\t日本語\n한국어",
        "⚠\u{fe0f} ❤\u{fe0f} 1\u{fe0f}\u{20e3} ☎\u{fe0e}",
        "👨\u{200d}👩\u{200d}👧 👍🏽 🏳\u{fe0f}\u{200d}🌈",
        "",
    ] {
        assert_eq!(visible(text), text);
    }
    assert_eq!(visible("a\r\nb"), "a\nb");
}

/// 絵文字の見た目を選ぶためでなければ、同じ文字でも番号で見せる。名前や言葉に紛れ込ませると、見えない違いになる。
#[test]
fn what_cannot_be_seen_is_shown_as_a_number() {
    for (text, shown) in [
        ("rm a\u{fe0f}", "rm a<U+FE0F>"),
        ("日本\u{fe0f}", "日本<U+FE0F>"),
        ("1\u{fe0f}", "1<U+FE0F>"),
        ("\u{fe0f}", "<U+FE0F>"),
        ("⚠\u{fe0f}\u{fe0f}", "⚠\u{fe0f}<U+FE0F>"),
        ("⚠\u{fe01}", "⚠<U+FE01>"),
        ("👍\u{e0101}\u{e0102}", "👍<U+E0101><U+E0102>"),
        ("👍\u{200d}rm", "👍<U+200D>rm"),
        ("a\u{200d}👍", "a<U+200D>👍"),
        ("\u{115f}\u{1160}\u{3164}\u{ffa0}", "<U+115F><U+1160><U+3164><U+FFA0>"),
        ("\u{34f}\u{17b4}\u{180b}\u{2800}\u{1d173}", "<U+034F><U+17B4><U+180B><U+2800><U+1D173>"),
        ("a\u{202e}b\u{2066}\u{feff}\u{ad}", "a<U+202E>b<U+2066><U+FEFF><U+00AD>"),
    ] {
        assert_eq!(visible(text), shown, "{}", text.escape_unicode());
    }
}

/// 止まったわけは、相手の書いたもの。会話に並べるときも、見えない文字を見せる。
#[test]
fn what_went_wrong_is_shown_as_it_is() {
    use agent::{Event, Rest, State, Talk};
    let mut talk = Talk::default();
    talk.state = State::Idle;
    talk.asked("go".into());
    talk.take(Event::Rested(Rest::CutShort("bad\u{202e}txt".into())));
    talk.note("note\u{200b}d");
    let text = crate::sheet(&talk).text;
    assert!(text.contains("bad<U+202E>txt") && text.contains("note<U+200B>d"), "{text}");
}
