//! 書式のある本文を読み、見せる行に並べる。書式ごとの読み手は、ここだけが選ぶ。

pub mod apart;
pub mod engines;
pub mod figures;

use std::sync::Arc;

use document::{Block, Content, Document, Drawings, Format, Ink, Sheet, Tools, typeset_with_drawings};
use editor::{Language, Reply};
use text::Text;

use crate::process::control::Control;

/// 見せるもの。
pub struct Source<'a> {
    pub text: &'a Text,
    pub format: Format,
    pub ink: &'a Ink,
    /// 前に作った絵。
    pub drawings: &'a Arc<Drawings>,
}

pub fn typeset(source: &Source<'_>, tools: &Tools<'_>, control: &Control, send: impl Fn(Reply, bool)) {
    let mut document = match source.format {
        Format::Markdown => markdown::parse(source.text.to_string()),
        Format::Html => html::parse(source.text.to_string()),
        Format::Text => {
            let sheet = Sheet::plain(source.text.to_string()).into();
            return send(Reply::Typeset { sheet, drawings: source.drawings.clone() }, true);
        }
    };
    color(&mut document, control);
    let is_stopped = || control.is_stopped();
    let mut show = |sheet: Sheet, drawings, is_last| {
        send(Reply::Typeset { sheet: sheet.into(), drawings: Arc::new(drawings) }, is_last);
    };
    typeset_with_drawings(document, source.drawings, source.ink, tools, &is_stopped, &mut show);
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
