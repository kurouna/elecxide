//! 文書の外に置かれた画像を、絵に差し替える。どこからどう読むかは知らない。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use crate::{Block, Content, Document, Picture};

/// 画像を取って来る道具。
pub trait Fetch {
    /// `known` は、前に同じ書き方で取って来たもの。変わっていなければ、それを返す。
    fn fetch(&self, source: &str, known: Option<&Figure>) -> Figure;
}

#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    /// 読んだファイル。変わったかを見分ける。
    pub file: Option<FileMark>,
    pub shown: Result<Arc<Picture>, Unseen>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMark {
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
    pub len: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unseen {
    /// 自分からは取りに行かない所にある。代わりの文字で見せる。
    Elsewhere,
    Broken(String),
}

/// 1 つの文書の、書かれたものと画像。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figures(BTreeMap<String, Figure>);

impl Figures {
    /// 画像を絵に差し替える。返すのは、次に読み直すときに渡すもの。文書に無くなったものは忘れる。
    pub fn placed(&self, document: &mut Document, fetch: &dyn Fetch) -> Self {
        let mut found = BTreeMap::new();
        document.each_block(&mut |block| {
            let Content::Figure { images, text } = &block.content else { return };
            // 画像に付いたリンクは、絵からは開けないので、文字を残す
            let mut is_whole = text.links.iter().all(|(_, to)| images.contains(to));
            let mut parts = Vec::new();
            for source in images {
                let figure: &Figure =
                    found.entry(source.clone()).or_insert_with(|| fetch.fetch(source, self.0.get(source)));
                is_whole &= figure.shown.is_ok();
                match &figure.shown {
                    Ok(picture) => parts.push(Content::Picture(picture.clone())),
                    Err(Unseen::Broken(reason)) => parts.push(Content::Notice(reason.clone())),
                    Err(Unseen::Elsewhere) => {}
                }
            }
            if parts.is_empty() {
                return;
            }
            if !is_whole {
                parts.push(Content::Paragraph(text.clone()));
            }
            block.content = match <[Content; 1]>::try_from(parts) {
                Ok([only]) => only,
                Err(parts) => {
                    Content::Group(parts.into_iter().map(|part| Block::new(block.line, part)).collect())
                }
            };
        });
        Self(found)
    }
}
