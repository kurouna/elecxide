//! 文書に絵を入れてから、行に並べる。

use crate::{Diagrams, Document, Draw, Fetch, Figures, Ink, Sheet, typeset_with_diagrams};

/// 1 つの文書の絵。次に読み直すときに渡せば、変わったものだけを作る。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawings {
    diagrams: Diagrams,
    figures: Figures,
}

/// 絵を作る道具。
pub struct Tools<'a> {
    pub draw: &'a dyn Draw,
    pub fetch: &'a dyn Fetch,
}

/// 文書に、画像と図を入れる。描けなかった所には、理由が入る。
pub fn illustrate(document: &mut Document, ink: &Ink, tools: &Tools<'_>, is_stopped: &dyn Fn() -> bool) {
    Figures::default().placed(document, tools.fetch);
    Diagrams::default().renewed(ink).drawn(document, tools.draw, is_stopped).place(document, tools.draw);
}

/// 文書を行に並べ、`show` に渡す。描いていない図があれば、先にそのままで 1 度見せ、描き終えてから最後の 1 つを渡す。
pub fn typeset_with_drawings(
    mut document: Document,
    known: &Drawings,
    ink: &Ink,
    tools: &Tools<'_>,
    is_stopped: &dyn Fn() -> bool,
    show: &mut dyn FnMut(Sheet, Drawings, bool),
) {
    let figures = known.figures.placed(&mut document, tools.fetch);
    typeset_with_diagrams(
        document,
        &known.diagrams,
        ink,
        tools.draw,
        is_stopped,
        &mut |sheet, diagrams, last| {
            show(sheet, Drawings { diagrams, figures: figures.clone() }, last);
        },
    );
}
