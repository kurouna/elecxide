//! `config.json`。項目の名前と既定値は elecxzy に合わせる。

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use constants::editing::WRAP_COLUMN_MAX;
use editor::Options;
use serde_json::{Map, Value};

use crate::files;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMethod {
    /// OS の IME。
    #[default]
    Os,
    Mozc,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub options: Options,
    pub theme: String,
    pub font_size: f32,
    /// 先にあるものを使う。空なら OS ごとの標準。
    pub fonts: Vec<String>,
    pub input_method: InputMethod,
    pub mozc_helper: Option<PathBuf>,
    pub mozc_profile: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            options: Options::default(),
            theme: "slate-dark".into(),
            font_size: 14.,
            fonts: Vec::new(),
            input_method: InputMethod::Os,
            mozc_helper: None,
            mozc_profile: None,
        }
    }
}

const FONT_SIZES: std::ops::RangeInclusive<f64> = 6. ..=72.;

impl Settings {
    /// 読めない項目は既定値のままにし、理由を添える。知らない項目は黙って残す。
    pub fn parse(json: &str) -> (Self, Vec<String>) {
        let mut settings = Self::default();
        let map = match serde_json::from_str::<Value>(json) {
            Ok(Value::Object(map)) => map,
            Ok(_) => return (settings, vec!["config.json: top-level must be an object".into()]),
            Err(e) => return (settings, vec![format!("config.json: invalid JSON ({e})")]),
        };
        let mut problems = Vec::new();
        for (key, value) in &map {
            if settings.set(key, value).is_none() {
                problems.push(format!("config.json: invalid value for \"{key}\": {value}"));
            }
        }
        (settings, problems)
    }

    /// 1 項目を入れる。値が合わなければ `None`。
    fn set(&mut self, key: &str, value: &Value) -> Option<()> {
        let o = &mut self.options;
        let flag = match key {
            "caseSensitiveSearch" => Some(&mut o.case_sensitive_search),
            "clipboardIntegration" => Some(&mut o.clipboard_integration),
            "electricPairMode" => Some(&mut o.electric_pair),
            "electricIndentMode" => Some(&mut o.electric_indent),
            "killRegionDwim" => Some(&mut o.kill_region_dwim),
            "lineNumberMode" => Some(&mut o.line_numbers),
            "lineWrapping" => Some(&mut o.line_wrapping),
            "autoFillMode" => Some(&mut o.auto_fill),
            "hlLineMode" => Some(&mut o.highlight_line),
            "showParenMode" => Some(&mut o.show_paren),
            _ => None,
        };
        if let Some(flag) = flag {
            *flag = value.as_bool()?;
            return Some(());
        }
        let count = |max: u64| value.as_u64().filter(|n| (1..=max).contains(n)).map(|n| n as usize);
        let path = || value.as_str().map(|s| (!s.trim().is_empty()).then(|| PathBuf::from(s.trim())));
        match key {
            "wrapColumn" => o.wrap_column = count(WRAP_COLUMN_MAX as u64)?,
            "tabWidth" => o.tab_width = count(16)?,
            "maxUndoLimit" => o.max_undo = count(100_000)?,
            "killRingMax" => o.kill_ring_max = count(10_000)?,
            "fontSize" => self.font_size = value.as_f64().filter(|n| FONT_SIZES.contains(n))? as f32,
            "fontFamily" => self.fonts = parse_fonts(value.as_str()?),
            "theme" => self.theme = value.as_str()?.to_owned(),
            "japaneseInputMethod" => {
                self.input_method = match value.as_str()? {
                    "os" => InputMethod::Os,
                    "mozc" => InputMethod::Mozc,
                    _ => return None,
                }
            }
            "mozcHelperPath" => self.mozc_helper = path()?,
            "mozcProfileDir" => self.mozc_profile = path()?,
            _ => {}
        }
        Some(())
    }
}

/// CSS の `font-family` と同じ書き方。
fn parse_fonts(s: &str) -> Vec<String> {
    let names = s.split(',').map(|f| f.trim().trim_matches(['"', '\'']).trim());
    names.filter(|f| !f.is_empty()).map(str::to_owned).collect()
}

/// 1 項目だけを書き換える。ほかの項目と並び順は変えない。
pub(crate) fn remember(path: &Path, key: &str, value: Value) -> Result<(), String> {
    let mut map = match fs::read_to_string(path) {
        Ok(json) => match serde_json::from_str(&json) {
            Ok(Value::Object(map)) => map,
            // 書きかけの設定を消さない
            _ => return Err("config.json is not valid JSON; the setting was not saved".into()),
        },
        Err(e) if e.kind() == ErrorKind::NotFound => Map::new(),
        Err(e) => return Err(format!("config.json: {e}")),
    };
    map.insert(key.into(), value);
    let json = format!("{:#}\n", Value::Object(map));
    let written = path
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| files::replace(path, json.as_bytes(), fs::metadata(path).ok().as_ref()));
    written.map(|_| ()).map_err(|e| format!("config.json: {e}"))
}
