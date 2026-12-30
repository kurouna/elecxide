//! 設定と状態のファイル。

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde_json::{Map, Value};
use settings::Settings;

use crate::files;

/// 設定を読む。返すのは設定と、読めなかった所の説明。ファイルが無ければ既定値。
pub(crate) fn settings(config: &Path, colors: &Path) -> (Settings, Vec<String>) {
    let mut settings = Settings::default();
    let mut problems = Vec::new();
    let mut read = |path: &Path, take: fn(&mut Settings, &str) -> Vec<String>| {
        if let Ok(json) = fs::read_to_string(path) {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            problems.extend(take(&mut settings, &json).into_iter().map(|p| format!("{name}: {p}")));
        }
    };
    read(config, Settings::read);
    read(colors, Settings::read_colors);
    (settings, problems)
}

/// 1 項目だけを書き換える。ほかの項目と並び順は変えない。
pub(crate) fn remember(path: &Path, key: &str, value: Value) -> Result<(), String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut map = match fs::read_to_string(path) {
        Ok(json) => match serde_json::from_str(&json) {
            Ok(Value::Object(map)) => map,
            // 書きかけの設定を消さない
            _ => return Err(format!("{name} is not valid JSON; \"{key}\" was not saved")),
        },
        Err(e) if e.kind() == ErrorKind::NotFound => Map::new(),
        Err(e) => return Err(format!("{name}: {e}")),
    };
    map.insert(key.into(), value);
    let json = format!("{:#}\n", Value::Object(map));
    let written = path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| {
        files::replace(path, json.as_bytes(), fs::metadata(path).ok().as_ref(), |new, path| {
            fs::rename(new, path)
        })
    });
    written.map(|_| ()).map_err(|e| format!("{name}: {e}"))
}
