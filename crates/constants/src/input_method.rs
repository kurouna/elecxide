//! 変換エンジン。

use std::time::Duration;

/// モードラインに出す、日本語が打てる状態とそうでない状態。
pub const JAPANESE: &str = "あ";
pub const LATIN: &str = "A";

/// 一緒に配る変換エンジンの、ファイルとフォルダの名前。
#[derive(Debug)]
pub struct Bundle {
    /// 実行ファイル。拡張子は OS ごとに付ける。
    pub helper: &'static str,
    /// 置くフォルダ。配るときは実行ファイルの隣。
    pub beside: &'static str,
    /// リポジトリの中では、こちら。
    pub in_source: &'static str,
    /// 設定のフォルダの中の、学習と辞書を置くフォルダ。
    pub profile: &'static str,
}

/// 本家の helper は、設定の場所の下の `profile` を使う。
pub const MOZC: Bundle =
    Bundle { helper: "mozc_emacs_helper", beside: "mozc", in_source: "vendor/mozc", profile: "mozc" };
/// 言われたフォルダを使っていれば、そこにあるもの。学習と、mozc_server とつなぐ鍵。
pub const MADE: [&str; 2] = ["segment.db", ".session.ipc"];
/// 切り替えを頼めない OS で、切り替えようとしたとき。
pub const OS_KEEPS: &str = "Use the system's own key to switch its input method";

/// 本家の helper は、mozc_server が起きるのを 20 秒まで待つ。
pub const STARTUP_TIMEOUT: Duration = Duration::from_secs(30);
pub const KEY_TIMEOUT: Duration = Duration::from_secs(2);
/// 終了を頼んでから待つ時間。学習の保存に使われる。
pub const EXIT_TIMEOUT: Duration = Duration::from_secs(3);
/// 終了したかを見に行く間隔。
pub const EXIT_POLL: Duration = Duration::from_millis(20);
/// 終わったと分かってから、最後の返事が届くのを待つ時間。
pub const LAST_REPLY: Duration = Duration::from_millis(200);
/// 取り消しで `escape` を送る回数の上限。変換 → 入力中 → 空、と戻る。
pub const CANCEL_STEPS: usize = 4;
/// 変換し直せる長さ。
pub const RECONVERT_CHARS: usize = 256;
/// 変換し直すときに、元の文字に合わせるために候補を動かす数の上限。
pub const RECONVERT_STEPS: usize = 16;
/// 変換の手がかりに添える、前の文字の数。
pub const CONTEXT_CHARS: usize = 256;
