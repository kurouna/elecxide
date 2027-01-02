//! 値の種類ごとの、読み書きと検査。

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Map, Value};

use crate::values::Settings;

/// `Settings` の欄の 1 つ。
#[derive(Debug)]
pub(crate) struct Field<T: 'static> {
    pub get: fn(&Settings) -> &T,
    pub get_mut: fn(&mut Settings) -> &mut T,
}

/// 値の種類と、しまう所。
#[derive(Debug)]
pub(crate) enum Kind {
    Flag(Field<bool>),
    /// 整数。下限と上限を含む。
    Number(Field<usize>, usize, usize),
    /// 空でない文字。
    Text(Field<String>),
    /// 自由に書けて、よく使う書き方を候補に出すもの。
    Suggested(Field<String>, &'static [&'static str]),
    /// 決まったものから選ぶ。
    Choice {
        names: fn() -> Vec<&'static str>,
        get: fn(&Settings) -> &str,
        /// 渡すのは `names` にあるものだけ。
        set: fn(&mut Settings, &'static str),
        /// 値を 1 つずつ選ぶコマンドの、値の名前の前と後。
        commands: Option<(&'static str, &'static str)>,
    },
    /// CSS の `font-family` と同じ書き方。
    Fonts(Field<Vec<String>>),
    Path(Field<Option<PathBuf>>),
    /// フォルダの並び。打ち込むときと見せるときは `;` で区切る。それで書けない名前があれば、JSON のまま。
    Folders(Field<Vec<PathBuf>>),
    /// 名前と、起動する行。打ち込むときと見せるときも、JSON のまま。行には、どんな区切りの文字も入りうる。
    Lines(Field<BTreeMap<String, String>>),
}

/// 空の置き場所などを、打ち込むときと見せるときの言葉。
const UNSET: &str = "default";

const FOLDER_MARK: char = ';';

/// 書体の並びを読む。書き方は CSS の `font-family` と同じ。何も無ければ空。
pub fn font_names(spec: &str) -> Vec<String> {
    let names = spec.split(',').map(|s| s.trim().trim_matches(['"', '\'']).trim());
    names.filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

/// 書体の並びを人に見せる。`font_names` で読める形。
pub fn show_fonts(fonts: &[String]) -> String {
    let quoted = |name: &String| if name.contains(' ') { format!("\"{name}\"") } else { name.clone() };
    fonts.iter().map(quoted).collect::<Vec<_>>().join(", ")
}

/// 設定の書体を読む。空と `default` は、標準の並び。
fn chosen_fonts(spec: &str) -> Vec<String> {
    let names = font_names(if spec.trim() == UNSET { "" } else { spec });
    if names.is_empty() { Settings::default().fonts } else { names }
}

/// 打ち込んだフォルダの並び。`;` を名前に含むものは、JSON で書く。
fn typed_folders(typed: &str) -> Vec<String> {
    let names = || typed.split(FOLDER_MARK).map(str::trim).filter(|n| !n.is_empty()).map(str::to_owned);
    serde_json::from_str(typed).unwrap_or_else(|_| names().collect())
}

const LINES: &str = r#"Write it as {"name": "command line"}"#;

/// 名前も行も、空ではいけない。
fn is_line((name, line): (&String, &Value)) -> bool {
    !name.trim().is_empty() && line.as_str().is_some_and(|line| !line.trim().is_empty())
}

fn lines(value: &Value) -> Option<BTreeMap<String, String>> {
    let line = |(name, line): (&String, &Value)| Some((name.clone(), line.as_str()?.to_owned()));
    value.as_object().filter(|all| all.iter().all(is_line))?.iter().map(line).collect()
}

impl Kind {
    pub fn get(&self, settings: &Settings) -> Value {
        match self {
            Self::Flag(f) => (*(f.get)(settings)).into(),
            Self::Number(f, ..) => (*(f.get)(settings)).into(),
            Self::Text(f) | Self::Suggested(f, _) => (f.get)(settings).as_str().into(),
            Self::Choice { get, .. } => get(settings).into(),
            Self::Fonts(f) => show_fonts((f.get)(settings)).into(),
            Self::Folders(f) => {
                (f.get)(settings).iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().into()
            }
            Self::Lines(f) => {
                Value::Object((f.get)(settings).iter().map(|(k, v)| (k.clone(), v.as_str().into())).collect())
            }
            Self::Path(f) => {
                (f.get)(settings).as_ref().map_or(String::new(), |p| p.to_string_lossy().into_owned()).into()
            }
        }
    }

    /// `config.json` に書いてあった値。読めた所は使い、読めなかったものを説明する。
    pub fn read(&self, settings: &mut Settings, key: &str, value: &Value) -> Vec<String> {
        if self.set(settings, value).is_some() {
            return Vec::new();
        }
        let (Self::Lines(_), Some(all)) = (self, value.as_object()) else {
            return vec![format!("invalid value for \"{key}\": {value}")];
        };
        let (good, bad): (Map<_, _>, Map<_, _>) =
            all.clone().into_iter().partition(|(n, line)| is_line((n, line)));
        // 残りは、どれも読める
        let _ = self.set(settings, &good.into());
        bad.keys().map(|name| format!("\"{name}\" of \"{key}\" is ignored. {LINES}")).collect()
    }

    pub fn set(&self, settings: &mut Settings, value: &Value) -> Option<()> {
        match self {
            Self::Flag(f) => *(f.get_mut)(settings) = value.as_bool()?,
            Self::Number(f, min, max) => {
                let n = value.as_u64().and_then(|n| usize::try_from(n).ok())?;
                *(f.get_mut)(settings) = (*min..=*max).contains(&n).then_some(n)?;
            }
            Self::Text(f) | Self::Suggested(f, _) => {
                *(f.get_mut)(settings) = value.as_str().filter(|s| !s.trim().is_empty())?.to_owned();
            }
            Self::Choice { names, set, .. } => {
                // elecxzy が真偽で書いた項目も読む
                let wanted = match value {
                    Value::Bool(true) => "on",
                    Value::Bool(false) => "off",
                    other => other.as_str()?,
                };
                set(settings, names().into_iter().find(|name| *name == wanted)?);
            }
            Self::Fonts(f) => {
                *(f.get_mut)(settings) = chosen_fonts(value.as_str()?);
            }
            Self::Path(f) => {
                let path = value.as_str()?.trim();
                *(f.get_mut)(settings) = (!path.is_empty()).then(|| path.into());
            }
            Self::Folders(f) => {
                let names = value.as_array()?.iter().map(|v| v.as_str().filter(|n| !n.trim().is_empty()));
                *(f.get_mut)(settings) = names.map(|n| n.map(PathBuf::from)).collect::<Option<_>>()?;
            }
            Self::Lines(f) => *(f.get_mut)(settings) = lines(value)?,
        }
        Some(())
    }

    pub fn parse(&self, typed: &str) -> Result<Value, String> {
        let word = typed.trim();
        match self {
            Self::Flag(_) => match word.to_lowercase().as_str() {
                "on" | "true" | "yes" | "1" | "t" => Ok(true.into()),
                "off" | "false" | "no" | "0" | "nil" => Ok(false.into()),
                _ => Err(format!("Invalid value: {typed}. Use on/off.")),
            },
            Self::Number(_, min, max) => match word.parse::<i64>() {
                Err(_) => Err(format!("Invalid number: {typed}")),
                Ok(n) if n < *min as i64 => Err(format!("Value must be at least {min}")),
                Ok(n) if n > *max as i64 => Err(format!("Value must be at most {max}")),
                Ok(n) => Ok(n.into()),
            },
            Self::Text(_) | Self::Suggested(..) if word.is_empty() => Err("Type a value".into()),
            Self::Text(_) | Self::Suggested(..) => Ok(typed.into()),
            Self::Choice { names, .. } => {
                let found = names().into_iter().find(|name| name.eq_ignore_ascii_case(word));
                found.map(Value::from).ok_or_else(|| format!("Use one of {}", names().join(", ")))
            }
            Self::Fonts(_) => Ok(show_fonts(&chosen_fonts(word)).into()),
            Self::Path(_) if word == UNSET => Ok("".into()),
            Self::Path(_) => Ok(word.into()),
            Self::Folders(_) if word == UNSET => Ok(Value::Array(Vec::new())),
            Self::Folders(_) => {
                let names = typed_folders(word);
                let has_blank = names.iter().any(|n| n.trim().is_empty());
                if has_blank { Err("A folder has no name".into()) } else { Ok(names.into()) }
            }
            Self::Lines(_) if word == UNSET => Ok(Value::Object(Map::new())),
            Self::Lines(_) => {
                let value = serde_json::from_str(word).ok().filter(|value| lines(value).is_some());
                value.ok_or_else(|| LINES.into())
            }
        }
    }

    pub fn show(&self, value: &Value) -> String {
        match value {
            Value::Bool(on) => if *on { "on" } else { "off" }.into(),
            Value::String(s) if s.is_empty() => UNSET.into(),
            Value::Array(all) if all.is_empty() => UNSET.into(),
            Value::Object(all) if all.is_empty() => UNSET.into(),
            Value::Array(all) => {
                let names: Vec<_> = all.iter().filter_map(Value::as_str).collect();
                let joined = names.join(&format!("{FOLDER_MARK} "));
                let is_plain = joined != UNSET && typed_folders(&joined) == names;
                if is_plain { joined } else { value.to_string() }
            }
            Value::String(s) => s.clone(),
            other => other.to_string(),
        }
    }
}
