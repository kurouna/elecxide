use std::path::PathBuf;

use text::LineEnding;

/// OS と起動のしかたで決まり、動いている間は変わらないこと。
#[derive(Clone, Debug)]
pub struct Environment {
    pub home: PathBuf,
    pub current_dir: PathBuf,
    /// 設定のフォルダ。
    pub config_dir: PathBuf,
    /// 改行の無いファイルと新しいファイルの改行。
    pub line_ending: LineEnding,
    /// ファイル名の大文字と小文字を区別しない。
    pub ignore_path_case: bool,
    /// 入っている書体。画面ができてから届く。
    pub fonts: Vec<String>,
}
