//! 調整値と上限。数値はここに名前と理由を付けて置き、ほかのクレートには直書きしない。
//! (利用者が変えられる設定の既定値は `settings` が持つ)

pub mod display;
pub mod editing;
pub mod effects;
pub mod files;
pub mod input_method;
pub mod plugin;
pub mod preview;
pub mod translate;
pub mod ui;

/// このエディタの名前。設定のフォルダと、書いている間の一時ファイルの名前にも使う。実行ファイルの名前は `crates/app/Cargo.toml` にある。
pub const APP_NAME: &str = "elecxide";
/// 版。どのクレートも `Cargo.toml` の 1 か所から取る。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 配る物に添える、権利の表記。
pub mod license {
    /// 使っているものの表記。配るときは実行ファイルの隣、リポジトリでは一番上。`crates/testkit/tests/it/licenses.rs` が作る。
    pub const NOTICES: &str = "LICENSES-THIRD-PARTY.txt";
}

/// 本文の木。
pub mod text {
    /// 違いを行ごとに求める行の数の、両側を合わせた上限。1 行ごとに数十バイトを使うので、改行ばかりの大きな本文では求めない。
    pub const MAX_DIFFERENCE_LINES: usize = 4_000_000;
    /// 1 つの piece の最大のバイト数。行の位置はこの範囲を数えて求めるので、大きいほど木が小さく、行の検索が遅い。
    pub const MAX_PIECE_BYTES: usize = 16 * 1024;
    /// 編集した所の前後の piece を、合わせてこのバイト数以下なら 1 つにまとめる。続けて打っても木が太らない。
    pub const MERGE_PIECE_BYTES: usize = 1024;
    /// 画面の 1 段にかかる一致を探すときに、段の前後から読む量。
    pub const MATCH_CONTEXT_BYTES: usize = 1024;
    /// 本文を流し読みするときの 1 回分。
    pub const SCAN_WINDOW_BYTES: usize = 64 * 1024;
    /// 単語の境界を探すときに、辞書へ一度に渡すバイト数。
    pub const WORD_WINDOW_BYTES: usize = 4 * 1024;
    /// 1 つの単語として扱う長さの上限。1 行だけの巨大なデータでも、1 打鍵で全体を調べない。
    pub const WORD_MAX_BYTES: usize = 1024 * 1024;
    /// 1 度の編集がこの数以下なら 1 つずつ木に当てる。多ければつないで 1 つにし、木を細切れにしない。
    pub const SPLICE_MAX_EDITS: usize = 256;
    /// まとめるときも、これより離れた所の間の本文は写さない。
    pub const SPLICE_MAX_GAP: usize = 4 * 1024;
    /// 変更の記録の件数。超えると古い半分を捨てる。
    pub const CHANGE_LOG_MAX_ENTRIES: usize = 2000;
    /// 記録に残す、置き換えた所の数の合計。1 か所で 80 バイトほど使う。
    pub const CHANGE_LOG_MAX_CHANGES: usize = 100_000;
}

/// ファイルを裏で調べる。
pub mod search {
    use std::time::Duration;

    /// これより大きいファイルは調べない。
    pub const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;
    /// これより大きい `.gitignore` は読まない。
    pub const MAX_IGNORE_FILE_BYTES: u64 = 1024 * 1024;
    pub const MAX_MATCHES: usize = 10_000;
    pub const MAX_PROJECT_FILES: usize = 100_000;
    /// 一覧に見せる 1 行のバイト数。
    pub const LINE_BYTES: usize = 400;
    /// 置き換えを尋ねるときに、前と後の文字をそれぞれ何文字まで見せるか。答え方が切れないようにする。
    pub const ASKED_CHARS: usize = 30;
    /// 一覧の行が本文で動いていたとき、前後に何行まで探すか。
    pub const NEARBY: usize = 200;
    /// 文字のファイルかどうかを見る量。
    pub const BINARY_HEAD_BYTES: u64 = 8 * 1024;
    /// まとめて知らせる数と間隔。
    pub const BATCH_FILES: usize = 5000;
    pub const BATCH_TIME: Duration = Duration::from_millis(50);
    /// 同時に読むファイルの数の上限。編集を遅らせないため、すべての CPU は使わない。
    pub const MAX_WORKERS: usize = 6;
    /// 調べるスレッド 1 つあたり、先に用意しておくファイルの数。
    pub const QUEUE_PER_WORKER: usize = 4;
    /// 中を見ないフォルダ。
    pub const SKIPPED_DIRS: &[&str] = &[".git", ".svn", ".hg", ".bzr", ".jj", "node_modules"];
}

/// 一覧のバッファ。
pub mod listing {
    /// ミニバッファに一度に出す候補の上限。
    pub const CANDIDATE_MAX: usize = 300;
    /// `occur` が並べる行の上限。
    pub const OCCUR_MAX_LINES: usize = 10_000;
    /// 1 行に見せるバイト数の上限。改行の無い巨大な行を写し取らないため。
    pub const LINE_BYTES: usize = 1000;
    /// `consult-line` が一度に出す候補の上限。
    pub const CONSULT_MAX_LINES: usize = 300;
    /// バッファの一覧の、名前の列の幅。
    pub const NAME_COLUMNS: usize = 40;
    /// コマンドの一覧の、キーと名前の欄の幅の上限。
    pub const APROPOS_KEY_COLUMNS: usize = 20;
    pub const APROPOS_NAME_COLUMNS: usize = 40;
}

/// 2 つの本文の比較。
pub mod compare {
    /// これより長い行は、行の中の違いを求めない。変わった行の印だけを付ける。
    pub const MAX_LINE_CHARS: usize = 2000;
    /// 行の中の違う所の間に、同じ文字がこれだけ続いていなければ、まとめて違う所とする。
    pub const MIN_COMMON_CHARS: usize = 3;
    /// 似た行の組を探す、行の数の積の上限。超えたら順番どおりに組む。
    pub const MAX_PAIRING_CELLS: usize = 40_000;
    /// これより長い行があれば、似た行の組を探さず、順番どおりに組む。
    pub const MAX_PAIRING_CHARS: usize = 10_000;
    /// 組を探す手間 (比べる組ごとの、旧の文字数 ÷ 64 × 新の文字数の合計) の上限。
    pub const MAX_PAIRING_COST: usize = 20_000_000;
    /// これより似ていれば、同じ行が書き換わったものと見なす。
    pub const PAIRING_THRESHOLD: f32 = 0.45;
    /// フォルダの比較で、片側から並べるファイルの上限。
    pub const MAX_FOLDER_FILES: usize = 50_000;
    /// これより大きい本文は比べない。
    pub const MAX_BYTES: usize = 50 * 1024 * 1024;
    /// ファイルの中身を比べるとき、1 度に読む量。
    pub const READ_BYTES: usize = 16 * 1024;
}

/// 電卓。
pub mod calc {
    /// 式の長さと、括弧の深さの上限。貼り付けた文章や、括弧だけの列で固まらないため。
    pub const EXPRESSION_MAX_CHARS: usize = 500;
    pub const MAX_NESTING: usize = 64;
    /// カーソルの所の式を探す範囲 (前後それぞれの文字の数) と、その中の語の上限。
    pub const EXTRACT_CHARS: usize = 120;
    pub const EXTRACT_MAX_WORDS: usize = 24;
    /// 素因数を探す数の上限。2^21 までで割るので、すぐ終わる。
    pub const MAX_FACTORIZED: i64 = 1 << 42;
    /// 二項係数を掛けて求める回数の上限。
    pub const BINOMIAL_MAX_STEPS: i64 = 20_000;
    /// 正確に足す 1 つの数の桁の上限。約分の手間が、桁の数の 2 乗で増えるため。
    pub const EXACT_MAX_DIGITS: usize = 1000;
    /// 正確な和の分子と分母の上限 (2 進の桁)。10 進で約 3,000 桁。
    pub const EXACT_SUM_MAX_BITS: usize = 10_000;
    /// 小数を分数に書き直すときの、分母の上限。
    pub const FRACTION_MAX_DENOMINATOR: f64 = 100_000.;
    /// 連分数に開く項の数。これより先は、倍精度の誤差しか出ない。
    pub const CONTINUED_TERMS: usize = 12;
    /// 閉じた形を探すときの、分母の上限、許すずれ、見せる数。
    pub const CLOSED_FORM_MAX_DENOMINATOR: f64 = 60.;
    pub const CLOSED_FORM_TOLERANCE: f64 = 1e-9;
    pub const CLOSED_FORMS_SHOWN: usize = 3;
    /// 1 度に作る乱数の数と、小数の桁の上限。
    pub const MAX_RANDOM_COUNT: i64 = 1000;
    pub const RANDOM_MAX_DECIMALS: usize = 10;
    /// 初めに尋ねるときの乱数の範囲。
    pub const RANDOM_RANGE: &str = "1..100";
    /// 原稿用紙 1 枚の字数と、1 分に読む量。
    pub const CHARS_PER_SHEET: usize = 400;
    pub const CHARS_PER_MINUTE: usize = 400;
    pub const WORDS_PER_MINUTE: usize = 200;
    /// 消費税の率 (%)。
    pub const TAX_PERCENT: f64 = 10.;
}

/// 配色。
pub mod style {
    /// 本文の文字と地の明るさの比の下限。これより埋もれる色は使わない。
    pub const MIN_CONTRAST: f32 = 3.;
    /// 足した所、消した所、変えた所の色。配色に書いていないときに使う。暗い地と明るい地のもの。
    pub const ADDED: [u32; 2] = [0x8CC2_65FF, 0x2F7A_33FF];
    pub const REMOVED: [u32; 2] = [0xE67E_80FF, 0xB935_3EFF];
    pub const MODIFIED: [u32; 2] = [0xD9A8_5BFF, 0x8A5A_00FF];
    /// 足した行、消した行、変えた行の地に重ねる色と濃さ。暗い地と明るい地のもの。文字が読める限り濃くする。
    pub const ADDED_LINE: [u32; 2] = [0x4ADE_8033, 0x22C5_5E4D];
    pub const REMOVED_LINE: [u32; 2] = [0xF871_7147, 0xEF44_443D];
    pub const MODIFIED_LINE: [u32; 2] = [0xFACC_152E, 0xFFD6_0052];
    /// 変えた行の中の、違う文字の地に、さらに重ねるもの。暗い地の文字は明るいので、地を暗くする。
    pub const MODIFIED_TEXT: [u32; 2] = [0x0000_0059, 0xFFAA_004D];
    /// 1 色だけの配色で、変わった行の地に文字の色を重ねる濃さ。
    pub const CRT_LINE: f32 = 0.2;
    /// 相手にだけ行がある所の地に、行番号の色を重ねる濃さ。
    pub const FILLER: f32 = 0.12;
    /// コードの地に、文字の色を重ねる濃さ。
    pub const CODE_GROUND: f32 = 0.07;
    /// 文書の区切りの線に使う、行番号の色の濃さ。
    pub const LINE: f32 = 0.5;
    /// マクロを記録している間のモードラインの、地と文字。どの配色でも赤くする。
    pub const RECORDING: [u32; 2] = [0xD32F_2FFF, 0xFFFF_FFFF];
}

/// git。
pub mod git {
    use std::time::Duration;

    /// git から受け取る出力の上限。
    pub const OUTPUT_MAX: usize = 16 * 1024 * 1024;
    /// 差分で、変わった所の前後に見せる行の数。
    pub const DIFF_CONTEXT: usize = 3;
    /// サイドバーに並べる、変わったファイルとコミットの数。
    pub const CHANGES_MAX: usize = 1000;
    pub const LOG_COUNT: usize = 200;
    /// 見るだけの操作を待つ時間。
    pub const READ_TIMEOUT: Duration = Duration::from_secs(60);
    /// ブランチの名前が長ければ、ここで切って見せる。
    pub const LABEL_CHARS: usize = 24;
    pub const SHORT_ID_CHARS: usize = 7;
    /// `HEAD` は短い 1 行なので、これより大きいものは読まない。
    pub const HEAD_MAX_BYTES: u64 = 4096;
    /// 信頼していない保管庫の設定が、これより大きければ読まない。
    pub const CONFIG_MAX_BYTES: u64 = 1024 * 1024;
    /// ほかの保管庫の中身を借りている保管庫を、たどる深さ。
    pub const BORROW_DEPTH: usize = 5;
}

/// クリップボード。
pub mod clipboard {
    use std::time::Duration;

    /// ほかのアプリが開いているとき、やり直す回数と間隔。
    pub const ATTEMPTS: u32 = 10;
    pub const RETRY_PAUSE: Duration = Duration::from_millis(20);
    /// 貼り付けるとき、前に写したアプリの応答を待つ上限。画面が止まるので、長くしない。
    pub const READ_LIMIT: Duration = Duration::from_secs(2);
    /// 終わるとき、書き終えるのを待つ上限。
    pub const FINISH_LIMIT: Duration = Duration::from_secs(2);
}

/// 子プロセス。
pub mod process {
    use std::time::Duration;

    /// 出力を 1 度に読む量。
    pub const READ_CHUNK: usize = 64 * 1024;
    /// 子が終わってからも出力が閉じないとき、次の出力を待つ時間と、待つ時間の合計。
    pub const PIPE_GRACE: Duration = Duration::from_millis(500);
    pub const PIPE_PATIENCE: Duration = Duration::from_secs(5);
    /// 子が終わってから受け取る量の上限。子が書いたものは、管と読む側に入る分しか残っていない。
    /// Linux の管は、子が 1 つ 1 MB まで広げられる (新しい `cat` はそうする)。2 つの流れの分に、ゆとりを足す。
    pub const PIPE_BYTES: usize = 4 * 1024 * 1024;
    /// 流れてくる出力を編集器に渡す間隔と、1 度に渡す量の目安。
    /// 掛けた値が速さの上限になる。これより速く書く子は待たせるので、溜まり続けることが無い。
    pub const BATCH: Duration = Duration::from_millis(30);
    pub const BATCH_BYTES: usize = 256 * 1024;
}

/// サイドバーで話すエージェント。
pub mod agent {
    use std::time::Duration;

    /// 初めに使うエージェントの名前。
    pub const DEFAULT: &str = "Claude";
    /// 書き換えの、変わった所の前後に見せる行の数。
    pub const DIFF_CONTEXT: usize = 2;
    /// 畳んでいるときに見せる、書き換えの行の数。
    pub const CLOSED_DIFF_LINES: usize = 12;
    /// 開いても、これより長い出力と書き換えは、残りを省く。
    pub const OPEN_LINES: usize = 500;
    /// 書き換えと道具の出力の、1 行に見せる長さ。
    pub const LINE_CHARS: usize = 500;
    /// 1 行の長さの上限。画像の付いた知らせが、1 行で届くことがある。
    pub const LINE_MAX_BYTES: usize = 64 * 1024 * 1024;
    /// 送ったのにまだ読まれていない量の上限。これを越えたら、相手は読むのをやめたと見なす。
    pub const UNREAD_MAX_BYTES: usize = 64 * 1024 * 1024;
    /// 起こせなかった理由として見せる、エラー出力の終わりの量。
    pub const ERRORS_KEPT: usize = 2 * 1024;
    /// 番の終わりに名前を並べる、変えたファイルの数。
    pub const EDITED_MAX: usize = 10;
    /// 同時に動かすエージェントのプロセスの数。越えるなら、手の空いた会話を休ませる。
    pub const RUNNING_MAX: usize = 4;
    /// 開いておける会話の数。休んでいるものも数える。
    pub const TALKS_MAX: usize = 16;
    /// 一覧に並べる過去の会話の数。
    pub const PAST_MAX: usize = 500;
    /// 見せる題の長さ。
    pub const TITLE_CHARS: usize = 80;
    /// エージェントのプログラムを取り寄せているかもしれないと伝えるまでの時間。
    pub const SLOW_START: Duration = Duration::from_secs(5);
    /// 依頼を書く所の高さ。会話と合わせた高さに対する割合。
    pub const COMPOSER_SHARE: f32 = 0.22;
}

/// シェルと AI の CLI。
pub mod shell {
    use std::time::Duration;

    /// 1 行で実行できるコマンドの長さ。`cmd.exe` の上限より少し短い。
    pub const COMMAND_MAX_CHARS: usize = 8000;
    /// 1 度だけ動かしたプログラムから受け取る出力の上限。残りは捨てる。
    pub const OUTPUT_MAX: usize = 1024 * 1024;
    /// エコー行に出す出力の長さ。長ければバッファに出す。
    pub const ECHO_MAX_CHARS: usize = 200;
    /// 待っている間、経った秒数を出し直す間隔。
    pub const TICK: Duration = Duration::from_secs(1);
    /// 待つ時間 (秒) の既定と上限。AI は答えるまでが長い。
    pub const TIMEOUT: usize = 60;
    pub const AGENT_TIMEOUT: usize = 300;
    pub const TIMEOUT_MAX: usize = 3600;
    /// これより長い文字を AI へ送る前に確かめる。設定で変えられる上限も。
    pub const CONFIRM_CHARS: usize = 20_000;
    pub const CONFIRM_CHARS_MAX: usize = 1_000_000;
    /// 対話のシェルが覚えておく入力の数。
    pub const HISTORY_MAX: usize = 200;
    /// 対話するシェルの出力を残しておく量。倍を越えたら、古い方をここまで減らす。
    pub const KEEP_BYTES: usize = 8 * 1024 * 1024;
    /// 書き直しに備えて覚えておく、終わっていない行の長さ。これより前は、もう書き直されないとみなす。
    pub const LINE_MAX_BYTES: usize = 64 * 1024;
}

/// 色分け。
pub mod syntax {
    /// これより大きい本文には色を付けない。構文木は、本文の 20〜55 倍のメモリを使う (実測)。
    pub const MAX_BYTES: usize = 2 * 1024 * 1024;
    /// 構文木を残しておく、本文の大きさの合計。超えたら、しばらく触っていないものから捨てる。
    pub const KEEP_BYTES: usize = 1024 * 1024;
    /// 見えている範囲の前後に、余分に色を求める量。少し送っただけでは求め直さない。
    pub const MARGIN_BYTES: usize = 16 * 1024;
    /// 1 回の問い合わせで同時に追う候補の数。
    pub const MATCH_LIMIT: u32 = 256;
    /// 本文の中の別の言語 (HTML の `<script>` など) は、色を求めるたびに解析する。1 か所がこれより大きければ色を付けない。
    pub const INNER_BYTES: usize = 64 * 1024;
    /// Vue と Svelte の、`{…}` の長さの上限。閉じ忘れた `{` が、後ろの全部を式にしないように。
    pub const EXPRESSION_BYTES: usize = 16 * 1024;
    /// 閉じていない `{` がこれだけあったら、後ろの式は探さない。探すたびに上限まで読むため。
    pub const UNCLOSED_MAX: usize = 256;
    /// これより大きい本文からは、行だけで分かる見出しも求めない。
    pub const OUTLINE_BYTES: usize = 32 * 1024 * 1024;
    /// 見出しを探して読み進む間に、取り消しを確かめる間隔。
    pub const STEPS_BETWEEN_CHECKS: usize = 4096;
    /// 1 つの本文から取る見出しの数と、名前の長さ。
    pub const OUTLINE_MAX: usize = 5000;
    pub const OUTLINE_NAME_CHARS: usize = 100;
}

/// gpui が打鍵に付ける名前のうち、OS で違うもの。
pub mod keys {
    pub struct KeyNames {
        /// 「変換」。
        pub convert: &'static [&'static str],
        /// 「半角/全角」。
        pub width: &'static [&'static str],
        /// 日本語の配列で、打った文字が付いていなければ「半角/全角」であるもの。
        pub width_if_silent: &'static [&'static str],
    }
    /// gpui が捨てるので、`platform` が別の番号に替えて渡す。
    pub const WINDOWS: KeyNames = KeyNames { convert: &["f24"], width: &["f23"], width_if_silent: &[] };
    /// X11 のキーの名前を小文字にしたもの。「半角/全角」は US 配列の `` ` `` と同じ場所にあり、gpui はその文字の名前で渡す。
    pub const LINUX: KeyNames = KeyNames {
        convert: &["henkan_mode", "henkan"],
        width: &["zenkaku_hankaku", "zenkaku", "hankaku", "kanji"],
        width_if_silent: &["`", "~"],
    };
    /// 「英数」と「かな」は、OS が受け取る。
    pub const MACOS: KeyNames = KeyNames { convert: &[], width: &[], width_if_silent: &[] };
    /// 日本語の配列の名前の頭 (Linux)。
    pub const JAPANESE_LAYOUT: &str = "Japanese";
}

/// Mozc のユーザー辞書。上限は Mozc のもの。
pub mod lexicon {
    /// よみ、語、コメントのそれぞれの長さ。
    pub const MAX_BYTES: usize = 300;
    pub const MAX_DICTIONARIES: usize = 100;
    /// 1 つの辞書の語の数。
    pub const MAX_WORDS: usize = 1_000_000;
    /// 取り込むファイルの大きさの上限。
    pub const MAX_IMPORT_BYTES: u64 = 32 * 1024 * 1024;
    /// 辞書のファイルの大きさの上限。語の数の上限まで登録しても、ふつうは届かない。
    pub const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;
    /// 一覧の列の幅。よみ、語、品詞、辞書の名前。
    pub const COLUMNS: [usize; 4] = [20, 24, 14, 14];
}

/// ローマ字とひらがなで、漢字かな交じりの文を探す。
pub mod migemo {
    use std::time::Duration;

    /// 読む問いの長さ (文字)。
    pub const MAX_QUERY: usize = 32;
    /// 読み方の数の上限。`nn` のように、2 通りに読める所で倍になる。
    pub const MAX_READINGS: usize = 4;
    /// 変換の候補を引く、読みの短いほうの限り (文字)。1 文字では候補が多すぎる。
    pub const MIN_KANA: usize = 2;
    /// 探す言葉の数の上限。
    pub const MAX_NEEDLES: usize = 400;
    /// 候補を引く文節の数と、1 つの文節の候補の数。
    pub const MAX_SEGMENTS: usize = 4;
    pub const MAX_CANDIDATES: usize = 10;
    pub const MAX_CANDIDATE_CHARS: usize = 64;
    /// これより長い本文 (バイト) では、ふつうに探す。
    pub const MAX_TEXT: usize = 3_000_000;
    /// 覚えておく答えの数。
    pub const MEMORY: usize = 200;
    /// ひらがなで探すとき、候補を待って動かずにいる時間。
    pub const PATIENCE: Duration = Duration::from_millis(800);
    /// 使わない変換エンジンを残しておく時間。
    pub const IDLE: Duration = Duration::from_secs(60);
    /// 続けてこの回数だけ失敗したら、もう引かない。
    pub const MAX_FAILURES: usize = 3;
    /// 前に落ちたときの残りとみなす、フォルダの古さ。
    pub const STALE: Duration = Duration::from_secs(24 * 60 * 60);
}

/// 印刷と PDF。
pub mod paper {
    use std::time::Duration;

    /// これより大きい本文は、紙に出さない。A4 で 2,000 枚ほどになる。
    pub const MAX_BYTES: usize = 8 * 1024 * 1024;
    /// 1 つのページに書き込む絵の、中身の大きさの合計の上限。
    pub const MAX_PICTURES_BYTES: usize = 64 * 1024 * 1024;
    /// 紙に使う配色。白い地に、読める濃さの色が付くもの。
    pub const THEME: &str = "classic";
    /// 図の書体と文字の大きさ (px)。
    pub const FONT: &str = "BIZ UDPGothic";
    pub const FONT_SIZE: f32 = 12.;
    /// 余白の既定と上限 (mm)。
    pub const MARGIN: usize = 15;
    pub const MARGIN_MAX: usize = 50;
    /// 題とページの番号を入れるときの、上と下の余白の下限 (mm)。
    pub const HEADER_MARGIN: f32 = 12.;
    /// ブラウザが PDF を作るのを待つ時間。
    pub const TIMEOUT: Duration = Duration::from_secs(60);
    /// 印刷のために開いたページは、ブラウザが読み終える時が分からない。次に使うときに、これより古いものを消す。
    pub const KEPT: Duration = Duration::from_secs(60 * 60);
    /// 表の 1 つの列に、折らずに残す幅 (半角の数)。これより短いものは、折らない。
    pub const COLUMN: usize = 18;
    /// 表のすべての列を合わせて、折らずに残す幅。余白が標準なら、いちばん狭い紙 (A5 の縦) にも収まる。
    pub const COLUMNS: usize = 48;
}
