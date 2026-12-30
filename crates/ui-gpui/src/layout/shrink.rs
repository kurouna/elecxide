//! 大きな画像を、見える大きさの近くまで縮める。
//!
//! 元のまま渡すと、写真 1 枚で何十 MB も使い、描く側は隣の画素しか混ぜないので細かい所がちらつく。
//! 半分ずつ縮めた大きさだけを使うので、広さを少し変えただけでは作り直さない。

type Size = (u32, u32);

pub fn halved((width, height): Size, times: u32) -> Size {
    (width.div_ceil(1 << times), height.div_ceil(1 << times))
}

/// 見せる大きさより小さくならずに、半分にできる回数。
pub fn halvings(whole: Size, shown: Size) -> u32 {
    let fits = |times: &u32| {
        let (before, after) = (halved(whole, times - 1), halved(whole, *times));
        before != after && after.0 >= shown.0 && after.1 >= shown.1
    };
    (1..u32::BITS).take_while(fits).count() as u32
}

/// 1 画素が 4 バイトで、4 つ目が濃さ。色は、濃さの分だけ混ぜる。
pub fn shrink(pixels: &[u8], whole: Size, times: u32) -> (Size, Vec<u8>) {
    let (width, height) = halved(whole, times);
    let side = 1usize << times;
    let rows: Vec<_> = pixels.chunks_exact(whole.0 as usize * 4).collect();
    let mut out = Vec::with_capacity(width as usize * height as usize * 4);
    for rows in rows.chunks(side) {
        for x in 0..width as usize {
            let (mut sum, mut count) = ([0u64; 4], 0u64);
            for row in rows {
                let block = &row[x * side * 4..((x + 1) * side * 4).min(row.len())];
                for pixel in block.as_chunks::<4>().0 {
                    let alpha = u64::from(pixel[3]);
                    (0..3).for_each(|i| sum[i] += u64::from(pixel[i]) * alpha);
                    sum[3] += alpha;
                    count += 1;
                }
            }
            let mean = |sum: u64, by: u64| ((sum + by / 2) / by.max(1)) as u8;
            out.extend([
                mean(sum[0], sum[3]),
                mean(sum[1], sum[3]),
                mean(sum[2], sum[3]),
                mean(sum[3], count),
            ]);
        }
    }
    ((width, height), out)
}
