//! 書式のある文書。

use std::time::Duration;

/// これより大きい本文は、プレビューしない。
pub const MAX_BYTES: usize = 4 * 1024 * 1024;
/// 1 つの表の、段と列を掛けた数の上限。
pub const MAX_TABLE_CELLS: usize = 1 << 18;
/// 1 つの絵の、中身の大きさと画素の数の上限。
pub const MAX_PICTURE_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_PICTURE_PIXELS: u64 = 50_000_000;
/// 1 辺の画素の数の上限。これより長いものは、画面を描く側が受け取れない。
pub const MAX_PICTURE_SIDE: u32 = 16_384;
/// 図を画素にするときの、1 辺の上限。描く側はこれを超えると全体を縮めるので、細長い図は 0 画素になって出ない。
pub const MAX_DRAWN_SIDE: u32 = 8192;
/// 大きさを知るために読む、ファイルの頭。写真の頭には、縮小した写真や色の表が入っている。
pub const PICTURE_HEAD_BYTES: usize = 1024 * 1024;
/// SVG の、参照の先まで含めた入れ子の深さと、描かれる要素の数の上限。数の方は、描く側の上限と同じ。
pub const MAX_DRAWING_LEVELS: usize = 32 * 1024;
pub const MAX_DRAWING_ELEMENTS: usize = 1_000_000;
/// SVG の中の参照の上限。ふつうは要素の数より少ない。
pub const MAX_DRAWING_LINKS: usize = 4_000_000;
/// SVG を画素にする間に使えるスタック。深さによらない分と、1 段ごとの分。
///
/// 描く側は再帰でたどり、いちばん重い要素は 1 つで 4.5 KB 使う (開発用のビルドの実測)。
pub const DRAWING_STACK: usize = 4 * 1024 * 1024;
pub const DRAWING_STACK_PER_LEVEL: usize = 16 * 1024;
/// 図に描ける、書かれたものの大きさ。
pub const MAX_DIAGRAM_BYTES: usize = 64 * 1024;
/// 1 つの図を描くのを待つ時間と、描く間に使えるスタック。
pub const DIAGRAM_TIMEOUT: Duration = Duration::from_secs(10);
pub const DIAGRAM_STACK: usize = 16 * 1024 * 1024;
/// 図を描けなかった理由を見せる文字数。
pub const MAX_NOTICE: usize = 300;
/// コードを写した印を見せておく間。
pub const COPIED_SECONDS: Duration = Duration::from_millis(1500);
/// 見出しの大きさ。ふつうの文字に対する割合で、H1 から。段の高さは変えないので、漢字が収まる所まで。
pub const HEADING_SIZES: [f32; 6] = [1.5, 1.3, 1.15, 1.0, 1.0, 1.0];
/// 下に線を引く見出しの、いちばん下の段階。
pub const UNDERLINED_LEVELS: usize = 2;
/// 項目の印。深くなるごとに替える。
pub const ITEM_MARKS: [&str; 3] = ["•", "◦", "▪"];
/// 番号の無い印の分の桁。印を幅の広い文字で描く書体でも収まる。
pub const MARK_COLUMNS: usize = 3;
/// 引用を下げる桁。
pub const QUOTE_COLUMNS: usize = 2;
/// 読みやすい行の長さ (桁)。広いペインでは、真ん中に寄せる。
pub const MAX_COLUMNS: f32 = 100.;
/// 下げた行と表の欄を、折り返す幅の下限 (桁)。
pub const LEAST_COLUMNS: f32 = 8.;
/// 表の欄の間 (桁)。
pub const CELL_GAP: f32 = 2.;
/// コードの地の左右の余白 (桁)。
pub const CODE_MARGIN: f32 = 1.;
/// 引用の縦の線の太さ (桁)。
pub const BAR_COLUMNS: f32 = 0.3;
/// 引用や並びの入れ子の上限。これより深いものは、ここの深さに並べる。
pub const MAX_DEPTH: usize = 32;
/// SVG の、書かれたままの入れ子の上限。参照の先まで含めた深さは `MAX_DRAWING_LEVELS`。
pub const MAX_DRAWING_DEPTH: usize = 256;
