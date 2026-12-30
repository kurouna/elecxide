//! 図の言葉で書いたコードを、描いた絵に差し替える。どの道具で描くかは知らない。

use std::collections::BTreeMap;
use std::sync::Arc;

use constants::preview::MAX_NOTICE;
use style::Color;

use crate::{Block, Content, Document, Picture, Sheet, typeset};

/// 図の見た目に関わるもの。
#[derive(Clone, Debug, PartialEq)]
pub struct Ink {
    pub background: Color,
    pub foreground: Color,
    pub is_dark: bool,
    pub font: String,
    /// 論理 px。
    pub size: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// 書いた人の誤り。直すまで同じ結果になる。
    Source(String),
    /// 描く道具の側の失敗。次に見せるときに、もう 1 度試す。
    Engine(String),
}

/// 図を描く道具。
pub trait Draw {
    /// この言葉を描けるか。小文字で渡す。
    fn knows(&self, language: &str) -> bool;
    fn draw(&self, language: &str, source: &str, ink: &Ink) -> Result<Picture, Fault>;
}

/// 言葉と、書かれたもの。
type Key = (String, String);

/// 1 つの文書の、描き終えた図。次に読み直すときに渡せば、変わった図だけを描く。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diagrams {
    ink: Option<Ink>,
    done: BTreeMap<Key, Result<Arc<Picture>, Fault>>,
    /// 文書の中の順に、最後に描けた絵。書きかけで描けない間も、これを見せておく。
    last: Vec<Option<Arc<Picture>>>,
}

impl Diagrams {
    /// 描き終えたものだけを使える形にする。見た目が変わっていれば、どれも描き直す。
    pub fn renewed(&self, ink: &Ink) -> Self {
        let done = if self.ink.as_ref() == Some(ink) { self.done.clone() } else { BTreeMap::new() };
        let lasts = |(_, drawn): &(Key, Result<_, _>)| !matches!(drawn, Err(Fault::Engine(_)));
        let done = done.into_iter().filter(lasts).collect();
        Self { ink: Some(ink.clone()), done, last: self.last.clone() }
    }

    /// 前の絵。図の数が変わっていれば、どれが前のものかは分からない。
    fn last(&self, n: usize, count: usize) -> Option<Arc<Picture>> {
        self.last.get(n).filter(|_| self.last.len() == count)?.clone()
    }

    /// まだ描いていない図があるか。
    pub fn is_missing_any(&self, document: &mut Document, engine: &dyn Draw) -> bool {
        keys(document, engine).iter().any(|key| !self.done.contains_key(key))
    }

    /// 足りない図を、止められるまで描く。文書に無くなったものは忘れる。
    pub fn drawn(&self, document: &mut Document, engine: &dyn Draw, is_stopped: &dyn Fn() -> bool) -> Self {
        let Some(ink) = &self.ink else { return self.clone() };
        let keys = keys(document, engine);
        let mut done = BTreeMap::new();
        for key in &keys {
            if done.contains_key(key) {
                continue;
            }
            let draw = || {
                let drawn = (!is_stopped()).then(|| engine.draw(&key.0, &key.1, ink).map(Arc::new))?;
                // 止められたから描けなかっただけのものは、描いていないのと同じ
                Some(drawn).filter(|drawn| drawn.is_ok() || !is_stopped())
            };
            // 止められても、描き終えてあったものは残す
            if let Some(drawn) = self.done.get(key).cloned().or_else(draw) {
                done.insert(key.clone(), drawn);
            }
        }
        let shown = |(n, key)| match done.get(key) {
            Some(Ok(picture)) => Some(picture.clone()),
            _ => self.last(n, keys.len()),
        };
        let last = keys.iter().enumerate().map(shown).collect();
        Self { ink: self.ink.clone(), done, last }
    }

    /// 図のコードを絵に差し替える。描けなかったものは理由を添え、前の絵か、コードのままで見せる。
    pub fn place(&self, document: &mut Document, engine: &dyn Draw) {
        let count = keys(document, engine).len();
        let mut n = 0;
        document.each_block(&mut |block| {
            let Some(key) = key(block, engine) else { return };
            let last = self.last(n, count).map(Content::Picture);
            n += 1;
            let reason = match self.done.get(&key) {
                Some(Ok(picture)) => return block.content = Content::Picture(picture.clone()),
                Some(Err(Fault::Source(reason) | Fault::Engine(reason))) => Some(reason),
                None => None,
            };
            let shown = last.unwrap_or_else(|| block.content.clone());
            block.content = match reason {
                None => shown,
                Some(reason) => {
                    let reason = reason.trim().chars().take(MAX_NOTICE).collect();
                    let parts = [Content::Notice(reason), shown];
                    Content::Group(parts.map(|content| Block::new(block.line, content)).into())
                }
            };
        });
    }
}

fn keys(document: &mut Document, engine: &dyn Draw) -> Vec<Key> {
    let mut keys = Vec::new();
    document.each_block(&mut |block| keys.extend(key(block, engine)));
    keys
}

/// 描ける図なら、その言葉と中身。空のものは、書き始めたばかりのコードとして見せる。
fn key(block: &Block, engine: &dyn Draw) -> Option<Key> {
    let Content::Code { language, text, .. } = &block.content else { return None };
    let language = language.to_lowercase();
    (engine.knows(&language) && !text.trim().is_empty()).then(|| (language, text.clone()))
}

/// 文書を行に並べ、`show` に渡す。描いていない図があれば、先にそのままで 1 度見せ、描き終えてから最後の 1 つを渡す。
pub fn typeset_with_diagrams(
    document: Document,
    known: &Diagrams,
    ink: &Ink,
    engine: &dyn Draw,
    is_stopped: &dyn Fn() -> bool,
    show: &mut dyn FnMut(Sheet, Diagrams, bool),
) {
    let mut document = document;
    let known = known.renewed(ink);
    if known.is_missing_any(&mut document, engine) {
        let mut first = document.clone();
        known.place(&mut first, engine);
        show(typeset(&first), known.clone(), false);
    }
    let drawn = known.drawn(&mut document, engine, is_stopped);
    drawn.place(&mut document, engine);
    show(typeset(&document), drawn, true);
}
