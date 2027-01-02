use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use constants::editing::{AUTO_SAVE_MINUTES, DATETIME_FORMAT};
use constants::shell::{AGENT_TIMEOUT, CONFIRM_CHARS, TIMEOUT};
use serde_json::{Map, Value};
use style::Theme;

use crate::table::Setting;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMethod {
    /// OS の IME。
    #[default]
    Os,
    Mozc,
}

/// 日本語入力の状態を、モードラインに出すか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImeIndicator {
    /// 分かるときだけ出す。
    #[default]
    Auto,
    On,
    Off,
}

/// カーソルの形。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorShape {
    /// 文字の間の縦線。
    #[default]
    Bar,
    /// 文字にかぶせる四角。
    Block,
    /// 文字の下の線。
    Underline,
}

impl CursorShape {
    /// 上書きの間の形。打った文字が置き換わる相手を指し、いつもの形と見分けられる。
    pub fn for_overwrite(self) -> Self {
        if self == Self::Block { Self::Underline } else { Self::Block }
    }
}

/// ブラウン管の見た目を重ねるか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Crt {
    /// 配色に合わせる。
    #[default]
    Auto,
    On,
    Off,
}

/// 紙の大きさ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaperSize {
    A3,
    #[default]
    A4,
    A5,
    Letter,
    Legal,
    Tabloid,
}

impl PaperSize {
    /// 縦に置いたときの、幅と高さ (mm)。
    pub fn millimetres(self) -> (f32, f32) {
        match self {
            Self::A3 => (297., 420.),
            Self::A4 => (210., 297.),
            Self::A5 => (148., 210.),
            Self::Letter => (215.9, 279.4),
            Self::Legal => (215.9, 355.6),
            Self::Tabloid => (279.4, 431.8),
        }
    }
}

/// すべての設定の、今の値。既定値は elecxzy に合わせる。
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    // 見た目
    /// 配色の名前。
    pub theme: String,
    /// 配色ごとの、使う人が替えた色。`color-config.json` の中身。
    pub colors: Map<String, Value>,
    pub font_size: usize,
    /// 先にあるものを使い、無い文字は後のもので補う。`FONTS` と OS のものは、いつもこの後に続く。
    pub fonts: Vec<String>,
    pub line_numbers: bool,
    /// 長い行を折り返して見せる。
    pub line_wrapping: bool,
    pub highlight_line: bool,
    pub show_paren: bool,
    /// ファイルを指定せずに起動したとき、案内を見せる。
    pub show_startup_screen: bool,
    /// 本文の上に、開いているファイルのタブを出す。
    pub show_file_tabs: bool,
    /// 書き換えたファイルを、間をおいて保存する。
    pub auto_save: bool,
    /// 自動で保存する間隔 (分)。
    pub auto_save_interval: usize,
    /// 書き換えていないファイルが外で変わったら、読み直す。
    pub auto_revert_clean: bool,
    /// 前に終えたときのファイルと画面の分け方で始める。
    pub desktop_save: bool,
    /// モードラインに、ファイルのブランチを出す。
    pub show_git_branch: bool,
    /// モードラインに日時を出す。
    pub show_datetime: bool,
    /// 構文に色を付ける。
    pub font_lock: bool,
    pub tab_width: usize,

    // ウィンドウ
    /// コマンドが 1 つのペインを分けるとき、長いほうの辺を分ける。
    pub split_longest: bool,
    /// 閉じても終えず、通知領域のアイコンから出せるようにしておく。
    pub close_to_tray: bool,

    // 編集
    /// 段落を折る桁。
    pub wrap_column: usize,
    pub electric_pair: bool,
    pub electric_indent: bool,
    /// 打っている行が `wrap_column` を越えたら折る。
    pub auto_fill: bool,
    pub completion_preview: bool,
    /// 選択が無いときの `C-w` で、前の単語を消す。
    pub kill_region_dwim: bool,
    /// 切り取った文字から、切り取り始めた桁ぶんの字下げを除く。
    pub kill_ring_deindent: bool,
    pub clipboard_integration: bool,
    pub kill_ring_max: usize,
    pub max_undo: usize,
    pub case_sensitive_search: bool,
    /// ローマ字とひらがなで、漢字かな交じりの文も探す。
    pub migemo_search: bool,
    pub datetime_format: String,

    // ファイル
    /// ファイルを開き直したら、前にいた位置から始める。
    pub save_place: bool,
    /// ファイルの無いバッファで、相対パスの基準にするフォルダ。
    pub current_dir: Option<PathBuf>,
    /// git に設定のコマンドを実行させてよい保管庫。
    pub trusted_repositories: Vec<PathBuf>,

    // PDF
    pub pdf_page_size: PaperSize,
    pub pdf_landscape: bool,
    /// 紙の端から本文までの間 (mm)。
    pub pdf_margin: usize,
    /// 上にファイルの名前、下にページの番号を入れる。
    pub pdf_header_footer: bool,

    // 外のプログラム
    /// 1 度だけ動かすコマンドを待つ時間 (秒)。
    pub shell_timeout: usize,
    /// AI の CLI を起動する行。
    pub claude_command: String,
    pub antigravity_command: String,
    pub codex_command: String,
    pub agent_timeout: usize,
    /// これより長い文字は、送る前に確かめる。0 なら確かめない。
    pub agent_confirm_chars: usize,
    /// サイドバーで話すエージェントの名前。
    pub agent: String,
    /// 使う人が足したエージェントの、名前と起動する行。初めからあるものと同じ名前なら、こちらを使う。
    pub agents: BTreeMap<String, String>,
    /// エージェントに触らせてよいフォルダ。
    pub agent_folders: Vec<PathBuf>,
    /// 別のアプリを使っている間も、問いと終わりを知らせる。
    pub agent_notifications: bool,

    // プラグイン
    pub enable_plugins: bool,
    /// 1 回の実行を待つ時間 (秒)。
    pub plugin_timeout: usize,

    // カーソルと演出
    pub cursor_shape: CursorShape,
    pub smooth_cursor: bool,
    /// カーソルに付いて動く演出の名前。
    pub cursor_vfx: String,
    /// エレニャンの種類。
    pub elenyan_variant: usize,
    pub crt: Crt,

    // 日本語入力
    pub input_method: InputMethod,
    pub ime_indicator: ImeIndicator,
    pub mozc_helper: Option<PathBuf>,
    /// 学習と辞書を置くフォルダ。無ければ、設定のフォルダの中。
    pub mozc_profile: Option<PathBuf>,
    /// 前の文字を、変換の手がかりにするか。
    pub input_context: bool,
}

pub use constants::ui::TEXT_FONTS as FONTS;

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::DEFAULT.into(),
            colors: Map::new(),
            font_size: 14,
            fonts: FONTS.map(str::to_owned).to_vec(),
            line_numbers: false,
            line_wrapping: false,
            highlight_line: false,
            show_paren: true,
            show_startup_screen: true,
            show_file_tabs: false,
            auto_save: true,
            auto_save_interval: AUTO_SAVE_MINUTES,
            auto_revert_clean: true,
            desktop_save: true,
            show_git_branch: true,
            show_datetime: false,
            font_lock: true,
            tab_width: 4,
            split_longest: false,
            close_to_tray: false,
            wrap_column: 70,
            electric_pair: false,
            electric_indent: false,
            auto_fill: false,
            completion_preview: false,
            kill_region_dwim: false,
            kill_ring_deindent: false,
            clipboard_integration: true,
            kill_ring_max: 60,
            max_undo: 100,
            case_sensitive_search: false,
            migemo_search: true,
            datetime_format: DATETIME_FORMAT.into(),
            save_place: true,
            current_dir: None,
            trusted_repositories: Vec::new(),
            pdf_page_size: PaperSize::A4,
            pdf_landscape: false,
            pdf_margin: constants::paper::MARGIN,
            pdf_header_footer: false,
            shell_timeout: TIMEOUT,
            claude_command: "claude -p".into(),
            antigravity_command: "agy".into(),
            codex_command: "codex exec --skip-git-repo-check -".into(),
            agent_timeout: AGENT_TIMEOUT,
            agent_confirm_chars: CONFIRM_CHARS,
            agent: constants::agent::DEFAULT.into(),
            agents: BTreeMap::new(),
            agent_folders: Vec::new(),
            agent_notifications: true,
            enable_plugins: false,
            plugin_timeout: constants::plugin::TIMEOUT,
            cursor_shape: CursorShape::Bar,
            smooth_cursor: false,
            cursor_vfx: effects::OFF.into(),
            elenyan_variant: 1,
            crt: Crt::Auto,
            input_method: InputMethod::Os,
            ime_indicator: ImeIndicator::Auto,
            mozc_helper: None,
            mozc_profile: None,
            input_context: true,
        }
    }
}

impl Settings {
    /// Mozc の helper。場所を書いていなければ、同梱しているもの。
    pub fn mozc_helper_or(&self, bundled: Option<&Path>) -> Option<PathBuf> {
        self.mozc_helper.clone().or_else(|| bundled.map(Path::to_owned))
    }

    /// Mozc の学習とユーザー辞書を置くフォルダ。`config` は、設定のフォルダ。
    pub fn mozc_profile_in(&self, config: &Path) -> PathBuf {
        self.mozc_profile.clone().unwrap_or_else(|| config.join(constants::input_method::MOZC.profile))
    }

    /// `config.json` を読む。返すのは、読めなかった項目の説明。その項目は元の値のまま。知らない項目は黙って残す。
    pub fn read(&mut self, json: &str) -> Vec<String> {
        let map = match object(json) {
            Ok(map) => map,
            Err(problem) => return vec![problem],
        };
        let mut wrong = Vec::new();
        for (key, value) in &map {
            if Setting::find(key).is_some_and(|setting| setting.set(self, value).is_none()) {
                wrong.push(format!("invalid value for \"{key}\": {value}"));
            }
        }
        wrong
    }

    /// `color-config.json` を読む。
    pub fn read_colors(&mut self, json: &str) -> Vec<String> {
        match object(json) {
            Ok(map) => self.colors = map,
            Err(problem) => return vec![problem],
        }
        self.colors
            .iter()
            .flat_map(|(name, spec)| {
                match Theme::names().find(|n| n == name) {
                    Some(name) => Theme::named(name).apply(spec),
                    None => vec!["unknown theme".into()],
                }
                .into_iter()
                .map(move |problem| format!("{name}: {problem}"))
            })
            .collect()
    }

    /// 選んだ配色に、使う人が替えた色を重ねたもの。
    pub fn theme(&self) -> Theme {
        let mut theme = Theme::named(&self.theme);
        if let Some(spec) = self.colors.get(&self.theme) {
            theme.apply(spec);
        }
        theme
    }

    /// ブラウン管の見た目を重ねるか。`theme` は、今の配色。
    pub fn shows_crt(&self, theme: &Theme) -> bool {
        match self.crt {
            Crt::Auto => theme.is_crt,
            Crt::On => true,
            Crt::Off => false,
        }
    }
}

fn object(json: &str) -> Result<Map<String, Value>, String> {
    match serde_json::from_str(json) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err("top-level must be an object".into()),
        Err(e) => Err(format!("invalid JSON ({e})")),
    }
}
