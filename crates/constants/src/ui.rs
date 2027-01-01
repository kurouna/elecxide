//! 描画。長さはピクセル。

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
pub const MACOS_FONTS: Fonts =
    Fonts { bars: &[".SystemUIFont", "Helvetica Neue", "Hiragino Sans"], mono: &["Menlo", "Hiragino Sans"] };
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
