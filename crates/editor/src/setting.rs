//! `config.json` のうち編集に関わる項目。読み込みも `set-` `get-` と切り替えのコマンドも、この表から作る。
//!
//! 項目を足すときは、`Options` に欄を、`SETTINGS` に 1 行を足せばよい。

use constants::editing::{KILL_RING_LIMIT, TAB_WIDTH_MAX, UNDO_LIMIT, WRAP_COLUMN_MAX};
use serde_json::Value;

use crate::options::Options;

#[derive(Debug)]
pub struct Setting {
    /// `config.json` の名前。
    pub key: &'static str,
    /// `set-` と `get-` に続く名前。
    pub(crate) name: &'static str,
    /// 問いと答えに出す名前。
    pub(crate) label: &'static str,
    /// 切り替えるコマンド。
    pub(crate) toggles: &'static [&'static str],
    /// `Set` `Show` `Toggle` に続く説明。
    pub(crate) doc: &'static str,
    field: Field,
}

/// 値の種類と、しまう所。
#[derive(Debug)]
enum Field {
    Flag(fn(&mut Options) -> &mut bool),
    /// 1 から上限まで。
    Count(fn(&mut Options) -> &mut usize, usize),
    /// 空でない文字。
    Text(fn(&mut Options) -> &mut String),
}

use Field::{Count, Flag, Text};

const fn setting(
    key: &'static str,
    name: &'static str,
    label: &'static str,
    toggles: &'static [&'static str],
    field: Field,
    doc: &'static str,
) -> Setting {
    Setting { key, name, label, toggles, doc, field }
}

#[rustfmt::skip]
pub(crate) const SETTINGS: &[Setting] = &[
    setting("caseSensitiveSearch", "case-sensitive-search", "Case sensitive search", &[],
        Flag(|o| &mut o.case_sensitive_search), "whether searches distinguish upper and lower case"),
    setting("clipboardIntegration", "clipboard-integration", "Clipboard integration", &[],
        Flag(|o| &mut o.clipboard_integration), "whether kills and yanks use the system clipboard"),
    setting("electricPairMode", "electric-pair-mode", "Electric Pair Mode", &["electric-pair-mode"],
        Flag(|o| &mut o.electric_pair), "whether closing brackets and quotes are inserted automatically"),
    setting("electricIndentMode", "electric-indent-mode", "Electric Indent Mode", &["electric-indent-mode"],
        Flag(|o| &mut o.electric_indent), "whether new lines are indented"),
    setting("savePlaceMode", "save-place-mode", "Save Place Mode", &["save-place-mode"],
        Flag(|o| &mut o.save_place), "whether a reopened file starts where you left it"),
    setting("autoFillMode", "auto-fill-mode", "Auto Fill Mode", &["auto-fill-mode"],
        Flag(|o| &mut o.auto_fill), "whether lines are broken at the wrap column as you type"),
    setting("killRegionDwim", "kill-region-dwim", "Kill Region DWIM", &["kill-region-dwim"],
        Flag(|o| &mut o.kill_region_dwim), "whether cutting with no selection cuts the previous word"),
    setting("killRingDeindentMode", "kill-ring-deindent-mode", "Kill Ring Deindent Mode", &["kill-ring-deindent-mode"],
        Flag(|o| &mut o.kill_ring_deindent), "whether killed text loses its leading indentation"),
    setting("lineNumberMode", "line-number-mode", "Line number mode", &["line-number-mode"],
        Flag(|o| &mut o.line_numbers), "whether line numbers appear in the gutter"),
    setting("lineWrapping", "line-wrapping", "Line wrapping", &["toggle-line-wrapping"],
        Flag(|o| &mut o.line_wrapping), "whether long lines wrap at the pane edge in every buffer"),
    setting("hlLineMode", "hl-line-mode", "Highlight current line", &["hl-line-mode", "global-hl-line-mode"],
        Flag(|o| &mut o.highlight_line), "whether the cursor line is highlighted"),
    setting("showParenMode", "show-paren-mode", "Show paren mode", &["show-paren-mode"],
        Flag(|o| &mut o.show_paren), "whether the matching bracket is highlighted"),
    setting("fontLockMode", "font-lock-mode", "Font lock mode", &["font-lock-mode", "global-font-lock-mode"],
        Flag(|o| &mut o.font_lock), "whether syntax highlighting is applied"),
    setting("tabWidth", "tab-width", "Tab width", &[],
        Count(|o| &mut o.tab_width, TAB_WIDTH_MAX), "how many columns a tab character occupies"),
    setting("wrapColumn", "wrap-column", "Wrap column", &[],
        Count(|o| &mut o.wrap_column, WRAP_COLUMN_MAX), "the column at which paragraphs are wrapped"),
    setting("maxUndoLimit", "max-undo-limit", "Max undo limit", &[],
        Count(|o| &mut o.max_undo, UNDO_LIMIT), "how many edits the undo history keeps"),
    setting("killRingMax", "kill-ring-max", "Kill ring max", &[],
        Count(|o| &mut o.kill_ring_max, KILL_RING_LIMIT), "how many entries the kill ring keeps"),
    setting("displayDateTimeFormat", "datetime-format", "DateTime format", &[],
        Text(|o| &mut o.datetime_format), "the format of the date and time"),
];

impl Setting {
    /// `config.json` の名前から。
    pub fn find(key: &str) -> Option<&'static Self> {
        SETTINGS.iter().find(|s| s.key == key)
    }

    /// `set-tab-width` や `electric-pair-mode` のような、その項目のコマンドの名前から。
    pub(crate) fn of_command(command: &str) -> Option<&'static Self> {
        let name = command.strip_prefix("set-").or_else(|| command.strip_prefix("get-"));
        SETTINGS.iter().find(|s| s.toggles.contains(&command) || Some(s.name) == name)
    }

    pub fn get(&self, options: &Options) -> Value {
        let mut options = options.clone();
        match self.field {
            Flag(field) => (*field(&mut options)).into(),
            Count(field, _) => (*field(&mut options)).into(),
            Text(field) => std::mem::take(field(&mut options)).into(),
        }
    }

    /// 入れる。種類や範囲が合わなければ `None` で、元のまま。
    pub fn set(&self, options: &mut Options, value: &Value) -> Option<()> {
        match self.field {
            Flag(field) => *field(options) = value.as_bool()?,
            Count(field, max) => {
                let n = value.as_u64().and_then(|n| usize::try_from(n).ok())?;
                *field(options) = (1..=max).contains(&n).then_some(n)?;
            }
            Text(field) => {
                *field(options) = value.as_str().filter(|s| !s.trim().is_empty())?.to_owned();
            }
        }
        Some(())
    }

    /// 打ち込まれた文字を値にする。
    pub(crate) fn parse(&self, typed: &str) -> Result<Value, String> {
        match self.field {
            Flag(_) => match typed.trim().to_lowercase().as_str() {
                "on" | "true" | "yes" | "1" | "t" => Ok(true.into()),
                "off" | "false" | "no" | "0" | "nil" => Ok(false.into()),
                _ => Err(format!("Invalid value: {typed}. Use on/off.")),
            },
            Count(_, max) => match typed.trim().parse::<i64>() {
                Err(_) => Err(format!("Invalid number: {typed}")),
                Ok(..1) => Err("Value must be at least 1".into()),
                Ok(n) if usize::try_from(n).is_ok_and(|n| n > max) => {
                    Err(format!("Value must be at most {max}"))
                }
                Ok(n) => Ok(n.into()),
            },
            Text(_) if typed.trim().is_empty() => Err("Type a value".into()),
            Text(_) => Ok(typed.into()),
        }
    }

    /// `parse` で元に戻る書き方。
    pub(crate) fn show(&self, value: &Value) -> String {
        match value {
            Value::Bool(on) => if *on { "on" } else { "off" }.into(),
            Value::String(s) => s.clone(),
            other => other.to_string(),
        }
    }

    pub(crate) fn is_flag(&self) -> bool {
        matches!(self.field, Flag(_))
    }
}
