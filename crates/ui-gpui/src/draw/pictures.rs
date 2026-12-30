//! 文書の絵を、裏で画素にする。

use std::sync::Arc;

use editor::{Frame, Picture, PictureFormat};
use gpui::{DevicePixels, Image, ImageFormat, RenderImage, SvgRenderer, SvgSize, size};

use crate::layout::rasters::Wanted;

/// 今の画面に出ている絵。`scale` は、論理 px に対する画面の画素の数。
pub(crate) fn wanted(frame: &Frame, scale: f32) -> Vec<Wanted> {
    let pictures = frame.windows.iter().flat_map(|w| &w.pictures);
    pictures.map(|p| of(&p.picture, p.width, p.height, scale)).collect()
}

pub(crate) fn of(picture: &Arc<Picture>, width: f32, height: f32, scale: f32) -> Wanted {
    // 画素より大きくしても、見え方は変わらない
    let side = |side: f32| (side * scale).round().max(1.) as u32;
    let (width, height) = match picture.format {
        PictureFormat::Svg => (side(width), side(height)),
        PictureFormat::Png | PictureFormat::Jpeg => (picture.width as u32, picture.height as u32),
    };
    Wanted { picture: picture.clone(), width, height }
}

/// 時間がかかるので、裏で呼ぶ。
pub(crate) fn make(want: &Wanted, renderer: SvgRenderer) -> Option<Arc<RenderImage>> {
    let picture = &want.picture;
    let raster =
        |format| Image::from_bytes(format, picture.bytes.to_vec()).to_image_data(renderer.clone()).ok();
    match picture.format {
        PictureFormat::Png => raster(ImageFormat::Png),
        PictureFormat::Jpeg => raster(ImageFormat::Jpeg),
        PictureFormat::Svg => {
            let svg = renderer.parse_svg(&picture.bytes).ok()?;
            let to = size(DevicePixels(want.width as i32), DevicePixels(want.height as i32));
            renderer.render_parsed(&svg, SvgSize::ExactSize(to)).ok()
        }
    }
}
