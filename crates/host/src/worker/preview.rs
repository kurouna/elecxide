//! 書式のある本文を読み、見せる行に並べる。書式ごとの読み手は、ここだけが選ぶ。

use document::{Block, Content, Document, Format, Sheet, typeset as set};
use editor::Language;
use text::Text;

use crate::process::control::Control;

pub fn typeset(text: &Text, format: Format, control: &Control) -> Sheet {
    let mut document = match format {
        Format::Markdown => markdown::parse(text.to_string()),
        Format::Text => return Sheet::plain(text.to_string()),
    };
    color(&mut document, control);
    set(&document)
}

/// コードに色を付ける。文法の無い言葉は、そのまま出す。
fn color(document: &mut Document, control: &Control) {
    document.each_block(&mut |block: &mut Block| {
        let Content::Code { language, text, spans } = &mut block.content else { return };
        let grammar = Language::of_tag(language).and_then(|l| syntax::Document::new(l.name));
        let Some(mut grammar) = grammar.filter(|_| !control.is_stopped()) else { return };
        if grammar.update(text.as_str().into(), None, &|| control.is_stopped()) {
            *spans = grammar.faces(0..text.len());
        }
    });
}
