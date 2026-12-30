//! 文書に書かれた画像を、手元のファイルから読む。ネットワークには触らない。

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use constants::preview::{MAX_PICTURE_BYTES, PICTURE_HEAD_BYTES};
use document::{Fetch, Figure, FileMark, Picture, PictureFormat, PictureSource, Place, Unseen, first_frame};
use editor::{is_network, linked_file};

use crate::local;

/// 文書のあるフォルダから探す。
pub struct Folder<'a>(pub Option<&'a Path>);

impl Fetch for Folder<'_> {
    fn fetch(&self, source: &str, known: Option<&Figure>) -> Figure {
        if let Some(data) = source.strip_prefix("data:") {
            // 書かれたものがそのまま中身なので、変わらない
            let shown = || {
                let picture = Picture::embedded(data).map(Arc::new);
                picture.ok_or_else(|| Unseen::Broken("Cannot show the embedded picture".into()))
            };
            return known.cloned().unwrap_or_else(|| Figure { file: None, shown: shown() });
        }
        let found = self.0.and_then(|dir| Some((dir, linked_file(source, Some(dir))?)));
        // 共有の上の文書でも、画像は自分からは読みに行かない
        let Some((dir, path)) = found.filter(|(_, path)| !is_network(path)) else {
            return Figure { file: None, shown: Err(Unseen::Elsewhere) };
        };
        let Some((file, meta)) = local::open_at(dir, &path) else {
            return Figure { file: None, shown: Err(Unseen::Broken(format!("Cannot find {source}"))) };
        };
        let place = Place { base: dir.to_owned(), path };
        let mark = FileMark { place, modified: meta.modified().ok(), len: meta.len() };
        if let Some(known) = known.filter(|known| known.file.as_ref() == Some(&mark)) {
            return known.clone();
        }
        let shown = open(&file, &mark).map(Arc::new).ok_or_else(|| {
            Unseen::Broken(format!("Cannot show {source}: not a picture that can be drawn, or too large"))
        });
        Figure { file: Some(mark), shown }
    }
}

fn open(file: &File, mark: &FileMark) -> Option<Picture> {
    let start = head(file, PICTURE_HEAD_BYTES)?;
    let is_small = mark.len <= MAX_PICTURE_BYTES as u64;
    match Picture::in_file(&mark.place, &start) {
        Some(picture) => Some(picture).filter(|picture| is_small || picture.format == PictureFormat::Gif),
        None if is_small => Picture::read(&[start, head(file, MAX_PICTURE_BYTES)?].concat()),
        None => None,
    }
}

/// 画素に開く中身。開けないなら `None`。
///
/// 並べてから画面に出るまでに、ファイルも、そこへの道も替わりうるので、見つけたときと同じことを確かめ直す。
pub fn load(picture: &Picture) -> Option<Vec<u8>> {
    let read = |limit: usize| match &picture.source {
        PictureSource::Bytes(bytes) => Some(bytes.to_vec()),
        PictureSource::File(place) => {
            let (file, _) = local::open_at(&place.base, &place.path)?;
            let bytes = head(&file, limit)?;
            Picture::in_file(place, &bytes).filter(|now| now.format == picture.format)?;
            Some(bytes)
        }
    };
    if picture.format == PictureFormat::Gif {
        // 動く絵は大きいが、要るのは最初のコマだけ
        return [PICTURE_HEAD_BYTES, MAX_PICTURE_BYTES]
            .into_iter()
            .find_map(|limit| first_frame(&read(limit)?));
    }
    read(MAX_PICTURE_BYTES)
}

/// 続きから `limit` バイトまで。
fn head(file: &File, limit: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(limit as u64).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}
