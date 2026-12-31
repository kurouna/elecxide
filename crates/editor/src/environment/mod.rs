//! 動いている間は変わらないことと、それで決まるパスの読み方。

pub(crate) mod paths;

use std::path::PathBuf;

use text::LineEnding;

/// OS と起動のしかたで決まり、動いている間は変わらないこと。
#[derive(Clone, Debug)]
pub struct Environment {
    pub home: PathBuf,
    /// 起動したフォルダ。使うのは、設定を見る `Editor::current_dir`。
    pub current_dir: PathBuf,
    /// 設定のフォルダ。
    pub config_dir: PathBuf,
    /// 同梱している Mozc の helper。無い OS もある。
    pub mozc: Option<PathBuf>,
    /// 使っているものの、権利の表記のファイル。
    pub notices: Option<PathBuf>,
    /// ウィンドウを隠しても、アイコンから出せる OS か。
    pub has_tray: bool,
    /// 改行の無いファイルと新しいファイルの改行。
    pub line_ending: LineEnding,
    /// ファイル名の大文字と小文字を区別しない。
    pub ignore_path_case: bool,
    /// 入っている書体。画面ができてから届く。
    pub fonts: Vec<String>,
}
