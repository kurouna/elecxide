//! カーソルの点滅と演出。

use std::time::Duration;

/// 動きを数える単位。画面の速さによらず同じ速さに見せる。
pub const TICK: Duration = Duration::from_nanos(16_666_667);
/// 点いている間と、消えている間。
pub const BLINK_HALF: Duration = Duration::from_millis(600);
/// これだけまたたいたら、点いたまま止まる。
pub const BLINK_COUNT: u32 = 10;
/// 滑らかに動くときの、初めて行き先に届くまでの長さ。この後、少し行き過ぎて戻る。
pub const GLIDE: Duration = Duration::from_millis(38);
/// 揺れの収まりやすさ。この値で、行き過ぎは動いた長さの 9% になる (elecxzy と同じ)。
pub const GLIDE_DAMPING: f32 = 0.884;
/// 遠くへ動くときは、行数の対数にこれを掛けた収まりやすさにする。行き過ぎが、どこまで動いても 1 行分くらいで収まる。
pub const GLIDE_DAMPING_FAR: f32 = 0.4;
/// 1 度に出す粒の数。
pub const PARTICLES_MAX: usize = 250;
/// これより明るい地では、濃い色の粒にする。
pub const LIGHT_BACKGROUND: f32 = 0.5;
/// ブラウン管の走査線の濃さ。上げると、本文が読みにくくなる。
pub const CRT_SCANLINE: f32 = 0.14;
/// 周辺の暗がりの、縁での濃さ。角では 2 つ重なる。
pub const CRT_EDGE: f32 = 0.06;
/// 暗がりの幅。ウィンドウの幅と高さに対する割合。
pub const CRT_EDGE_WIDTH: f32 = 0.18;
/// 演出の大きさを決めたときの、行の高さ。実際の行の高さとの比で、大きさを変える。
pub const LINE_HEIGHT: f32 = 20.;
pub const CAT_WIDTH: f32 = 56.;
/// 猫が、止まってから眠るまで。
pub const DOZE_AFTER: Duration = Duration::from_secs(180);
