//! 調整値と上限。数値はここに名前と理由を付けて置き、ほかのクレートには直書きしない。
//! (利用者が変えられる設定の既定値は `settings` が持つ)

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

/// 編集の履歴とリング。
pub mod editing {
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
}

/// 画面。
pub mod display {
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
    /// 問いがどれだけ長くても、入力欄に残す幅。数字の幅で数える。
    pub const LEAST_FIELD: f32 = 8.;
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
    /// 変わった行の地に、上の色を重ねる濃さ。暗い地と明るい地のもの。
    pub const CHANGED_LINE: [f32; 2] = [0.16, 0.13];
    /// 変わった行の中の、違う文字の地。
    pub const CHANGED_TEXT: [f32; 2] = [0.31, 0.3];
    /// 相手にだけ行がある所の地に、行番号の色を重ねる濃さ。
    pub const FILLER: f32 = 0.12;
    /// コードの地に、文字の色を重ねる濃さ。
    pub const CODE_GROUND: f32 = 0.07;
    /// 文書の区切りの線に使う、行番号の色の濃さ。
    pub const LINE: f32 = 0.5;
    /// マクロを記録している間のモードラインの、地と文字。どの配色でも赤くする。
    pub const RECORDING: [u32; 2] = [0xD32F_2FFF, 0xFFFF_FFFF];
}

/// 描画。長さはピクセル。
pub mod ui {
    /// 幅を覚えておく文字の数。日本語の文書でよく使う字が収まる。
    pub const ADVANCE_CACHE_MAX: usize = 16 * 1024;
    /// 通知領域のアイコンのメニューと、初めて隠したときの知らせ。
    pub const TRAY_SHOW: &str = "Show elecxide";
    pub const TRAY_QUIT: &str = "Quit elecxide";
    /// シャットダウンを断るわけ。OS の画面に出る。
    pub const UNSAVED: &str = "There are unsaved files.";
    pub const TRAY_NOTICE: &str = "Still running in the notification area.\nRight-click the icon to quit.";
    pub const WINDOW_TITLE: &str = super::APP_NAME;
    pub const WINDOW_SIZE: (f32, f32) = (1000., 750.);
    /// 覚えておいた大きさがこれより小さければ、ここまで広げて開く。
    pub const WINDOW_MIN: (f32, f32) = (300., 200.);
    /// 文字の大きさに対する行の高さ。
    pub const LINE_HEIGHT: f32 = 1.5;
    /// 本文の標準の書体。elecxzy と同じ並び。`monospace` は OS の等幅の書体 (`mono`) のこと。
    pub const TEXT_FONTS: [&str; 7] =
        ["JetBrains Mono", "Noto Sans JP", "BIZ UDGothic", "Meiryo", "Yu Gothic", "Consolas", "monospace"];
    /// 設定によらない書体。先にあるものを使い、無い文字は後のもので補う。OS に合うものは `platform` が選ぶ。
    pub struct Fonts {
        /// 帯 (モードラインとタブ)。
        pub bars: &'static [&'static str],
        /// ミニバッファ、エコー行、サイドバーの一覧。本文の書体に無い文字にも使う。
        pub mono: &'static [&'static str],
    }
    pub const WINDOWS_FONTS: Fonts = Fonts {
        bars: &["Segoe UI", "Yu Gothic UI", "Meiryo UI"],
        mono: &["Consolas", "BIZ UDGothic", "MS Gothic"],
    };
    pub const MACOS_FONTS: Fonts = Fonts {
        bars: &[".SystemUIFont", "Helvetica Neue", "Hiragino Sans"],
        mono: &["Menlo", "Hiragino Sans"],
    };
    pub const LINUX_FONTS: Fonts = Fonts {
        bars: &[".SystemUIFont", "Noto Sans", "DejaVu Sans", "Noto Sans CJK JP"],
        // 等幅の書体を 1 つも入れていない PC では、同梱のもので出す
        mono: &["DejaVu Sans Mono", "Noto Sans Mono CJK JP", "JetBrains Mono"],
    };
    /// 帯 (モードラインとタブ) の文字の大きさと行の高さ、帯の高さ。elecxzy と同じく、本文の書体と大きさを替えても変えない。
    pub const BAR_FONT_SIZE: f32 = 12.;
    pub const BAR_LINE_HEIGHT: f32 = 18.;
    pub const MODE_LINE_HEIGHT: f32 = 28.;
    /// モードラインの左右の余白。
    pub const MODE_LINE_MARGIN: f32 = 12.;
    pub const TAB_BAR_HEIGHT: f32 = 34.;
    /// タブの題の左の余白。
    pub const TAB_MARGIN: f32 = 12.;
    /// 見えていないタブがある印の幅。
    pub const TAB_MARK_WIDTH: f32 = 20.;
    /// ミニバッファとエコー行の文字の大きさと行の高さ、いちばん下の行の高さ。これも本文に引かれない。
    pub const FIELD_FONT_SIZE: f32 = 14.;
    pub const FIELD_LINE_HEIGHT: f32 = 21.;
    pub const BOTTOM_HEIGHT: f32 = 28.;
    pub const BOTTOM_MARGIN: f32 = 8.;
    /// サイドバーの一覧の文字の大きさと行の高さと、左の余白。これも本文に引かれない。
    pub const LIST_FONT_SIZE: f32 = 12.;
    pub const LIST_LINE_HEIGHT: f32 = 22.;
    pub const LIST_MARGIN: f32 = 12.;
    /// サイドバーの一覧の、選んだ行とポインタのある行の地。左右と上下に空ける幅と、角の丸み。
    pub const PILL_INSET: f32 = 6.;
    pub const PILL_GAP: f32 = 1.;
    pub const PILL_RADIUS: f32 = 5.;
    /// 文字の色を地に重ねる濃さ。ポインタのある行、見出しの帯、件数を囲む所、打っていない一覧で選んである行の縁。
    pub const HOVER: f32 = 0.07;
    pub const SECTION: f32 = 0.06;
    pub const SHADE: f32 = 0.14;
    pub const EDGE: f32 = 0.2;
    /// 件数を囲む所の、文字の両側の余白と高さ。
    pub const COUNT_PADDING: f32 = 4.;
    pub const COUNT_HEIGHT: f32 = 15.;
    /// ファイルの種類の絵の大きさと、名前との間。
    pub const ICON_SIZE: f32 = 13.;
    pub const ICON_GAP: f32 = 4.;
    /// サイドバーの一覧のつまみの太さ。
    pub const LIST_THUMB_WIDTH: f32 = 4.;
    /// 本文の左の余白と、上下の余白。どちらも字の大きさによらない。
    pub const TEXT_MARGIN: f32 = 5.;
    pub const TEXT_EDGE: f32 = 5.;
    pub const CURSOR_WIDTH: f32 = 2.;
    /// 選んでいないペインのカーソルの濃さ。
    pub const FAINT: f32 = 0.35;
    /// モードラインの、無くても困らない文字の濃さ。
    pub const QUIET: f32 = 0.7;
    /// モードラインの印の、両側の余白と角の丸み。
    pub const BADGE_PADDING: f32 = 3.;
    pub const BADGE_RADIUS: f32 = 3.;
    /// スクロールバーのつまみの、両側の余白。
    pub const THUMB_INSET: f32 = 3.;
    /// 巨大なファイルでもつかめる大きさ。
    pub const MIN_THUMB_HEIGHT: f32 = 24.;
    pub const PADDING: f32 = 6.;
    /// 行の全体を見せる所の枠に空けておく高さ。段の数で数える。
    pub const EXPANSION_FRAME: f32 = 1.;
    /// 行の全体を見せる所の、左右に空ける幅。数字の幅で数える。
    pub const EXPANSION_MARGIN: f32 = 6.;
    /// 数字 1 つの幅に入り得るバイト数。細い文字が並んでも足りる。
    pub const EXPANSION_BYTES: usize = 8;
    /// 今の画面に無い絵を取っておく画素の数。1 画素は 4 バイト。
    pub const SPARE_PIXELS: u64 = 8_000_000;
    pub const BORDER: f32 = 1.;
    /// 境目をつかめる幅の半分。
    pub const BORDER_GRIP: f32 = 4.;
    /// タブの題の幅の範囲。長い題は途中で切る。
    pub const TAB_TITLE_WIDTH: (f32, f32) = (48., 220.);
    /// 候補の幅の下限。
    pub const MIN_POPUP_WIDTH: f32 = 120.;
}

/// カーソルの点滅と演出。
pub mod effects {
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
}

/// ファイル。
pub mod files {
    /// 設定のフォルダにある、使う人のファイル。
    pub const CONFIG: &str = "config.json";
    pub const COLOR_CONFIG: &str = "color-config.json";
    pub const KEYBINDS: &str = "keybinds.json";
    /// 裏で起きたことを尋ねるのは、打つのがこれだけ止まってから。打ちかけの文字が答えになってしまわない。
    pub const QUESTION_PAUSE: Duration = Duration::from_millis(1000);
    use std::time::Duration;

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
        "shift_jis",
        "euc-jp",
        "iso-2022-jp",
        "windows-1252",
    ];
    /// 1 つのパスでたどるリンクの数。輪になっていれば、どこにも着かない。
    pub const MAX_LINKS: usize = 16;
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

/// プラグイン。どれも、壊れたものや悪意のあるものが、編集器の時間とメモリを使い切らないための上限。
pub mod plugin {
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
}

/// 書式のある文書。
pub mod preview {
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

/// 変換エンジン。
pub mod input_method {
    use std::time::Duration;

    /// モードラインに出す、日本語が打てる状態とそうでない状態。
    pub const JAPANESE: &str = "あ";
    pub const LATIN: &str = "A";

    /// 変換エンジンの実行ファイル。拡張子は OS ごとに付ける。
    pub const HELPER: &str = "mozc_emacs_helper";
    /// 学習と辞書を置くフォルダの名前。本家の helper は、設定の場所の下の、この名前のものを使う。
    pub const PROFILE_DIR: &str = "mozc";
    /// 言われたフォルダを使っていれば、そこにあるもの。学習と、mozc_server とつなぐ鍵。
    pub const MADE: [&str; 2] = ["segment.db", ".session.ipc"];
    /// 切り替えを頼めない OS で、切り替えようとしたとき。
    pub const OS_KEEPS: &str = "Use the system's own key to switch its input method";
    /// 同梱するフォルダ。配るときは実行ファイルの隣、リポジトリの中では `SOURCE_DIR`。
    pub const BUNDLED_DIR: &str = "mozc";
    pub const SOURCE_DIR: &str = "vendor/mozc";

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

/// 翻訳。
pub mod translate {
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
