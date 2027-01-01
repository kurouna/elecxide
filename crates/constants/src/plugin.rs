//! プラグイン。どれも、壊れたものや悪意のあるものが、編集器の時間とメモリを使い切らないための上限。

use std::time::Duration;

/// 1 つのファイルの大きさと、読むファイルの数。
pub const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
pub const MAX_FILES: usize = 100;
/// 1 つのファイルが足せるコマンドの数と、名前と説明の長さ。
pub const MAX_COMMANDS: usize = 100;
pub const MAX_NAME: usize = 64;
pub const MAX_DOC: usize = 200;
/// 知らせと誤りの文字数。残りは切る。
pub const MAX_MESSAGE: usize = 500;
/// 読めなかったわけの行数と、欲しがったものを挙げる数。
pub const MAX_ERROR_LINES: usize = 20;
pub const MAX_NAMED_IMPORTS: usize = 5;
/// 渡せる本文の大きさ。
pub const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;
/// 返せる JSON の大きさと、その中の値の数。値は 1 つで、書かれた文字の何十倍ものメモリを使う。
pub const MAX_OUTPUT_BYTES: usize = 64 * 1024 * 1024;
/// 名乗りの JSON の大きさ。コマンドを `MAX_COMMANDS` まで並べても収まる。
pub const MAX_MANIFEST_BYTES: usize = 256 * 1024;
pub const MAX_OUTPUT_VALUES: usize = 200_000;
/// 動いている間に使えるメモリと、表の項目の数。
pub const MAX_MEMORY_BYTES: usize = 256 * 1024 * 1024;
pub const MAX_TABLE_ELEMENTS: usize = 100_000;
pub const MAX_TABLES: usize = 8;
/// 機械語に直すのと、名乗るのを待つ時間。
pub const COMPILE_TIMEOUT: Duration = Duration::from_secs(30);
/// 同時に機械語に直すものの数の上限。時間が過ぎて置いていったものも、終わるまで数える。1 つがスレッド 1 本とメモリを使う。
pub const MAX_LEFT_BEHIND: usize = 4;
pub const DESCRIBE_TIMEOUT: Duration = Duration::from_secs(3);
/// 1 回の実行を待つ時間 (秒) の既定と上限。
pub const TIMEOUT: usize = 5;
pub const TIMEOUT_MAX: usize = 60;
/// 動いている間、時間切れと取りやめを見る間隔。
pub const POLL: Duration = Duration::from_millis(10);
/// エコー行に出す、読めなかったわけの長さ。全文は一覧で見せる。
pub const MAX_ECHO: usize = 160;
