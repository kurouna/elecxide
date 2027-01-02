//! ファイル。

use std::time::Duration;

/// 設定のフォルダにある、使う人のファイル。
pub const CONFIG: &str = "config.json";
pub const COLOR_CONFIG: &str = "color-config.json";
pub const KEYBINDS: &str = "keybinds.json";
/// 裏で起きたことを尋ねるのは、打つのがこれだけ止まってから。打ちかけの文字が答えになってしまわない。
pub const QUESTION_PAUSE: Duration = Duration::from_millis(1000);
/// ほかのプログラムが一瞬つかんでいるファイルを、試し直す回数と間隔。
pub const BUSY_TRIES: usize = 6;
pub const BUSY_WAIT: Duration = Duration::from_millis(20);
/// 保存や実行ができないとき、書けない文字を知らせる数。
pub const MAX_REPORTED: usize = 5;
/// 見張っているフォルダがこれだけ静かになったら、変わったと伝える。
pub const WATCH_QUIET: Duration = Duration::from_millis(100);
/// 読み直した後に、読む間の変更が無かったかを見るまでの時間。書かれ続けるファイルを読み続けないようにする。
pub const RECHECK: Duration = Duration::from_millis(1000);
/// 見張れなかったフォルダを試し直すまでの間。試すたびに倍にする。
pub const WATCH_RETRY: Duration = Duration::from_millis(500);
pub const WATCH_RETRY_MAX: Duration = Duration::from_secs(60);
/// 変わり続けていても、これだけ経ったら 1 度伝える。
pub const WATCH_LIMIT: Duration = Duration::from_millis(1000);
/// 終えるとき、書き込みを待つ上限。
pub const EXIT_TIMEOUT: Duration = Duration::from_secs(5);
/// 1 つずつ動かす仕事が、止めた前のものの終わりを待つ上限。
pub const TURN_TIMEOUT: Duration = Duration::from_secs(5);
/// 最近のファイルを覚える数。
pub const RECENT_MAX: usize = 20;
/// 前にいた位置を覚えるファイルの数。
pub const SAVED_PLACES_MAX: usize = 100;
pub const UTF8: &str = "utf-8";
/// 保存に選べる文字コード。
pub const ENCODINGS: &[&str] = &[
    UTF8,
    "utf-8-with-signature",
    "utf-16le",
    "utf-16be",
    "utf-16le-with-signature",
    "utf-16be-with-signature",
    "utf-32le",
    "utf-32be",
    "utf-32le-with-signature",
    "utf-32be-with-signature",
    "shift_jis",
    "euc-jp",
    "iso-2022-jp",
    "windows-1252",
];
/// 1 つのパスでたどるリンクの数。輪になっていれば、どこにも着かない。
pub const MAX_LINKS: usize = 16;
