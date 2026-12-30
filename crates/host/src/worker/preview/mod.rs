//! 書式のある本文を読み、見せる行に並べる。書式ごとの読み手は、ここだけが選ぶ。

pub mod apart;
pub mod engines;
pub mod figures;

use std::sync::Arc;

use document::{
    Block, Content, Document, Drawings, Format, Ink, Sheet, Tools, typeset, typeset_with_drawings,
};
use editor::{Language, Manuscript, Reply};

use crate::process::control::Control;

/// 見せるもの。
pub struct Source<'a> {
    pub manuscript: &'a Manuscript,
    pub ink: &'a Ink,
    /// 前に作った絵。
    pub drawings: &'a Arc<Drawings>,
}

pub fn show(source: &Source<'_>, tools: &Tools<'_>, control: &Control, send: impl Fn(Reply, bool)) {
    let as_is = |sheet: Sheet| {
        send(Reply::Typeset { sheet: sheet.into(), drawings: source.drawings.clone() }, true);
    };
    let mut document = match source.manuscript {
        Manuscript::Text(text, Format::Markdown) => markdown::parse(text.to_string()),
        Manuscript::Text(text, Format::Html) => html::parse(text.to_string()),
        Manuscript::Text(text, Format::Text) => return as_is(Sheet::plain(text.to_string())),
        Manuscript::Talk(talk) => agent::document(talk, &|text| markdown::parse(text.to_owned())),
    };
    color(&mut document, control);
    // 書きかけの図を、届くたびに描かない
    if matches!(source.manuscript, Manuscript::Talk(talk) if talk.is_busy()) {
        return as_is(typeset(&document));
    }
    let is_stopped = || control.is_stopped();
    let mut answer = |sheet: Sheet, drawings, is_last| {
        send(Reply::Typeset { sheet: sheet.into(), drawings: Arc::new(drawings) }, is_last);
    };
    typeset_with_drawings(document, source.drawings, source.ink, tools, &is_stopped, &mut answer);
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
