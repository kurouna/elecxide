//! 編集の履歴とリング。

use std::time::Duration;

/// 選択をペインの外まで引いたまま止めているときに、画面を送る間隔。
pub const DRAG_SCROLL_TICK: Duration = Duration::from_millis(50);
/// 打つのがこれだけ止まったら、飛び先のラベルを出す。
pub const JUMP_PAUSE: Duration = Duration::from_millis(400);
/// 履歴を再生する間隔。標準、`C-u`、`C-u C-u`。
pub const PLAYBACK: [Duration; 3] =
    [Duration::from_millis(50), Duration::from_millis(10), Duration::from_millis(1)];
/// 履歴を再生する間隔の上限 (ミリ秒)。
pub const PLAYBACK_MAX_MILLIS: i64 = 1000;
/// 1 つのペインに出すラベルの上限。
pub const JUMP_MAX_PLACES: usize = 500;
/// 続けて打った文字を 1 回の undo にまとめる上限 (Emacs の自己挿入のまとめ方に近い)。
pub const TYPING_GROUP_MAX_OPS: usize = 30;
/// 一覧に見せるために、1 回の編集から集める文字の量の目安。
pub const UNDO_SUMMARY_BYTES: usize = 1024;
/// undo が持つ文字の量の、すべてのバッファの合計の上限。超えたら、しばらく使っていないバッファの古い方から捨てる。
pub const UNDO_MAX_BYTES: usize = 64 * 1024 * 1024;
/// 次の起動まで残すレジスタの、1 つの文字の量の上限。`state.json` は、何か覚えるたびに全体を書き直す。
pub const KEPT_REGISTER_BYTES: usize = 1024 * 1024;
/// 合わせた量の上限。
pub const KEPT_REGISTERS_BYTES: usize = 4 * 1024 * 1024;
pub const MARK_RING_MAX: usize = 16;
/// 前置引数で繰り返す回数の上限。打ち間違いで固まらないため。
pub const MAX_REPEAT: i64 = 10_000;
/// 1 度の繰り返し (マクロを含む) で増える量の上限。確保できずに落ちるのを防ぐ。
pub const MAX_REPEAT_BYTES: usize = 64 * 1024 * 1024;
/// 貼り付けを繰り返す回数の上限。
pub const MAX_YANK_REPEAT: i64 = 1000;
/// 改行のときに括弧を数える行の長さの上限。これより長い行では、前の行の字下げを写すだけにする。
pub const INDENT_SCAN_MAX_BYTES: usize = 64 * 1024;
/// 行を字下げするときに、文字列やコメントの中かを知るために遡る量の上限。
pub const INDENT_LOOK_BACK_MAX_BYTES: usize = 512 * 1024;
/// 選択を広げるときに括弧を探す範囲 (前後それぞれ)。
pub const EXPAND_SCAN_BYTES: usize = 512 * 1024;
/// 自動で保存する間隔 (分) の既定と上限。
pub const AUTO_SAVE_MINUTES: usize = 5;
pub const AUTO_SAVE_MAX: usize = 120;
/// 段落を折る桁の上限。
pub const WRAP_COLUMN_MAX: usize = 200;
pub const TAB_WIDTH_MAX: usize = 16;
pub const FONT_SIZE_MIN: usize = 8;
pub const FONT_SIZE_MAX: usize = 72;
/// undo とキルリングの件数に選べる上限。
pub const UNDO_LIMIT: usize = 100_000;
pub const KILL_RING_LIMIT: usize = 10_000;
/// 日時の書式の既定。
pub const DATETIME_FORMAT: &str = "YYYY/MM/DD HH:mm";
/// 尋ねるときに候補に出す書式。
pub const DATETIME_FORMATS: &[&str] =
    &["YYYY-MM-DD", DATETIME_FORMAT, "HH:mm", "YYYY-MM-DD HH:mm:ss", "YYYY[年]M[月]D[日]"];
/// ミニバッファの履歴の件数 (種類ごと)。
pub const PROMPT_HISTORY_MAX: usize = 100;
/// 打ちながら続きを見せ始める、語の長さ。
pub const COMPLETION_PREFIX_MIN: usize = 3;
/// 補完の候補を探す範囲 (前後それぞれ)。
pub const COMPLETION_SCAN_BYTES: usize = 512 * 1024;
