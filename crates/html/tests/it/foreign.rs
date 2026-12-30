//! 図 (svg) と数式 (math) の中と外。

use style::Face;

use super::{assert_shapes, paragraph};

/// 数式の中の要素は、名前が同じでも HTML のものではない。`/>` で閉じても、開いたままにならない。
#[test]
fn elements_of_a_formula_leave_nothing_open() {
    for name in ["kbd", "td", "tr", "h1x", "a", "button", "q", "rt", "blockquotex", "caption"] {
        let found = paragraph(&format!("<math><{name}/>x</math>y"));
        assert_eq!((found.text.as_str(), found.spans.len()), ("xy", 0), "{name}");
        let found = paragraph(&format!("<math><{name}>x</{name}></math>y"));
        assert_eq!((found.text.as_str(), found.spans.len()), ("xy", 0), "{name}");
    }
    assert_shapes(&[
        ("<table><math><tr><td/><td>a</table><p>b", "p(a) p(b)"),
        ("<ul><li><math><li/>x</math></ul>y", "ul(li() li(p(x))) p(y)"),
    ]);
}

/// 数式の外と、数式の中に埋めた HTML では、また HTML の要素になる。
#[test]
fn elements_beside_a_formula_are_of_html() {
    for source in [
        "<math/><kbd>a</kbd>",
        "<math></math><kbd>a</kbd>",
        "<math><mi><kbd>a</kbd></mi></math>",
        "<math><mtext/><mtext><kbd>a</kbd></mtext></math>",
    ] {
        assert_eq!(paragraph(source).spans, [(0..1, Face::Code)], "{source}");
    }
}

#[test]
fn a_drawing_inside_a_drawing_closes_only_itself() {
    assert_shapes(&[
        ("<svg><svg></svg><text>x</text></svg>a", "p(a)"),
        ("<svg><svg></svg><p>a</p></svg>", "p(a)"),
        ("<svg><g><svg><svg/></svg></g><text>x</text></svg>a", "p(a)"),
        ("<math><mtext><svg><text>x</text></svg>a</mtext></math>b", "p(ab)"),
        ("<svg><foreignObject><math><mi>x</mi></math></foreignObject><text>y</text></svg>a", "p(a)"),
    ]);
}

/// 図の中に埋めた HTML が終われば、また図の中に戻る。
#[test]
fn html_inside_a_drawing_has_an_end() {
    assert_shapes(&[
        ("<svg><foreignObject><p>x</p></foreignObject><p>a", "p(a)"),
        ("<svg><foreignObject>x</foreignObject><style/><text>y</text></svg>a", "p(a)"),
        ("<svg><title><b>x</b></title><text>y</text></svg>a", "p(a)"),
        ("<svg><desc><p>x</desc><text>y</text></svg>a", "p(a)"),
        // 中の閉じ忘れで、後ろの本文まで隠さない
        ("<svg><foreignObject><div><p>x</svg>a", "p(a)"),
        ("<svg><foreignObject><table><tr><td>x</svg>a", "p(a)"),
    ]);
}

/// 囲む要素が終われば、中の図も数式も終わる。
#[test]
fn a_drawing_ends_with_what_holds_it() {
    assert_shapes(&[
        ("<div><svg></div><title>x</title>a", "p(a)"),
        ("<div><svg><g></div><style>p > a { }</style>a", "p(a)"),
        ("<p><svg></p>a", "p(a)"),
        ("<span><svg></span>a", "p(a)"),
        ("<table><tr><th><svg><g></th><th>b</table>a", "table(|b) p(a)"),
        ("<svg><font color=red>a", "p(a)"),
        ("<svg><var>a", "p(a)"),
        ("<svg><font>x</font></svg>a", "p(a)"),
    ]);
}

#[test]
fn a_formula_can_hold_characters_as_written() {
    assert_shapes(&[
        ("<math><![CDATA[a > b &amp; <c>]]></math>d", "p(a > b &amp; <c>d)"),
        ("<svg><![CDATA[ <p>x > y ]]></svg>a", "p(a)"),
        ("<svg><foreignObject><![CDATA[ x > y ]]></foreignObject></svg>a", "p(a)"),
        ("<math><![CDATA[a", "p(a)"),
        // HTML では、`>` までの注釈
        ("a<![CDATA[x > b]]>c", "p(a b]]>c)"),
    ]);
}

/// 数式に添えた、組む前の書き方は見せない。
#[test]
fn the_source_of_a_formula_is_hidden() {
    assert_shapes(&[
        (
            "<math><semantics><mi>x</mi><annotation encoding=\"application/x-tex\">\\x</annotation>\
             </semantics></math>",
            "p(x)",
        ),
        (
            "<math><mi>x</mi><annotation-xml encoding=\"application/xhtml+xml\"><p>y</p></annotation-xml>\
             </math>",
            "p(x)",
        ),
    ]);
}
