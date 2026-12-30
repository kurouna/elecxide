//! 表の欄の幅の決め方。

/// 折り返さずに収まる幅 `naturals` を、合わせて `total` に収める。狭い欄はそのままにし、広い欄だけを同じ幅に縮める。
///
/// どの欄も `least` より狭くはしない (もともと狭いものは別)。それでも収まらなければ、はみ出す。
pub fn share(naturals: &[f32], total: f32, least: f32) -> Vec<f32> {
    if naturals.iter().sum::<f32>() <= total {
        return naturals.to_vec();
    }
    let mut sorted = naturals.to_vec();
    sorted.sort_by(f32::total_cmp);
    let (mut rest, mut count) = (total, sorted.len());
    for width in sorted {
        // 残りを等しく分けた幅に収まるなら、そのまま置ける
        if width * count as f32 > rest {
            break;
        }
        rest -= width;
        count -= 1;
    }
    let most = (rest / count.max(1) as f32).max(least);
    naturals.iter().map(|width| width.min(most)).collect()
}
