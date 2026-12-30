//! 文書に置く絵。OS にも UI にも依らず、大きさだけを読む。

mod depth;
mod embedded;
mod markup;
mod raster;
mod svg;

use std::path::PathBuf;
use std::sync::Arc;

use constants::preview::MAX_PICTURE_BYTES;

pub use raster::first_frame;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureFormat {
    /// `levels` は、描く側が再帰する深さ。スタックがそれに足りないと、溢れて編集器ごと落ちる。
    Svg {
        levels: usize,
    },
    Png,
    Jpeg,
    Gif,
    Webp,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PictureSource {
    /// 図と SVG。描いても外に触らないことを確かめてある。
    Bytes(Arc<[u8]>),
    /// 写真など。中身は大きいので、画面に出るときに読む。
    File(Place),
}

/// 文書に書かれたファイルのある所。読むまでに間があくので、読むときに道を確かめ直せるだけのものを持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// 使う人が選んだフォルダ。ここまでの道は確かめない。
    pub base: PathBuf,
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub format: PictureFormat,
    pub source: PictureSource,
    /// 縮めないときの大きさ (論理 px)。どちらも 0 より大きい。
    pub width: f32,
    pub height: f32,
}

impl Picture {
    /// 描けないもの、大きすぎるものは `None`。SVG からは、外のファイルを指すものを除く。
    pub fn read(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_PICTURE_BYTES {
            return None;
        }
        if raster::head(bytes).is_some() {
            return Self::raster(PictureSource::Bytes(bytes.into()), bytes);
        }
        let svg::Drawing { svg, size: (width, height), levels } =
            svg::read(std::str::from_utf8(bytes).ok()?)?;
        let source = PictureSource::Bytes(svg.as_bytes().into());
        Some(Self { format: PictureFormat::Svg { levels }, source, width, height })
    }

    /// 頭だけを読んだファイル。SVG は頭だけでは安全か分からないので `None`。
    pub fn in_file(place: &Place, head: &[u8]) -> Option<Self> {
        Self::raster(PictureSource::File(place.clone()), head)
    }

    fn raster(source: PictureSource, head: &[u8]) -> Option<Self> {
        let (format, (width, height)) = raster::drawable(head)?;
        Some(Self { format, source, width: width as f32, height: height as f32 })
    }
}
