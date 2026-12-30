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
        if Picture::is_embedded(source) {
            // 書かれたものがそのまま中身なので、変わらない
            let shown = || {
                let picture = Picture::embedded(source).map(Arc::new);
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
    let start = read_to(file, Vec::new(), PICTURE_HEAD_BYTES)?;
    let is_small = mark.len <= MAX_PICTURE_BYTES as u64;
    match Picture::in_file(&mark.place, &start) {
        Some(picture) => Some(picture).filter(|picture| is_small || picture.format == PictureFormat::Gif),
        None if is_small => Picture::read(&whole(file, start)?),
        None => None,
    }
}

/// 画素に開く中身。開けないなら `None`。
///
/// 並べてから画面に出るまでに、ファイルも、そこへの道も替わりうるので、見つけたときと同じことを確かめ直す。
pub fn load(picture: &Picture) -> Option<Vec<u8>> {
    let place = match &picture.source {
        PictureSource::Bytes(bytes) if picture.format == PictureFormat::Gif => return first_frame(bytes),
        PictureSource::Bytes(bytes) => return Some(bytes.to_vec()),
        PictureSource::File(place) => place,
    };
    let (file, _) = local::open_at(&place.base, &place.path)?;
    let start = read_to(&file, Vec::new(), PICTURE_HEAD_BYTES)?;
    Picture::in_file(place, &start).filter(|now| now.format == picture.format)?;
    if picture.format != PictureFormat::Gif {
        return whole(&file, start);
    }
    // 動く絵は大きいが、要るのは最初のコマだけ
    first_frame(&start).or_else(|| first_frame(&read_to(&file, start, MAX_PICTURE_BYTES)?))
}

/// 読んだ `start` と、その続きのすべて。大きすぎれば、途中まででは見せずに `None`。
fn whole(file: &File, start: Vec<u8>) -> Option<Vec<u8>> {
    read_to(file, start, MAX_PICTURE_BYTES + 1).filter(|bytes| bytes.len() <= MAX_PICTURE_BYTES)
}

/// 読んだ `bytes` に続けて、合わせて `most` バイトまで。
fn read_to(mut file: &File, mut bytes: Vec<u8>, most: usize) -> Option<Vec<u8>> {
    let rest = most.saturating_sub(bytes.len());
    file.by_ref().take(rest as u64).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}
