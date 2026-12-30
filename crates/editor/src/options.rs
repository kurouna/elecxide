use std::path::PathBuf;

use constants::editing::DATETIME_FORMAT;
use text::LineEnding;

/// 編集の振る舞いを決める設定。既定値は elecxzy に合わせる。
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub tab_width: usize,
    /// 段落を折る桁。
    pub wrap_column: usize,
    pub max_undo: usize,
    pub kill_ring_max: usize,
    pub case_sensitive_search: bool,
    pub clipboard_integration: bool,
    pub electric_pair: bool,
    pub electric_indent: bool,
    /// 打っている行が `wrap_column` を越えたら折る。
    pub auto_fill: bool,
    /// 選択が無いときの `C-w` で、前の単語を消す。
    pub kill_region_dwim: bool,
    /// 切り取った文字から、切り取り始めた桁ぶんの字下げを除く。
    pub kill_ring_deindent: bool,
    pub line_numbers: bool,
    /// 長い行を折り返して見せる。
    pub line_wrapping: bool,
    pub highlight_line: bool,
    pub show_paren: bool,
    /// 構文に色を付ける。
    pub font_lock: bool,
    pub datetime_format: String,
    /// ファイルを開き直したら、前にいた位置から始める。
    pub save_place: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            tab_width: 4,
            wrap_column: 70,
            max_undo: 100,
            kill_ring_max: 60,
            case_sensitive_search: false,
            clipboard_integration: true,
            electric_pair: false,
            electric_indent: false,
            auto_fill: false,
            kill_region_dwim: false,
            kill_ring_deindent: false,
            line_numbers: false,
            line_wrapping: false,
            highlight_line: false,
            show_paren: true,
            font_lock: true,
            datetime_format: DATETIME_FORMAT.into(),
            save_place: true,
        }
    }
}

/// OS と起動のしかたで決まり、動いている間は変わらないこと。
#[derive(Clone, Debug)]
pub struct Environment {
    pub home: PathBuf,
    pub current_dir: PathBuf,
    /// 改行の無いファイルと新しいファイルの改行。
    pub line_ending: LineEnding,
    /// ファイル名の大文字と小文字を区別しない。
    pub ignore_path_case: bool,
}
