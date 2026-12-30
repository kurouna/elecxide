//! タグと文字の切り方。

use html::{Token, Tokens};

/// 名前と、尋ねた属性。
fn attribute(source: &str, name: &str) -> Option<String> {
    match Tokens::new(source).next() {
        Some(Token::Start(tag)) => tag.get(name),
        other => panic!("{other:?}"),
    }
}

#[test]
fn attributes_are_read_like_a_browser() {
    for (source, value) in [
        ("<img src=a.png>", Some("a.png")),
        ("<img src = 'a b.png' >", Some("a b.png")),
        ("<IMG SRC=\"a>b.png\">", Some("a>b.png")),
        ("<img\nalt=x\nsrc=a.png\n>", Some("a.png")),
        ("<img src>", Some("")),
        ("<img src= >", Some("")),
        ("<img src=a src=b>", Some("a")),
        ("<img alt=\"src=x\">", None),
        ("<img data-src=x>", None),
        ("<img/src=a.png>", Some("a.png")),
        ("<img src=a.png />", Some("a.png")),
        // 引用符の無い値の終わりの `/` は、ブラウザでも値の一部
        ("<img src=a.png/>", Some("a.png/")),
        ("<img title=it's src=a.png>", Some("a.png")),
        ("<img =x src=a>", Some("a")),
        ("<img 漢=字 src=絵.png>", Some("絵.png")),
        ("<img src=\"a&amp;b\">", Some("a&b")),
    ] {
        assert_eq!(attribute(source, "src").as_deref(), value, "{source}");
    }
}

/// 書いている途中の引用符が、残りの本文を飲み込まない。
#[test]
fn a_quote_without_end_is_an_ordinary_character() {
    let mut tokens = Tokens::new("<a href=\"x>b</a> it's");
    assert!(matches!(tokens.next(), Some(Token::Start(tag)) if tag.get("href").as_deref() == Some("\"x")));
    assert_eq!(tokens.next(), Some(Token::Text("b".into())));
}

#[test]
fn a_tag_without_end_is_told_apart() {
    for source in ["<p", "<p a", "<p a=", "<p a='", "</p", "</p a=\"b\""] {
        let source = format!("x{source}");
        let found: Vec<_> = Tokens::new(&source).collect();
        assert_eq!(found, [Token::Text("x".into()), Token::Unfinished(&source[1..])], "{source}");
    }
}
