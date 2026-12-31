//! 元: elecxzy `src/utils/pdfDocument.test.ts`、`pdfExportOptions.test.ts`、`printer.test.ts`

mod blocks;
mod inline;
mod page;

use document::{Document, Picture, PictureSource};
use paper::{Body, Layout, Page, Usage, html};

const A4: Layout = Layout { width: 210., height: 297., margin: 15., has_header: false };

fn load(picture: &Picture) -> Option<Vec<u8>> {
    match &picture.source {
        PictureSource::Bytes(bytes) => Some(bytes.to_vec()),
        PictureSource::File(_) => None,
    }
}

fn whole(title: &str, body: Body<'_>, usage: Usage<'_>) -> String {
    html(&Page { title, body, tab_width: 4, usage }, &load)
}

/// `<body>` の中身。
fn inside(page: &str) -> &str {
    let (_, rest) = page.split_once("<body>\n").expect("body");
    rest.strip_suffix("</body>\n</html>\n").expect("the end of the body")
}

fn plain(text: &str) -> String {
    inside(&whole("t", Body::Plain(text), Usage::Pdf(&A4))).to_owned()
}

fn body(document: &Document) -> String {
    inside(&whole("t", Body::Document(document), Usage::Pdf(&A4))).to_owned()
}

fn markdown(source: &str) -> String {
    body(&markdown::parse(source.to_owned()))
}
