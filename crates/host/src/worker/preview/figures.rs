//! 文書に書かれた画像を、手元のファイルから読む。ネットワークには触らない。

use std::path::Path;
use std::sync::Arc;

use constants::preview::{MAX_PICTURE_BYTES, PICTURE_HEAD_BYTES};
use document::{Fetch, Figure, FileMark, Picture, PictureFormat, PictureSource, Unseen, first_frame};
use editor::{is_network, linked_file};

use crate::local;

/// 文書のあるフォルダから探す。
pub struct Folder<'a>(pub Option<&'a Path>);

impl Fetch for Folder<'_> {
    fn fetch(&self, source: &str, known: Option<&Figure>) -> Figure {
        if let Some(data) = source.strip_prefix("data:") {
            // 書かれたものがそのまま中身なので、変わらない
            return known.cloned().unwrap_or_else(|| Figure { file: None, shown: embedded(data) });
        }
        let found = self.0.and_then(|dir| Some((dir, linked_file(source, Some(dir))?)));
        // 共有の上の文書でも、画像は自分からは読みに行かない
        let Some((dir, path)) = found.filter(|(_, path)| !is_network(path)) else {
            return Figure { file: None, shown: Err(Unseen::Elsewhere) };
        };
        let Some(meta) = local::file_at(dir, &path) else {
            return Figure { file: None, shown: Err(Unseen::Broken(format!("Cannot find {source}"))) };
        };
        let mark = FileMark { path, modified: meta.modified().ok(), len: meta.len() };
        if let Some(known) = known.filter(|known| known.file.as_ref() == Some(&mark)) {
            return known.clone();
        }
        let shown = open(&mark).map(Arc::new).ok_or_else(|| {
            Unseen::Broken(format!("Cannot show {source}: not a picture that can be drawn, or too large"))
        });
        Figure { file: Some(mark), shown }
    }
}

fn open(file: &FileMark) -> Option<Picture> {
    let FileMark { path, len, .. } = file;
    let head = local::head(path, PICTURE_HEAD_BYTES as u64)?;
    let is_small = *len <= MAX_PICTURE_BYTES as u64;
    match Picture::in_file(path, &head) {
        Some(picture) => Some(picture).filter(|picture| is_small || picture.format == PictureFormat::Gif),
        None if is_small => Picture::read(&local::head(path, *len)?),
        None => None,
    }
}

/// `image/png;base64,…` の中身。
fn embedded(data: &str) -> Result<Arc<Picture>, Unseen> {
    let bytes = data.split_once(";base64,").and_then(|(_, text)| base64(text));
    let picture = bytes.and_then(|bytes| Picture::read(&bytes));
    picture.map(Arc::new).ok_or_else(|| Unseen::Broken("Cannot show the embedded picture".into()))
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let (mut held, mut bits) = (0u32, 0);
    for c in text.trim_end_matches('=').bytes().filter(|c| !c.is_ascii_whitespace()) {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = held << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(bytes)
}

/// 画素に開く中身。開けないなら `None`。
pub fn load(picture: &Picture) -> Option<Vec<u8>> {
    let read = |limit: usize| match &picture.source {
        PictureSource::Bytes(bytes) => Some(bytes.to_vec()),
        PictureSource::File(path) => local::head(path, limit as u64),
    };
    if picture.format == PictureFormat::Gif {
        // 動く絵は大きいが、要るのは最初のコマだけ
        return [PICTURE_HEAD_BYTES, MAX_PICTURE_BYTES]
            .into_iter()
            .find_map(|limit| first_frame(&read(limit)?));
    }
    read(MAX_PICTURE_BYTES)
}
