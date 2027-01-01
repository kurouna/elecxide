//! 段落、並び、表、コードの組み立て。

use document::{Align, Content};
use proptest::prelude::*;

use super::{read, shape};

#[test]
fn common_blocks_are_read() {
    for (source, expected) in [
        ("# A\n\ntext\n\n---\n", "h1(A) p(text) hr"),
        ("Title\n===\n\nSub\n---\n", "h1(Title) h2(Sub)"),
        ("- a\n- b\n", "ul(li(p(a)) li(p(b)))"),
        ("- a\n\n- b\n", "ul~(li(p(a)) li(p(b)))"),
        ("3. a\n   - b\n4. c\n", "ol3(li(p(a) ul(li(p(b)))) li(p(c)))"),
        ("- [ ] a\n- [x] b\n", "ul(li([ ]p(a)) li([x]p(b)))"),
        ("> a\n>\n> > b\n", "quote(p(a) quote(p(b)))"),
        ("```rust\nfn a() {}\n\n```\n", "code:rust(fn a() {}\n)"),
        ("```\nx\n", "code:(x)"),
        ("    x\n    y\n", "code:(x\ny)"),
        ("- a\n\n  ```js\n  x\n  ```\n", "ul~(li(p(a) code:js(x)))"),
        ("| a | b |\n|---|---|\n| 1 | 2 |\n", "table(a|b/1|2)"),
        ("", ""),
        ("\n\n\n", ""),
        ("-\n- b\n", "ul(li() li(p(b)))"),
        ("---\ntitle: x\n---\n\n# A\n", "code:yaml(title: x) h1(A)"),
        ("---\ntitle: x\n...\n\n# A\n", "code:yaml(title: x) h1(A)"),
        ("> [!WARNING]\n> text\n", "quote(p(Warning) p(text))"),
    ] {
        assert_eq!(shape(source), expected, "{source:?}");
    }
}

#[test]
fn only_the_first_word_names_the_language() {
    for (info, language) in [
        ("mermaid", "mermaid"),
        ("rust,ignore", "rust"),
        ("js title=\"a\"", "js"),
        ("{.x}", ""),
        ("", ""),
        ("x&#13;y", "x"),
    ] {
        let source = format!("```{info}\nx\n```\n");
        assert_eq!(shape(&source), format!("code:{language}(x)"), "{info}");
    }
}

#[test]
fn columns_have_an_alignment() {
    let found = read("|a|b|c|d|\n|---|:--|:-:|--:|\n|1|2|\n");
    let Content::Table { columns, rows } = &found.blocks[0].content else { panic!("{found:?}") };
    assert_eq!(columns, &[Align::Left, Align::Left, Align::Center, Align::Right]);
    assert_eq!(rows.iter().map(|r| r.cells.len()).collect::<Vec<_>>(), [4, 4], "足りない欄は空");
}

#[test]
fn notes_are_gathered_at_the_end() {
    let source = "A[^b] and B[^a].\n\n[^a]: first\n[^b]: second\n\ntail\n";
    assert_eq!(
        shape(source),
        "p(A[1] and B[2].) p(tail) hr ol1(li(p(second))) ol2(li(p(first)))",
        "番号は、指した順"
    );
    let found = read(source);
    let Content::Paragraph(text) = &found.blocks[0].content else { panic!("{found:?}") };
    assert_eq!(text.links, [(1..4, "#footnote-b".to_owned()), (10..13, "#footnote-a".to_owned())]);
    let Content::List { items, .. } = &found.blocks[3].content else { panic!("{found:?}") };
    assert_eq!(items[0].blocks[0].ids, ["footnote-b"]);
    // 指されていない注は、後ろの番号になる
    assert_eq!(
        shape("[^x]: unused\n\na[^b]\n\n[^b]: used\n"),
        "p(a[1]) hr ol1(li(p(used))) ol2(li(p(unused)))"
    );
    let found = read("a[^b]\n\n[^b]: # Head\n");
    let Content::List { items, .. } = &found.blocks[2].content else { panic!("{found:?}") };
    assert_eq!(items[0].blocks[0].ids, ["head", "footnote-b"], "見出しの名前も残る");
}

#[test]
fn html_leaves_its_text_and_images() {
    for (source, expected) in [
        ("<div align=\"center\">\n  <b>Hello</b>\n  world\n</div>\n", "p(Hello world)"),
        ("<p><img src=\"a>b.png\" alt='logo'></p>\n", "img(logo=a>b.png)"),
        ("<img src=a.png>\n", "img(a.png=a.png)"),
        ("<img src=' a.png '> <img src='' alt=b>\n", "p(a.png b)"),
        ("<!-- note -->\n\nx\n", "p(x)"),
        ("<script>\nalert(1)\n</script>\n", ""),
        ("<details>\n<summary>More</summary>\n\ntext\n\n</details>\n", "p(More) p(text)"),
        ("a<br>b <kbd>C</kbd> &lt;\n", "p(a\nb C <)"),
        ("<div =x =\"\n", "p(<div =x =\")"),
        ("<h2 align=\"center\">T</h2>\n\nx\n", "h2(T) p(x)"),
        ("<ul>\n<li>a</li>\n<li>b</li>\n</ul>\n", "ul(li(p(a)) li(p(b)))"),
        (
            "<table>\n<tr><th>a</th><th>b</th></tr>\n<tr><td>1</td><td>2</td></tr>\n</table>\n",
            "table(a|b/1|2)",
        ),
        ("<pre>\na\n  b\n</pre>\n", "code:(a\n  b)"),
        ("<hr>\n", "hr"),
        ("- <h3>a</h3>\n", "ul(li(h3(a)))"),
    ] {
        assert_eq!(shape(source), expected, "{source:?}");
    }
}

#[test]
fn html_can_be_pointed_at() {
    let ids = |source: &str| -> Vec<_> { read(source).blocks.into_iter().map(|b| b.ids).collect() };
    assert_eq!(ids("# A\n\n<h1>A</h1>\n"), [["a"], ["a-1"]], "目次の名前は、書き方によらない");
    assert_eq!(ids("<a id=\"x\"></a>\n\n# A\n"), [["a", "x"]], "次に続くものを指す");
    assert_eq!(ids("# <a name=\"x\"></a>A\n"), [["a", "x"]]);
    assert_eq!(ids("a <span id=\"x\">b</span>\n\nc\n"), [vec!["x"], vec![]]);
    assert_eq!(ids("a\n\n<a id=\"end\"></a>\n"), [["end"]], "続くものが無ければ、最後のもの");
    assert_eq!(ids("| <a id=\"x\"></a>a |\n|---|\n"), [["x"]]);
}

#[test]
fn html_knows_its_lines() {
    let found = read("a\n\n<h2>b</h2>\n<p>c</p>\n\nd\n");
    assert_eq!(found.blocks.iter().map(|b| b.line).collect::<Vec<_>>(), [0, 2, 3, 5]);
}

#[test]
fn an_image_of_its_own_is_a_figure() {
    for (source, expected) in [
        ("![logo](a.png)\n", "img(logo=a.png)"),
        ("![](dir/a.png)\n", "img(a.png=dir/a.png)"),
        ("![a](a.png)\n![b](b.png)\n", "img(a b=a.png,b.png)"),
        ("see ![a](a.png)\n", "p(see a)"),
        ("[![a](a.png)](https://example.com)\n", "img(a=a.png)"),
        ("[![a](a.png) more](https://example.com)\n", "p(a more)"),
        ("![](data:image/png;base64,AAAA/BBBB)\n", "img(image=data:image/png;base64,AAAA/BBBB)"),
    ] {
        assert_eq!(shape(source), expected, "{source:?}");
    }
}

/// 入れ子の深い文書でも、たどる側が溢れない。
#[test]
fn nesting_has_a_limit() {
    let depth = 20_000;
    for source in [">".repeat(depth) + " x", "- ".repeat(2000) + "x", "> - ".repeat(2000) + "x"] {
        let found = shape(&source);
        assert!(found.contains("p(x)") && found.len() < 1000, "{} {}", found.len(), &source[..10]);
    }
}

proptest! {
    /// どんな文字でも読める。
    #[test]
    fn anything_can_be_read(source in "[a-c \n>*_`~|<>!\\[\\]()#=:&^\t漢-]{0,80}") {
        let _ = shape(&source);
        let _ = shape(&format!("<{source}"));
    }
}
