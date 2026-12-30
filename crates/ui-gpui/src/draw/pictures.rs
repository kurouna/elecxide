//! 文書の絵を、裏で画素にする。

use std::sync::Arc;
use std::thread;

use constants::preview::{DRAWING_STACK, DRAWING_STACK_PER_LEVEL, MAX_DRAWN_SIDE};
use editor::{Frame, Picture, PictureFormat};
use gpui::{DevicePixels, Image, ImageFormat, RenderImage, Size, SvgRenderer, SvgSize, size};
use host::worker::preview::figures::load;

use crate::layout::rasters::Wanted;
use crate::layout::shrink::{halved, halvings, shrink};

/// 今の画面に出ている絵。`scale` は、論理 px に対する画面の画素の数。
pub(crate) fn wanted(frame: &Frame, scale: f32) -> Vec<Wanted> {
    let pictures = frame.windows.iter().flat_map(|w| &w.pictures);
    pictures.map(|p| of(&p.picture, p.width, p.height, scale)).collect()
}

pub fn of(picture: &Arc<Picture>, width: f32, height: f32, scale: f32) -> Wanted {
    let side = |side: f32| (side * scale).round().max(1.) as u32;
    let shown = (side(width), side(height));
    let (width, height) = match picture.format {
        PictureFormat::Svg { .. } => (shown.0.min(MAX_DRAWN_SIDE), shown.1.min(MAX_DRAWN_SIDE)),
        _ => {
            let whole = (picture.width as u32, picture.height as u32);
            halved(whole, halvings(whole, shown))
        }
    };
    Wanted { picture: picture.clone(), width, height }
}

/// スタックが溢れない所で描く。溢れると、編集器ごと終わる。深すぎるものは、[`Picture::read`] が断っている。
fn draw(
    svg: &[u8],
    levels: usize,
    to: Size<DevicePixels>,
    renderer: &SvgRenderer,
) -> Option<Arc<RenderImage>> {
    let stack = DRAWING_STACK + levels * DRAWING_STACK_PER_LEVEL;
    thread::scope(|scope| {
        let work = || {
            let svg = renderer.parse_svg(svg).ok()?;
            renderer.render_parsed(&svg, SvgSize::ExactSize(to)).ok()
        };
        // 途中で止まっても、その絵が出ないだけにする
        thread::Builder::new().stack_size(stack).spawn_scoped(scope, work).ok()?.join().ok()?
    })
}

/// 時間がかかるので、裏で呼ぶ。ファイルの画像は、ここで初めて中身を読む。
pub fn make(want: &Wanted, renderer: SvgRenderer) -> Option<Arc<RenderImage>> {
    let bytes = load(&want.picture)?;
    let format = match want.picture.format {
        PictureFormat::Png => ImageFormat::Png,
        PictureFormat::Jpeg => ImageFormat::Jpeg,
        PictureFormat::Gif => ImageFormat::Gif,
        PictureFormat::Webp => ImageFormat::Webp,
        PictureFormat::Svg { levels } => {
            let to = size(DevicePixels(want.width as i32), DevicePixels(want.height as i32));
            return draw(&bytes, levels, to, &renderer);
        }
    };
    let whole = Image::from_bytes(format, bytes).to_image_data(renderer.clone()).ok()?;
    let sides = whole.size(0);
    let sides = (sides.width.0 as u32, sides.height.0 as u32);
    let times = halvings(sides, (want.width, want.height));
    if times == 0 {
        return Some(whole);
    }
    let ((width, height), mut pixels) = shrink(whole.as_bytes(0)?, sides, times);
    drop(whole);
    // gpui は青から、渡す形式は赤から並ぶ
    pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
    let head =
        format!("P7\nWIDTH {width}\nHEIGHT {height}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n");
    let bytes = [head.into_bytes(), pixels].concat();
    Image::from_bytes(ImageFormat::Pnm, bytes).to_image_data(renderer).ok()
}
