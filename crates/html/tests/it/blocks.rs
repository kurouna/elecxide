//! 段落、見出し、並び、引用、コード、画像の組み立て。

use constants::preview::MAX_DEPTH;

use super::{assert_shapes, depth, read, shape};

#[test]
fn a_whole_page_is_read() {
    let page = "<!DOCTYPE html>\n<html lang=\"ja\">\n<head>\n<meta charset=\"utf-8\">\n<title>題</title>\n\
                <style>\n@import url(\"https://example.com/x.css\");\nh1 { color: red; }\n</style>\n\
                <link rel=\"stylesheet\" href=\"local.css\">\n</head>\n<body>\n<h1>Title</h1>\n\
                <p>text</p>\n</body>\n</html>\n";
    assert_eq!(shape(page), "h1(Title) p(text)");
}

#[test]
fn common_blocks_are_read() {
    assert_shapes(&[
        ("<h1>A</h1><p>text</p><hr><h6>B</h6>", "h1(A) p(text) hr h6(B)"),
        ("<ul><li>a</li><li>b</li></ul>", "ul(li(p(a)) li(p(b)))"),
        ("<ul>\n<li><p>a</p></li>\n<li><p>b</p></li>\n</ul>", "ul~(li(p(a)) li(p(b)))"),
        ("<ol start=3><li>a<ul><li>b</li></ul></li><li>c</li></ol>", "ol3(li(p(a) ul(li(p(b)))) li(p(c)))"),
        ("<ol><li>a</ol><ol start=x><li>b</ol>", "ol1(li(p(a))) ol1(li(p(b)))"),
        ("<blockquote>a<blockquote>b</blockquote></blockquote>", "quote(p(a) quote(p(b)))"),
        ("<dl><dt>a</dt><dd>b</dd><dt>c<dd>d<dd>e</dl>", "ul(li(p(a) p(b)) li(p(c) p(d) p(e)))"),
        ("<dl><div><dt>a</dt><dd>b</dd></div></dl>", "ul(li(p(a) p(b)))"),
        ("<ul><li></li><li>b</li></ul>", "ul(li() li(p(b)))"),
        ("<ul></ul><blockquote> </blockquote><p></p><pre></pre>", ""),
        ("", ""),
        (" \n ", ""),
        ("\u{feff}<p>a", "p(a)"),
    ]);
}

#[test]
fn sections_only_divide_paragraphs() {
    for name in ["div", "section", "article", "main", "nav", "header", "footer", "aside", "form", "address"] {
        assert_eq!(shape(&format!("a<{name}>b</{name}>c")), "p(a) p(b) p(c)", "{name}");
    }
    assert_shapes(&[
        ("<details><summary>More</summary>text</details>", "p(More) p(text)"),
        ("<h1><div>a</div></h1><p>b", "h1(a) p(b)"),
        ("<my-card>a <my-icon></my-icon>b</my-card>", "p(a b)"),
    ]);
}

#[test]
fn items_can_have_a_box() {
    assert_shapes(&[
        (
            "<ul><li><input type=checkbox>a<li><input checked type=\"checkbox\"> b</ul>",
            "ul(li([ ]p(a)) li([x]p(b)))",
        ),
        ("<ul><li><p><label><input type=CHECKBOX> a</label></ul>", "ul~(li([ ]p(a)))"),
        ("<ul><li>a <input type=checkbox> b</ul>", "ul(li(p(a ☐ b)))"),
        ("<input type=checkbox checked> a", "p(☑ a)"),
    ]);
}

#[test]
fn code_is_kept_as_written() {
    assert_shapes(&[
        ("<pre>\n  a\n\n\tb &lt; c\n</pre>", "code:(  a\n\n\tb < c)"),
        ("<pre><code class=\"hljs language-rust\">fn a() {}\n</code></pre>", "code:rust(fn a() {})"),
        ("<pre class=lang-js>x</pre>", "code:js(x)"),
        ("<pre class=\"mermaid\">graph LR</pre>", "code:mermaid(graph LR)"),
        ("<pre>a<br>b<b>c</b><span>d</span></pre>", "code:(a\nbcd)"),
        ("<pre><div>a</div><div>b</div></pre>", "code:(a\nb)"),
        ("<pre><ul><li>a<li>b</ul></pre>c", "code:(a\nb) p(c)"),
        ("<xmp><b>a</b> &amp;</xmp>b", "code:(<b>a</b> &amp;) p(b)"),
        ("<pre>a<pre>b</pre>c</pre>d", "code:(a\nb\nc) p(d)"),
        ("<ul><li><pre>x</pre></ul>", "ul(li(code:(x)))"),
        ("a <code>b  c</code>", "p(a b c)"),
    ]);
}

#[test]
fn an_image_of_its_own_is_a_figure() {
    assert_shapes(&[
        ("<p><img src=a.png alt=logo></p>", "img(logo=a.png)"),
        ("<IMG SRC='dir/a.png'>", "img(a.png=dir/a.png)"),
        ("<img src=a.png>\n<img src=b.png>", "img(a.png b.png=a.png,b.png)"),
        ("<a href=x><img src=a.png alt=a></a>", "img(a=a.png)"),
        ("see <img src=a.png alt=a>", "p(see a)"),
        ("<figure><img src=a.png alt=a><figcaption>b</figcaption></figure>", "img(a=a.png) p(b)"),
        ("<picture><source srcset=a.webp><img src=a.png></picture>", "img(a.png=a.png)"),
        ("<h1><img src=a.png alt=logo></h1>", "img(logo=a.png)"),
        ("<h1><img src=a.png alt=logo> Name</h1>", "h1(logo Name)"),
        ("<img alt=a><img src=''><img>", "p(a)"),
        ("<img src=\"data:image/png;base64,AA/BB\">", "img(image=data:image/png;base64,AA/BB)"),
    ]);
}

#[test]
fn every_element_can_be_pointed_at() {
    assert_shapes(&[
        ("<h1 id=a>A</h1><p id=b>B</p>", "h1(A)#a p(B)#b"),
        ("<a name=a></a><h2>A</h2>", "h2(A)#a"),
        ("<p>x</p><a id=a></a><p>y</p>", "p(x) p(y)#a"),
        ("<p>x <span id=a>y</span></p><p>z</p>", "p(x y)#a p(z)"),
        ("<div id=a><ul id=b><li id=c>x</ul></div>", "ul(li(p(x)#c))#a#b"),
        ("<table id=a><tr id=b><th>x<th>y</table>", "table(x|y)#a#b"),
        ("<pre id=a>x</pre><hr id=b>", "code:(x)#a hr#b"),
        ("<ul id=a></ul><p>x</p>", "p(x)#a"),
        ("<p>x</p><div id=bottom></div>", "p(x)#bottom"),
        ("<p id=''>x</p>", "p(x)"),
        ("<a id='' name=a>x</a>", "p(x)#a"),
        ("<a id=a name=b>x</a>", "p(x)#a#b"),
        ("<a id=a name=a>x</a>", "p(x)#a"),
    ]);
}

/// 終わりのタグを省いてよいものと、書き忘れ。
#[test]
fn missing_and_extra_ends_are_forgiven() {
    assert_shapes(&[
        ("<p>a<p>b<div>c", "p(a) p(b) p(c)"),
        ("<ul><li>a<li>b<ul><li>c</ul><li>d</ul>e", "ul(li(p(a)) li(p(b) ul(li(p(c)))) li(p(d))) p(e)"),
        ("<ul><li>a</li><ul><li>b</li></ul><li>c</li></ul>", "ul(li(p(a) ul(li(p(b)))) li(p(c)))"),
        ("</div></p></ul>a</b></table></td>b", "p(ab)"),
        ("<div><p>a</div>b", "p(a) p(b)"),
        ("<blockquote><p>a</blockquote>b", "quote(p(a)) p(b)"),
        ("<ul><li>a</div>b</ul>", "ul(li(p(ab)))"),
        ("<h1>a<h2>b</h2>c", "h1(a) h2(b) p(c)"),
        ("<h1>a</h2>b", "h1(a) p(b)"),
        ("<li>a<li>b", "ul(li(p(a))) ul(li(p(b)))"),
        ("<P>a</P><DIV Hidden>b</DIV>c", "p(a) p(c)"),
        ("a</p>b", "p(a) p(b)"),
        ("<p>a<td>b", "p(a) p(b)"),
        ("<button><p><kbd>a</button>b", "p(a) p(b)"),
        ("<dl><dt>a</dd>b</dl>", "ul(li(p(ab)))"),
        ("a</br>b", "p(a\nb)"),
    ]);
}

/// 中身の無いものに付けた名前が、いくら溜まっても、木は深くならない。
#[test]
fn names_do_not_nest() {
    for part in
        ["<blockquote><div id=a></div></blockquote>", "<table id=a></table>", "<ul id=a></ul>", "<a id=a>"]
    {
        let found = shape(&format!("{}<p>x", part.repeat(20_000)));
        assert!(found.starts_with("p(x)#a"), "{part}");
    }
}

/// 入れ子の深い文書でも、たどる側が溢れない。
#[test]
fn nesting_has_a_limit() {
    let times = 200_000;
    for name in
        ["div", "blockquote", "ul", "ul><li", "table", "table><tr><td", "dl><dt", "pre", "b", "a id=x", "svg"]
    {
        let source = format!("{}<p>x", format!("<{name}>").repeat(times));
        let deepest = depth(&read(&source).blocks);
        assert!(deepest <= MAX_DEPTH + 1, "{name}: {deepest}");
        let found = shape(&source).replace("#x", "");
        assert!(found.len() < 2000, "{name}: {}", found.len());
        assert!(found.contains('x') || name == "svg", "{name}: {found}");
    }
}
