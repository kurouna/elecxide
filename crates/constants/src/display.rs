//! 画面。

/// 行の変わり方の印に使う幅 (桁)。
pub const SIGN_COLUMNS: f32 = 1.5;
/// 1 画面に収まらない範囲を見せるときに、始まりの前に残す段。
pub const REVEAL_CONTEXT: f64 = 2.;
/// 一覧の 1 行に出す、切り取った文字の長さ。
pub const SUMMARY_CHARS: usize = 200;
/// 履歴の一覧で、入れた文字と消した文字をそれぞれ見せる長さ。
pub const UNDO_SUMMARY_CHARS: usize = 60;
/// 履歴の一覧に並べる時点の上限。今の時点のまわりを見せる。並べ直すのは、1 文字打つたび。
pub const UNDO_MOMENTS_MAX: usize = 1000;
/// 設定の一覧で、右端に見せる値の長さ。
pub const SETTING_VALUE_CHARS: usize = 20;
/// 片側のサイドバーの幅。全体に対する割合。
/// 左は一覧、右は読むものが多い。
pub const DOCK_SHARES: [f32; 2] = [0.24, 0.26];
/// 引いて変えられる幅。両側に出しても、本文が残る。
pub const DOCK_SHARE_RANGE: (f32, f32) = (0.1, 0.4);
/// 本文の右の余白。スクロールバーはこの中に出る。
pub const RIGHT_MARGIN: f32 = 2.;
/// 長く打ってミニバッファを横に送ったとき、カーソルの右に残す幅 (入力欄の幅に対する割合)。
pub const PROMPT_MARGIN: f32 = 0.1;
/// モードラインに出すために文字を数える、選択の大きさの上限。
pub const SELECTION_COUNT_BYTES: usize = 1024 * 1024;
/// 一覧や問いに短く出すフォルダの、名前の数。これより深ければ、間を省く。
pub const SHORT_DIR_PARTS: usize = 3;
/// 画面分割の履歴 (winner) の件数。写しは木だけなので軽い。
pub const WINNER_RING_MAX: usize = 50;
/// これより小さい重みにはしない。ペインがつぶれて見えなくなるのを防ぐ。
pub const MIN_WINDOW_WEIGHT: f32 = 0.1;
/// これより大きい重みにもしない。兄弟の分を足しても、割合が求まるようにする。
pub const MAX_WINDOW_WEIGHT: f32 = 1000.;
/// 画面送りで、前の画面から残す行数。
pub const PAGE_OVERLAP_ROWS: usize = 2;
/// 1 段に載せる本文のバイト数。これより長い行は、カーソルのある付近だけを出す。
pub const MAX_ROW_BYTES: usize = 4096;
/// 折り返す行を、このバイト数ごとに区切って折る。改行の無い巨大な行でも手間が変わらない。
pub const WRAP_SEGMENT_BYTES: usize = 8 * 1024;
/// 本文がこの桁に満たないペインでは折り返さない。
pub const MIN_WRAP_COLUMNS: f32 = 20.;
/// 読むための文書 (プレビュー、会話) は、切れると読めないので、もっと狭くても折り返す。
pub const MIN_FORM_COLUMNS: f32 = 8.;
/// カーソルが横にはみ出したとき、右側に残す幅 (ペインの幅に対する割合)。
pub const HORIZONTAL_SCROLL_MARGIN: f32 = 0.25;
/// 行頭からこれより離れた所では、桁を数えない。
pub const COLUMN_SCAN_BYTES: usize = 256 * 1024;
/// 対応する括弧を探す範囲。
pub const BRACKET_SCAN_BYTES: usize = 256 * 1024;
/// 末尾より下へ送れる量 (画面の高さに対する割合)。最後の行を見やすい高さまで上げられる。
pub const OVERSCROLL: f64 = 0.5;
/// 画面の大きさがまだ分からないときの仮の値 (半角の升目)。
pub const FALLBACK_COLUMNS: f32 = 80.;
pub const FALLBACK_ROWS: f32 = 26.;
/// ミニバッファの候補を一度に見せる数。
pub const CANDIDATE_ROWS: usize = 12;
/// 選んでいる候補を本文に見せるとき、候補の並びの上に残す本文の行。低いペインでは、候補を減らす。
pub const PREVIEWED_ROWS: f32 = 5.;
/// そのときも、これより少なくはしない。
pub const LEAST_CANDIDATE_ROWS: usize = 3;
/// 問いがどれだけ長くても、入力欄に残す幅。数字の幅で数える。
pub const LEAST_FIELD: f32 = 8.;
