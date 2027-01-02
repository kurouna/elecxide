//! 設定と状態のファイル。

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use editor::Store;
use serde_json::{Map, Value};
use settings::Settings;

use super::codec::{self, Decoded};
use crate::files;

/// 傷んだ状態を退ける先。前に退けたものは、入れ替わる。
const DAMAGED: &str = "damaged.json";

/// 読めない訳。
enum Unreadable {
    /// 中身が文字として読めない。
    NotText,
    /// ディスクの都合。
    Disk(String),
}

/// 中身。無ければ `None`。
///
/// BOM と UTF-16 も読む。メモ帳や PowerShell は、頼まなくても付ける。ほかの文字コードは、推し量ると取り違える。
fn read(path: &Path) -> Result<Option<String>, Unreadable> {
    match platform::patiently(|| fs::read(path)) {
        Ok(bytes) => {
            let Decoded { content, encoding, lossy } = codec::decode(bytes);
            let is_text = !lossy && encoding.starts_with("utf-");
            if is_text { Ok(Some(content)) } else { Err(Unreadable::NotText) }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Unreadable::Disk(e.to_string())),
    }
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// 利用者の書くファイルの中身。読めなければ、名前を付けた訳を返す。無いのは、誤りではない。
pub(crate) fn written_by_user(path: &Path) -> Result<Option<String>, String> {
    read(path).map_err(|e| {
        let name = name_of(path);
        match e {
            Unreadable::NotText => format!("{name}: not UTF-8 text, so it was not used"),
            Unreadable::Disk(reason) => format!("{name}: {reason}"),
        }
    })
}

/// 設定を読む。返すのは設定と、読めなかった所の説明。ファイルが無ければ既定値。
pub(crate) fn settings(config: &Path, colors: &Path) -> (Settings, Vec<String>) {
    let mut settings = Settings::default();
    let mut problems = Vec::new();
    let mut take = |path: &Path, take: fn(&mut Settings, &str) -> Vec<String>| match written_by_user(path) {
        Ok(json) => {
            let found = json.map(|json| take(&mut settings, &json)).unwrap_or_default();
            problems.extend(found.into_iter().map(|p| format!("{}: {p}", name_of(path))));
        }
        Err(problem) => problems.push(problem),
    };
    take(config, Settings::read);
    take(colors, Settings::read_colors);
    (settings, problems)
}

const UNTIL_RESTART: &str = "; nothing will be remembered until a restart";

/// 覚えておいたこと。傷んでいれば退けて、空から始める。読めなければ `None` で、この先も書いてはいけない。一覧は丸ごと書くので、
/// 前のものが消える。
pub(crate) fn state(path: &Path) -> (Option<Map<String, Value>>, Option<String>) {
    match items(path) {
        Ok(state) => (Some(state), None),
        Err(Unreadable::NotText) => match put_aside(path) {
            Ok(notice) => (Some(Map::new()), Some(notice)),
            Err(reason) => (None, Some(reason + UNTIL_RESTART)),
        },
        Err(Unreadable::Disk(reason)) => (None, Some(format!("{}: {reason}{UNTIL_RESTART}", name_of(path)))),
    }
}

fn items(path: &Path) -> Result<Map<String, Value>, Unreadable> {
    let Some(json) = read(path)? else { return Ok(Map::new()) };
    serde_json::from_str(&json).map_err(|_| Unreadable::NotText)
}

/// 編集器しか書かないファイルは、使う人が直すものではない。残しておくと、次から何も覚えられない。
fn put_aside(path: &Path) -> Result<String, String> {
    let (name, aside) = (name_of(path), path.with_extension(DAMAGED));
    match platform::rename(path, &aside) {
        Ok(()) => Ok(format!("{name} was damaged; kept as {} and started afresh", name_of(&aside))),
        Err(e) => Err(format!("{name} was damaged and could not be put aside: {e}")),
    }
}

/// 一覧の設定に 1 つ足す。今ファイルにある一覧に足すので、ほかのウィンドウが足したものは残る。
pub(crate) fn include(path: &Path, key: &str, item: Value) -> Option<String> {
    change(path, Store::Settings, key, |was| {
        let mut all = was.and_then(Value::as_array).cloned().unwrap_or_default();
        if !all.contains(&item) {
            all.push(item);
        }
        all.into()
    })
}

/// 1 項目だけを書き換える。ほかの項目と並び順は変えない。知らせることがあれば返す。
pub(crate) fn remember(path: &Path, store: Store, key: &str, value: Value) -> Option<String> {
    change(path, store, key, |_| value)
}

fn change(path: &Path, store: Store, key: &str, to: impl FnOnce(Option<&Value>) -> Value) -> Option<String> {
    let name = name_of(path);
    let (mut map, notice) = match items(path) {
        Ok(map) => (map, None),
        Err(Unreadable::NotText) if store == Store::State => match put_aside(path) {
            Ok(notice) => (Map::new(), Some(notice)),
            Err(reason) => return Some(reason),
        },
        // 書きかけの設定を消さない
        Err(Unreadable::NotText) => {
            return Some(format!("{name} is not valid JSON; \"{key}\" was not saved"));
        }
        Err(Unreadable::Disk(reason)) => return Some(format!("{name}: {reason}")),
    };
    let value = to(map.get(key));
    map.insert(key.into(), value);
    let json = format!("{:#}\n", Value::Object(map));
    let written = path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| {
        files::replace(path, json.as_bytes(), fs::metadata(path).ok().as_ref(), platform::rename)
    });
    written.err().map(|e| format!("{name}: {e}")).or(notice)
}
