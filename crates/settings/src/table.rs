use constants::editing::{
    AUTO_SAVE_MAX, DATETIME_FORMATS, FONT_SIZE_MAX, FONT_SIZE_MIN, KILL_RING_LIMIT, TAB_WIDTH_MAX,
    UNDO_LIMIT, WRAP_COLUMN_MAX,
};
use constants::paper::MARGIN_MAX;
use constants::plugin;
use constants::shell::{CONFIRM_CHARS_MAX, TIMEOUT_MAX};
use serde_json::Value;
use style::Theme;

use crate::field::{Field, Kind};
use crate::values::{Crt, CursorShape, ImeIndicator, InputMethod, PaperSize, Settings};
use Kind::{Choice, Flag, Folders, Fonts, Lines, Number, Path, Suggested, Text};

/// 設定の 1 項目。
#[derive(Debug)]
pub struct Setting {
    /// `config.json` の名前。
    pub key: &'static str,
    /// `set-` と `get-` に続く名前。
    pub command: &'static str,
    /// 問いと答えと設定画面に出す名前。
    pub label: &'static str,
    /// 切り替えるコマンド。
    pub toggles: &'static [&'static str],
    /// `Set` `Show` `Toggle` に続く説明。
    pub doc: &'static str,
    kind: Kind,
}

/// 設定画面で 1 つにまとめる項目。
#[derive(Debug)]
pub struct Section {
    pub title: &'static str,
    pub settings: &'static [Setting],
}

macro_rules! field {
    ($name:ident) => {
        Field { get: |s| &s.$name, get_mut: |s| &mut s.$name }
    };
}

const fn setting(
    key: &'static str,
    command: &'static str,
    label: &'static str,
    toggles: &'static [&'static str],
    kind: Kind,
    doc: &'static str,
) -> Setting {
    Setting { key, command, label, toggles, doc, kind }
}

const THEME: Kind = Choice {
    names: || Theme::names().collect(),
    get: |s| &s.theme,
    set: |s, name| s.theme = name.into(),
    commands: Some(("", "-theme")),
};

/// エレニャンの種類の名前。
const ELENYAN_VARIANT: &str = "elenyanVariant";

const CURSOR_VFX: Kind = Choice {
    names: || effects::names().collect(),
    get: |s| &s.cursor_vfx,
    set: |s, name| s.cursor_vfx = name.into(),
    commands: Some(("set-cursor-vfx-", "")),
};

/// 決まった値から選ぶ欄。値と、`config.json` での名前を並べる。
macro_rules! choice {
    ($field:ident: $($name:literal => $value:expr),+ $(,)?) => {
        Choice {
            names: || vec![$($name),+],
            get: |s| [$(($name, $value)),+].into_iter().find(|(_, v)| *v == s.$field).map_or("", |(name, _)| name),
            set: |s, name| match name {
                $($name => s.$field = $value,)+
                _ => {}
            },
            commands: None,
        }
    };
}

const CURSOR_SHAPE: Kind = choice!(cursor_shape:
    "bar" => CursorShape::Bar, "block" => CursorShape::Block, "underline" => CursorShape::Underline);
const CRT: Kind = choice!(crt: "auto" => Crt::Auto, "on" => Crt::On, "off" => Crt::Off);
const INPUT_METHOD: Kind = choice!(input_method: "os" => InputMethod::Os, "mozc" => InputMethod::Mozc);
const IME_INDICATOR: Kind = choice!(ime_indicator:
    "auto" => ImeIndicator::Auto, "on" => ImeIndicator::On, "off" => ImeIndicator::Off);
const PAPER_SIZE: Kind = choice!(pdf_page_size:
    "A3" => PaperSize::A3, "A4" => PaperSize::A4, "A5" => PaperSize::A5,
    "Letter" => PaperSize::Letter, "Legal" => PaperSize::Legal, "Tabloid" => PaperSize::Tabloid);

#[rustfmt::skip]
pub const SECTIONS: &[Section] = &[
    Section { title: "Appearance", settings: &[
        setting("theme", "theme", "Theme", &[],
            THEME, "the color theme"),
        setting("fontSize", "font-size", "Font size", &[],
            Number(field!(font_size), FONT_SIZE_MIN, FONT_SIZE_MAX), "the size of the text"),
        setting("fontFamily", "default-font", "Default font", &[],
            Fonts(field!(fonts)), "the fonts of the text, in the order they are tried"),
        setting("tabWidth", "tab-width", "Tab width", &[],
            Number(field!(tab_width), 1, TAB_WIDTH_MAX), "how many columns a tab character occupies"),
        setting("lineNumberMode", "line-number-mode", "Line number mode", &["line-number-mode"],
            Flag(field!(line_numbers)), "whether line numbers appear in the gutter"),
        setting("lineWrapping", "line-wrapping", "Line wrapping", &["toggle-line-wrapping"],
            Flag(field!(line_wrapping)), "whether long lines wrap at the pane edge in every buffer"),
        setting("hlLineMode", "hl-line-mode", "Highlight current line", &["hl-line-mode", "global-hl-line-mode"],
            Flag(field!(highlight_line)), "whether the cursor line is highlighted"),
        setting("showParenMode", "show-paren-mode", "Show paren mode", &["show-paren-mode"],
            Flag(field!(show_paren)), "whether the matching bracket is highlighted"),
        setting("showStartupScreen", "show-startup-screen", "Startup screen", &["toggle-show-startup-screen"],
            Flag(field!(show_startup_screen)), "whether the welcome page is shown when starting without a file"),
        setting("showFileTabs", "show-file-tabs", "File tab bar", &["toggle-file-tabs"],
            Flag(field!(show_file_tabs)), "whether the open files are listed as tabs above the text"),
        setting("showGitBranch", "show-git-branch", "Show Git branch", &["toggle-show-git-branch"],
            Flag(field!(show_git_branch)), "whether the mode line shows the Git branch of the file"),
        setting("displayDateTimeMode", "display-datetime-mode", "Show date and time", &["display-datetime-mode"],
            Flag(field!(show_datetime)), "whether the mode line shows the date and time"),
        setting("displayDateTimeFormat", "display-datetime-format", "Date format", &[],
            Suggested(field!(datetime_format), DATETIME_FORMATS), "the format of the date and time; MM is the month, mm the minute"),
        setting("fontLockMode", "font-lock-mode", "Font lock mode", &["font-lock-mode", "global-font-lock-mode"],
            Flag(field!(font_lock)), "whether syntax highlighting is applied"),
    ]},
    Section { title: "Window", settings: &[
        setting("splitWindowPreferLongest", "split-window-prefer-longest", "Split along the longer edge", &["split-window-prefer-longest"],
            Flag(field!(split_longest)), "whether an automatic split divides the longer edge of the pane"),
        setting("closeToTray", "close-to-tray", "Run in background", &[],
            Flag(field!(close_to_tray)), "whether closing the window only hides it in the notification area"),
    ]},
    Section { title: "Editing", settings: &[
        setting("electricPairMode", "electric-pair-mode", "Electric pair mode", &["electric-pair-mode"],
            Flag(field!(electric_pair)), "whether closing brackets and quotes are inserted automatically"),
        setting("electricIndentMode", "electric-indent-mode", "Electric indent mode", &["electric-indent-mode"],
            Flag(field!(electric_indent)), "whether new lines are indented"),
        setting("autoFillMode", "auto-fill-mode", "Auto fill mode", &["auto-fill-mode"],
            Flag(field!(auto_fill)), "whether lines are broken at the wrap column as you type"),
        setting("completionPreviewMode", "completion-preview-mode", "Completion preview mode", &["completion-preview-mode"],
            Flag(field!(completion_preview)), "whether the rest of a nearby word is shown as you type"),
        setting("wrapColumn", "wrap-column", "Wrap column", &[],
            Number(field!(wrap_column), 1, WRAP_COLUMN_MAX), "the column at which paragraphs are wrapped"),
        setting("killRegionDwim", "kill-region-dwim", "Kill region DWIM", &["kill-region-dwim"],
            Flag(field!(kill_region_dwim)), "whether cutting with no selection cuts the previous word"),
        setting("killRingDeindentMode", "kill-ring-deindent-mode", "Kill ring deindent mode", &["kill-ring-deindent-mode"],
            Flag(field!(kill_ring_deindent)), "whether killed text loses its leading indentation"),
        setting("clipboardIntegration", "clipboard-integration", "Clipboard integration", &[],
            Flag(field!(clipboard_integration)), "whether kills and yanks use the system clipboard"),
        setting("killRingMax", "kill-ring-max", "Kill ring max", &[],
            Number(field!(kill_ring_max), 1, KILL_RING_LIMIT), "how many entries the kill ring keeps"),
        setting("maxUndoLimit", "max-undo-limit", "Max undo limit", &[],
            Number(field!(max_undo), 1, UNDO_LIMIT), "how many edits the undo history keeps"),
        setting("caseSensitiveSearch", "case-sensitive-search", "Case sensitive search", &[],
            Flag(field!(case_sensitive_search)), "whether searches distinguish upper and lower case"),
        setting("migemoSearch", "migemo-search", "Migemo search", &["toggle-migemo-search"],
            Flag(field!(migemo_search)), "whether typing romaji in a search also finds Japanese words"),
    ]},
    Section { title: "Files", settings: &[
        setting("autoSave", "auto-save", "Auto save", &["auto-save"],
            Flag(field!(auto_save)), "whether modified files are saved from time to time"),
        setting("autoSaveInterval", "auto-save-interval", "Auto save interval", &[],
            Number(field!(auto_save_interval), 1, AUTO_SAVE_MAX), "how many minutes pass between auto-saves"),
        setting("autoRevertClean", "auto-revert-clean", "Auto revert", &[],
            Flag(field!(auto_revert_clean)), "whether unedited files are read again when they change on disk"),
        setting("desktopSaveMode", "desktop-save-mode", "Desktop save mode", &["desktop-save-mode"],
            Flag(field!(desktop_save)), "whether the files and panes of the last run come back"),
        setting("savePlaceMode", "save-place-mode", "Save place mode", &["save-place-mode"],
            Flag(field!(save_place)), "whether a reopened file starts where you left it"),
        setting("currentDirectory", "current-directory", "Current directory", &[],
            Path(field!(current_dir)), "the folder that buffers without a file work in; default is where the editor was started"),
        setting("gitTrustedRepositories", "git-trusted-repositories", "Trusted Git repositories", &[],
            Folders(field!(trusted_repositories)), "the repositories where Git may run configured programs"),
    ]},
    Section { title: "PDF export", settings: &[
        setting("pdfExportPageSize", "pdf-export-page-size", "Paper size", &[],
            PAPER_SIZE, "the paper size of an exported PDF"),
        setting("pdfExportLandscape", "pdf-export-landscape", "Landscape", &["toggle-pdf-export-landscape"],
            Flag(field!(pdf_landscape)), "whether the paper of an exported PDF lies on its side"),
        setting("pdfExportMarginMm", "pdf-export-margin", "Margin", &[],
            Number(field!(pdf_margin), 0, MARGIN_MAX), "how many millimetres are left empty around the text"),
        setting("pdfExportHeaderFooter", "pdf-export-header-footer", "Header and footer", &["toggle-pdf-export-header-footer"],
            Flag(field!(pdf_header_footer)), "whether each page has the file name and the page number"),
    ]},
    Section { title: "Shell & AI CLI", settings: &[
        setting("shellCommandTimeout", "shell-command-timeout", "Shell command timeout", &[],
            Number(field!(shell_timeout), 1, TIMEOUT_MAX), "how many seconds a shell command may take"),
        setting("claudeCliCommand", "claude-cli-command", "Claude CLI command", &[],
            Text(field!(claude_command)), "the command line that starts Claude Code"),
        setting("antigravityCliCommand", "antigravity-cli-command", "Antigravity CLI command", &[],
            Text(field!(antigravity_command)), "the command line that starts Antigravity"),
        setting("codexCliCommand", "codex-cli-command", "Codex CLI command", &[],
            Text(field!(codex_command)), "the command line that starts Codex"),
        setting("aiCliTimeout", "ai-cli-timeout", "AI CLI timeout", &[],
            Number(field!(agent_timeout), 1, TIMEOUT_MAX), "how many seconds an AI CLI may take"),
        setting("aiCliConfirmChars", "ai-cli-confirm-chars", "AI CLI confirm above", &[],
            Number(field!(agent_confirm_chars), 0, CONFIRM_CHARS_MAX), "how long a selection may be before you are asked; 0 never asks"),
        setting("agent", "agent", "Agent", &[],
            Text(field!(agent)), "the coding agent of the sidebar"),
        setting("agentServers", "agent-servers", "Agents of your own", &[],
            Lines(field!(agents)), "your own ACP agents, as names and command lines"),
        setting("agentTrustedFolders", "agent-trusted-folders", "Agent trusted folders", &[],
            Folders(field!(agent_folders)), "the folders where the agent may work"),
        setting("agentNotifications", "agent-notifications", "Agent notifications", &[],
            Flag(field!(agent_notifications)), "whether you are told outside the window about the agent"),
    ]},
    Section { title: "Plugins", settings: &[
        setting("enablePlugins", "enable-plugins", "Plugins", &["toggle-plugins"],
            Flag(field!(enable_plugins)), "whether the plugins in the plugins folder add commands"),
        setting("pluginTimeout", "plugin-timeout", "Plugin timeout", &[],
            Number(field!(plugin_timeout), 1, plugin::TIMEOUT_MAX), "how many seconds a plugin may take"),
    ]},
    Section { title: "Cursor & effects", settings: &[
        setting("cursorShape", "cursor-shape", "Cursor shape", &[],
            CURSOR_SHAPE, "whether the cursor is a bar, a block or an underline"),
        setting("smoothCursor", "smooth-cursor", "Smooth cursor", &[],
            Flag(field!(smooth_cursor)), "whether the cursor glides to its new place"),
        setting("cursorVfx", "cursor-vfx", "Cursor VFX", &[],
            CURSOR_VFX, "the visual effect that follows the cursor"),
        setting(ELENYAN_VARIANT, "elenyan-variant", "Elenyan cat", &[],
            Number(field!(elenyan_variant), 1, effects::CATS), "which cat Elenyan is: 1 kitten, 2 black, 3 white, 4 starry"),
        setting("crtEffect", "crt-effect-mode", "CRT screen effect", &[],
            CRT, "whether the window looks like a CRT; auto follows the theme"),
    ]},
    Section { title: "Japanese input", settings: &[
        setting("japaneseInputMethod", "japanese-input-method", "Japanese input method", &[],
            INPUT_METHOD, "how Japanese is typed"),
        setting("showImeIndicator", "show-ime-indicator", "IME indicator", &[],
            IME_INDICATOR, "whether the mode line shows the input mode; auto if it is known"),
        setting("mozcHelperPath", "mozc-helper-path", "Mozc helper", &[],
            Path(field!(mozc_helper)), "where the Mozc helper program is; empty for the bundled one"),
        setting("mozcProfileDir", "mozc-profile-dir", "Mozc profile folder", &[],
            Path(field!(mozc_profile)), "where Mozc keeps what it has learned"),
        setting("japaneseInputContext", "japanese-input-context", "Convert by context", &["toggle-japanese-input-context"],
            Flag(field!(input_context)), "whether the text before the cursor helps the conversion"),
    ]},
];

impl Setting {
    pub fn all() -> impl Iterator<Item = &'static Self> {
        SECTIONS.iter().flat_map(|section| section.settings)
    }

    /// `config.json` の名前から。
    pub fn find(key: &str) -> Option<&'static Self> {
        Self::all().find(|s| s.key == key)
    }

    /// `set-tab-width` や `electric-pair-mode` のような、その項目のコマンドの名前から。
    pub fn of_command(command: &str) -> Option<&'static Self> {
        let name = command.strip_prefix("set-").or_else(|| command.strip_prefix("get-"));
        Self::all().find(|s| s.toggles.contains(&command) || Some(s.command) == name)
    }

    pub fn get(&self, settings: &Settings) -> Value {
        self.kind.get(settings)
    }

    /// 入れる。種類や範囲が合わなければ `None` で、元のまま。
    pub fn set(&self, settings: &mut Settings, value: &Value) -> Option<()> {
        self.kind.set(settings, value)
    }

    /// `config.json` に書いてあった値を入れる。返すのは、読めなかったものの説明。
    pub(crate) fn read(&self, settings: &mut Settings, value: &Value) -> Vec<String> {
        self.kind.read(settings, self.key, value)
    }

    /// 打ち込まれた文字を値にする。
    pub fn parse(&self, typed: &str) -> Result<Value, String> {
        self.kind.parse(typed)
    }

    /// 値を見せる。`parse` で元に戻る。
    pub fn show(&self, value: &Value) -> String {
        self.kind.show(value)
    }

    /// 名前やパスのように、日本語でも書けるか。
    pub fn takes_words(&self) -> bool {
        !matches!(self.kind, Flag(_) | Number(..) | Choice { .. })
    }

    pub fn is_flag(&self) -> bool {
        matches!(self.kind, Flag(_))
    }

    /// この値を前置引数の数と一緒に選んだとき、数で決まる別の項目と、その値。範囲に無い数なら、その項目の初めの値。
    pub fn numbered(&self, value: &Value, number: i64) -> Option<(&'static Self, Value)> {
        let is_cat = self.key == "cursorVfx" && *value == effects::ELENYAN;
        let other = Self::find(ELENYAN_VARIANT).filter(|_| is_cat)?;
        let number = Value::from(number);
        let fits = other.set(&mut Settings::default(), &number).is_some();
        Some((other, if fits { number } else { other.standard() }))
    }

    /// 初めの値。
    pub fn standard(&self) -> Value {
        self.get(&Settings::default())
    }

    /// 1 つ次か前の値。端では止まり、選ぶものは先頭と末尾がつながる。1 つずつ変えられないものは `None`。
    pub fn step(&self, value: &Value, forward: bool) -> Option<Value> {
        if let Number(_, min, max) = self.kind {
            let n = usize::try_from(value.as_u64()?).ok()?;
            return Some(if forward { n + 1 } else { n.saturating_sub(1) }.clamp(min, max).into());
        }
        let choices = self.choices();
        let at = choices.iter().position(|c| *c == self.show(value))?;
        let next = if forward { at + 1 } else { at + choices.len() - 1 } % choices.len();
        self.parse(choices[next]).ok()
    }

    /// 値を 1 つずつ選ぶコマンドの名前。無い項目もある。
    pub fn shortcut(&self, choice: &str) -> Option<String> {
        let Choice { commands: Some((before, after)), .. } = &self.kind else { return None };
        Some(format!("{before}{}{after}", choice.to_lowercase().replace(' ', "-")))
    }

    /// 選べる値。自由に書けるものなら空。
    pub fn choices(&self) -> Vec<&'static str> {
        match self.kind {
            Flag(_) => vec!["on", "off"],
            Choice { names, .. } => names(),
            _ => Vec::new(),
        }
    }

    /// 自由に書けるものの、よく使う書き方。
    pub fn suggestions(&self) -> &'static [&'static str] {
        if let Suggested(_, common) = self.kind { common } else { &[] }
    }
}
