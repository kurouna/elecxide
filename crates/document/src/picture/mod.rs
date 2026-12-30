//! 文書に置く絵。OS にも UI にも依らず、大きさだけを読む。

mod raster;
mod svg;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use constants::preview::{MAX_PICTURE_BYTES, MAX_PICTURE_PIXELS, MAX_PICTURE_SIDE};

pub use raster::first_frame;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureFormat {
    Svg,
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
    File(PathBuf),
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
        let svg = svg::without_outside(std::str::from_utf8(bytes).ok()?)?;
        let (width, height) = svg::size(&svg)?;
        let source = PictureSource::Bytes(svg.as_bytes().into());
        Some(Self { format: PictureFormat::Svg, source, width, height })
    }

    /// 頭だけを読んだファイル。SVG は頭だけでは安全か分からないので `None`。
    pub fn in_file(path: &Path, head: &[u8]) -> Option<Self> {
        Self::raster(PictureSource::File(path.to_owned()), head)
    }

    fn raster(source: PictureSource, head: &[u8]) -> Option<Self> {
        let (format, (width, height)) = raster::head(head)?;
        let is_drawable = [width, height].iter().all(|side| (1..=MAX_PICTURE_SIDE).contains(side))
            && u64::from(width) * u64::from(height) <= MAX_PICTURE_PIXELS;
        is_drawable.then_some(Self { format, source, width: width as f32, height: height as f32 })
    }
}
