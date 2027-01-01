//! 翻訳。

use std::time::Duration;

/// 1 度に訳せる長さ (文字)。
pub const MAX_CHARS: usize = 20_000;
/// 1 度にモデルへ渡す長さ (文字)。小さいモデルは、長い入力で訳し落としやすい。
pub const PIECE_CHARS: usize = 1200;
/// 用語と文体をそろえるために添える、前の片の数。
pub const HISTORY: usize = 2;
/// 文字のうち、かなと漢字がこの割合 (%) 以上なら、日本語の文とみなす。訳先の既定を決めるのに使う。
pub const JAPANESE_PERCENT: usize = 30;

/// モデルが 1 度に読める長さ (トークン)。決めていないときの値と、受け付ける範囲。
pub const CONTEXT: u32 = 16_384;
pub const CONTEXT_MIN: u32 = 512;
pub const CONTEXT_MAX: u32 = 1 << 20;
/// 訳文のために空けておく長さの下限 (トークン)。これも残らないほど長い片は、訳せない。
pub const ANSWER_LEAST: usize = 64;
/// 訳文の長さの上限は、原文の何倍までか。同じ語を繰り返し続ける壊れた訳を、途中で切る。
pub const ANSWER_TIMES: usize = 4;
/// 短い原文でも、訳文はここまで伸びてよい。
pub const ANSWER_FLOOR: usize = 256;

/// モデルを読み込むのを待つ時間。モデルの 1 GB ごとに `PER_GIGABYTE` を足す。
pub const START_TIMEOUT: Duration = Duration::from_secs(120);
pub const PER_GIGABYTE: Duration = Duration::from_secs(60);
/// 訳している間に、これだけ何も届かなければ、止まったとみなす。大きいモデルでは、`PER_GIGABYTE` の方が長くなる。
pub const STALL: Duration = Duration::from_secs(60);
/// 引き受けないまま終わったエンジンの仕事に、頼み直す回数。
pub const RESENDS: usize = 1;
/// 使えるようになったかを尋ねる間隔と、すぐ答えるはずの問いを待つ時間。
pub const POLL: Duration = Duration::from_millis(250);
pub const CALL_TIMEOUT: Duration = Duration::from_secs(5);
/// 仕事を始めてから、最初の頼みが届くのを待つ時間。
pub const FIRST_ORDER: Duration = Duration::from_secs(5);
/// 最後の翻訳からこれだけ使わなければ、エンジンを止める。動いている間は、モデルの大きさだけメモリを使う。
pub const IDLE: Duration = Duration::from_secs(300);
/// 届いた訳文を、まとめて画面へ送る間隔。
pub const FLUSH: Duration = Duration::from_millis(100);

/// 返事の頭と全体の、大きさの上限。
pub const HEAD_BYTES: usize = 64 * 1024;
/// 流れてくる答えの、1 行の大きさの上限。
pub const LINE_BYTES: usize = 1024 * 1024;
pub const ANSWER_BYTES: usize = 32 * 1024 * 1024;
/// 設定のファイルは、これより大きければ読まない。
pub const SETTINGS_BYTES: u64 = 4 * 1024 * 1024;
/// サーバーが返した失敗の理由を見せる文字数。
pub const REASON_CHARS: usize = 200;
