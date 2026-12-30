//! HTML のプレビュー。元: elecxzy `components/previews/HtmlPreview.dom.test.ts`

use editor::{Action, Effect, Input, Reply, Task};
use testkit::{Harness, root};

use super::{drawn, open, resize, window};

fn html(source: &str) -> Harness {
    let mut h = Harness::default();
    resize(&mut h, 60, 30);
    h.write("docs/a.png", "10x5");
    h.write("docs/b.md", "found");
    open(&mut h, "docs/a.html", source);
    h.keys("C-c v");
    h
}

#[test]
fn a_page_is_read_as_a_document() {
    let h = html(
        "<!doctype html><head><title>no</title><style>p { color: red }</style></head>\n\
         <body><h4>Top</h4><p>some <b>bold</b>\ntext<ul><li>one<li>two</ul>\n\
         <table><tr><th>a<th>b<tr><td>1<td>2</table><script>no()</script></body>",
    );
    assert_eq!(h.editor.buffer().name, "*HTML Preview: a.html*");
    assert_eq!(drawn(&h), ["Top", "", "some bold text", "", "• one", "• two", "", "a  b_", "1  2_"]);
}

#[test]
fn pictures_and_links_work_as_in_markdown() {
    let mut h = html("<img src='a.png' alt=pic>\n<p><a href='b.md'>next</a></p>");
    assert_eq!(window(&h).pictures.len(), 1);
    h.keys("Tab Enter");
    assert_eq!(h.text(), "found");
}

/// 改行の無いページも、頭から見せる。
#[test]
fn a_page_on_one_line_is_shown_from_its_top() {
    let h = html(&format!("<h1>Top</h1>{}", "<p>text</p>".repeat(50)));
    assert_eq!(window(&h).rows[0].text, "Top");
}

#[test]
fn names_are_found_in_the_same_page() {
    let long = "<p>text</p>\n".repeat(50);
    for (link, name) in [
        ("#a", "<h2 id=a>Here</h2>"),
        ("#a", "<a name=a></a><h2>Here</h2>"),
        ("#%E6%BC%A2", "<h2 id=漢>Here</h2>"),
        // 1 つのものを、いくつの名前でも指せる
        ("#a", "<div id=a><div id=b><div id=c><div id=d><div id=e><div id=f><h2>Here</h2>"),
        ("#f", "<div id=a><div id=b><div id=c><div id=d><div id=e><div id=f><h2>Here</h2>"),
    ] {
        let mut h = html(&format!("<p>x</p><a href='{link}'>go</a>{long}{name}{long}"));
        h.keys("Tab Enter");
        assert_eq!(window(&h).rows[0].text, "Here", "{name}: {}", h.message());
    }
    let mut h = html("<a href='#none'>go</a>");
    h.keys("Enter");
    assert_eq!(h.message(), "No such anchor: #none");
}

/// 押しただけでプログラムが動いたり、ほかの PC に名乗ったりしない。文字参照で書いても同じ。
#[test]
fn dangerous_links_are_not_opened() {
    for to in [
        "javascript:alert(1)",
        "&#106;avascript:alert(1)",
        " javascript:alert(1)",
        "vbscript:x",
        "data:text/html,x",
        "file://host/share/a.html",
        "//host/share/a.html",
        r"\\host\share\a.html",
        "&#92;&#92;host/a.html",
        "%5C%5Chost/a.html",
    ] {
        let mut h = html(&format!("<a href='{to}'>x</a>"));
        h.keys("Enter");
        assert!(!h.effects.iter().any(|e| matches!(e, Effect::Browse(_))) && h.shares.is_empty(), "{to}");
        assert!(h.message().starts_with("Not opened: "), "{to}: {}", h.message());
    }
}

#[test]
fn a_page_follows_what_is_typed() {
    let mut h = Harness::default();
    resize(&mut h, 130, 20);
    open(&mut h, "a.html", "<ul><li>one</ul>\n<p>two</p>");
    h.keys("C-x 3 C-x o C-c v C-x o");
    let shown = |h: &Harness| {
        let windows = h.frame().windows;
        let other = windows.iter().find(|w| w.id != h.window()).expect("two");
        other.rows.iter().map(|row| row.text.clone()).collect::<Vec<_>>()
    };
    assert_eq!(shown(&h), ["• one", "", "two"]);
    // 書きかけのタグは、残りの本文を消さない
    h.keys("M-<");
    h.type_text("<h1>new</h1");
    assert_eq!(shown(&h)[0], "new");
    h.type_text(">");
    assert_eq!(shown(&h), ["new", "", "• one", "", "two"]);
}

#[test]
fn code_is_copied_as_it_is_shown() {
    let mut h = html("<pre>\n  a &lt; b\n\n<b>c</b>\n</pre>\n<pre>d</pre>");
    h.keys("w");
    assert_eq!(h.host.clipboard.as_deref(), Some("  a < b\n\nc"));
    let _ = h.send(Input::Press { window: Some(h.window()), action: Action::CopyCode(1) });
    assert_eq!(h.host.clipboard.as_deref(), Some("d"));
    h.command("preview-copy-code");
    assert_eq!(h.message(), "Copied");
}

#[test]
fn the_whole_look_is_left_to_the_browser() {
    let asked = |h: &Harness| {
        h.effects.iter().find_map(|e| match e {
            Effect::Start(request, Task::BrowseFile(path)) => Some((*request, path.clone())),
            _ => None,
        })
    };
    for key in ["", "q "] {
        let mut h = html("<p>a</p>");
        if key.is_empty() {
            h.keys("o");
        } else {
            h.keys("q").command("browse-url-of-file");
        }
        let path = root().join("docs/a.html");
        let (request, found) = asked(&h).expect("asked");
        assert_eq!(found, path);
        h.answer_to(request, Reply::Done(Ok(path)), true);
        assert_eq!(h.message(), "Opened in the browser");
    }
    let mut h = html("<p>a</p>");
    h.keys("q").type_text("x").command("browse-url-of-file");
    let (request, path) = asked(&h).expect("asked");
    h.answer_to(request, Reply::Done(Ok(path)), true);
    assert_eq!(h.message(), "Opened the saved file, without the unsaved changes");
}

#[test]
fn only_pages_with_a_file_go_to_the_browser() {
    let mut h = Harness::default();
    h.keys("C-x b n e w Enter");
    h.command("browse-url-of-file");
    assert_eq!(h.message(), "Not an HTML file");
    h.command("preview-html").command("browse-url-of-file");
    assert_eq!(h.message(), "Save this buffer to a file first");
}
