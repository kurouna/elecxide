//! HTML のプレビュー。元: elecxzy `components/previews/HtmlPreview.dom.test.ts`

use editor::{Effect, Reply, Task};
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
