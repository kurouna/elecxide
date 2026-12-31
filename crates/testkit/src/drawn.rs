//! 図を描く道具と、画像を読む所の代わり。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use document::{Draw, Fault, Fetch, Figure, Ink, Picture, Unseen};

use crate::FakeFile;

/// 図を描く道具の代わり。`box` という言葉の `幅x高さ` を、その大きさの絵にする。
pub struct Boxes;

impl Draw for Boxes {
    fn knows(&self, language: &str) -> bool {
        language == "box"
    }

    fn draw(&self, _: &str, source: &str, _: &Ink) -> Result<Picture, Fault> {
        boxed(source)
    }
}

fn boxed(source: &str) -> Result<Picture, Fault> {
    let size = source.trim().split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
    let (width, height): (u32, u32) = size.ok_or_else(|| Fault::Source(format!("not a box: {source}")))?;
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\"/>");
    Picture::read(svg.as_bytes()).ok_or_else(|| Fault::Engine("empty".into()))
}

/// 画像のファイルの代わり。`Boxes` と同じ書き方の中身を、その大きさの絵にする。
pub(crate) struct Shelf<'a> {
    pub files: &'a BTreeMap<PathBuf, FakeFile>,
    pub dir: Option<PathBuf>,
}

impl Fetch for Shelf<'_> {
    fn fetch(&self, source: &str, _: Option<&Figure>) -> Figure {
        if let Some(picture) = Picture::embedded(source) {
            return Figure { file: None, shown: Ok(Arc::new(picture)) };
        }
        let found = |path| self.files.get(&path).and_then(|f| boxed(&f.content).ok());
        let shown = match editor::linked_file(source, self.dir.as_deref()) {
            Some(path) => {
                found(path).map(Arc::new).ok_or_else(|| Unseen::Broken(format!("Cannot find {source}")))
            }
            None => Err(Unseen::Elsewhere),
        };
        Figure { file: None, shown }
    }
}
