//! VS Code と同じ形のワークスペースのファイル (`*.code-workspace`) の読み書き。ディスクには触らない。
//!
//! 使うのはフォルダの並びだけ。書くときも、そこだけを差し替え、ほかの設定やコメントは 1 文字も変えない。

mod jsonc;

use std::collections::BTreeMap;
use std::ops::Range;

use serde_json::value::RawValue;
use serde_json::{Map, Value};

/// ファイルの拡張子。
pub const EXTENSION: &str = "code-workspace";

const FOLDERS: &str = "folders";
/// 新しく作るファイルの字下げ。VS Code と同じ。
const INDENT: &str = "\t";

/// 並びの 1 つ。`path` はファイルに書いてあるまま。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub path: String,
    pub name: Option<String>,
}

/// フォルダの並び。`uri` だけを書いたもの (別の計算機のフォルダ) は、開けないので入れない。
pub fn read(text: &str) -> Result<Vec<Folder>, String> {
    if text.trim().is_empty() {
        // 作ったばかりのもの
        return Ok(Vec::new());
    }
    listed(text)?.ok_or_else(|| "it has no \"folders\" list".into())
}

/// ファイルに書いてある並び。書いていなければ `None`。
pub fn listed(text: &str) -> Result<Option<Vec<Folder>>, String> {
    let folders = |all: Vec<Entry>| all.into_iter().filter_map(|entry| entry.folder).collect();
    Ok(all_entries(text)?.map(folders))
}

fn all_entries(text: &str) -> Result<Option<Vec<Entry>>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let blank = jsonc::blank(text);
    members(&blank)?.remove(FOLDERS).map(|place| entries(&blank, place)).transpose()
}

/// 両方で変えた並びを合わせる。`ours` と `theirs` は、どちらも `base` から変えたもの。
///
/// 足したものも外したものも、両方の分を残す。
pub fn merge<T: Clone + PartialEq>(
    ours: &[T],
    base: &[T],
    theirs: &[T],
    is_same: impl Fn(&T, &T) -> bool,
) -> Vec<T> {
    if theirs == base {
        return ours.to_vec();
    }
    let has = |all: &[T], one: &T| all.iter().any(|other| is_same(other, one));
    let kept = theirs.iter().filter(|one| has(ours, one) || !has(base, one));
    let added = ours.iter().filter(|one| !has(base, one) && !has(theirs, one));
    kept.chain(added).cloned().collect()
}

/// `folders` を並べたファイルの中身。`old` があれば、その並びだけを差し替える。
///
/// `is_same` は、2 つの書き方が同じフォルダを指すか。並びは `folders` のとおりにし、前からあるものは、前の書き方のまま残す。
pub fn write(
    old: Option<&str>,
    folders: &[Folder],
    is_same: impl Fn(&str, &str) -> bool,
) -> Result<String, String> {
    let Some(old) = old.filter(|old| !old.trim().is_empty()) else {
        let lines: Vec<_> = folders.iter().map(write_line).collect();
        return Ok(format!("{{\n{INDENT}\"{FOLDERS}\": {}\n}}\n", list(&lines, INDENT)));
    };
    let blank = jsonc::blank(old);
    let mut members = members(&blank)?;
    let place = members.remove(FOLDERS);
    let before = place.clone().map(|place| entries(&blank, place)).transpose()?.unwrap_or_default();
    let place_of = |entry: &Entry| {
        entry.folder.as_ref().and_then(|old| folders.iter().position(|new| is_same(&old.path, &new.path)))
    };
    let mut known: Vec<Option<Line<'_>>> = vec![None; folders.len()];
    // 開けないものは、このエディタでは見えていない。外したことにせず、前にあるものの後ろに残す
    let mut strangers: Vec<Vec<Line<'_>>> = vec![Vec::new(); folders.len() + 1];
    let mut before_it = 0;
    for (n, entry) in before.iter().enumerate() {
        match place_of(entry) {
            Some(at) => {
                known[at].get_or_insert(Line::Old(n));
                before_it = at + 1;
            }
            None if entry.folder.is_none() => strangers[before_it].push(Line::Old(n)),
            None => {}
        }
    }
    let known = known.into_iter().zip(folders).map(|(line, folder)| Some(line.unwrap_or(Line::New(folder))));
    let groups = std::iter::once(None).chain(known).zip(strangers);
    let lines: Vec<Line<'_>> =
        groups.flat_map(|(line, strangers)| line.into_iter().chain(strangers)).collect();
    let indent = indent_of(old);
    let text = |line: &Line<'_>| match line {
        Line::Old(n) => old[before[*n].place.clone()].to_owned(),
        Line::New(folder) => write_line(folder),
    };
    let list = list(&lines.iter().map(text).collect::<Vec<_>>(), indent);
    Ok(match place {
        Some(place) => {
            let rebuilt = format!("{}{list}{}", &old[..place.start], &old[place.end..]);
            // 間のコメントを残せるなら残す
            let patched = patch(old, &before, &lines, place, indent);
            patched.filter(|patched| written(patched) == written(&rebuilt)).unwrap_or(rebuilt)
        }
        None => {
            let (head, rest) = old.split_at(blank.find('{').map_or(0, |at| at + 1));
            let comma = if members.is_empty() { "\n" } else { "," };
            format!("{head}\n{indent}\"{FOLDERS}\": {list}{comma}{rest}")
        }
    })
}

/// 並びの 1 つずつの、書いてあるままの文字。
fn written(text: &str) -> Option<Vec<&str>> {
    let all = all_entries(text).ok()??;
    Some(all.into_iter().map(|entry| &text[entry.place]).collect())
}

/// 新しい並びの 1 つ。
#[derive(Clone, Copy)]
enum Line<'a> {
    /// 前からあるものの番号。
    Old(usize),
    New(&'a Folder),
}

/// 前からあるものの順が変わらず、足すものが終わりだけなら、変わる所だけを書き換える。
fn patch(
    old: &str,
    before: &[Entry],
    lines: &[Line<'_>],
    place: Range<usize>,
    indent: &str,
) -> Option<String> {
    let mut kept = Vec::new();
    let mut added = Vec::new();
    for line in lines {
        match line {
            Line::Old(n) if added.is_empty() && kept.last().is_none_or(|last| last < n) => kept.push(*n),
            Line::Old(_) => return None,
            Line::New(folder) => added.push(write_line(folder)),
        }
    }
    let code = jsonc::uncommented(old);
    let comma_after = |n: usize| {
        let end = before.get(n + 1).map_or(place.end, |next| next.place.start);
        let from = before[n].place.end;
        code[from..end].find(',').map(|at| from + at)
    };
    let last = *kept.last()?;
    let ends_with_comma = comma_after(before.len() - 1).is_some();
    // 前から順に、替える所と替えるもの
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for n in (0..before.len()).filter(|n| !kept.contains(n)) {
        let Entry { place, .. } = &before[n];
        let end = comma_after(n).map_or(place.end, |comma| comma + 1);
        edits.push((whole_line(old, place.start..end), String::new()));
    }
    let comma = comma_after(last);
    if added.is_empty() {
        if let Some(comma) = comma.filter(|_| !ends_with_comma) {
            edits.push((comma..comma + 1, String::new()));
        }
    } else {
        let end = before[last].place.end;
        if comma.is_none() {
            edits.push((end..end, ",".into()));
        }
        // 後ろに続くコメントは、その行のもの
        let from = comma.map_or(end, |comma| comma + 1);
        let rest = code[from..place.end].find('\n').filter(|n| code[from..from + n].trim().is_empty());
        let at = from + rest.unwrap_or(0);
        let lines: Vec<_> = added.iter().map(|line| format!("\n{indent}{indent}{line}")).collect();
        edits.push((at..at, lines.join(",") + if ends_with_comma { "," } else { "" }));
    }
    edits.sort_by_key(|(range, _)| (range.start, range.end));
    let mut new = String::with_capacity(old.len());
    let mut at = 0;
    for (range, text) in edits {
        new.push_str(old.get(at..range.start)?);
        new.push_str(&text);
        at = range.end;
    }
    Some(new + &old[at..])
}

/// 消した後に空の行が残るなら、行ごと。
fn whole_line(text: &str, range: Range<usize>) -> Range<usize> {
    let start = text[..range.start].rfind('\n').filter(|at| text[at + 1..range.start].trim().is_empty());
    let rest = &text[range.end..];
    let end = rest.find('\n').filter(|at| rest[..*at].trim().is_empty());
    match (start, end) {
        (Some(start), Some(end)) => start..range.end + end,
        _ => range,
    }
}

/// 並びの 1 つと、それの書いてある所。
struct Entry {
    place: Range<usize>,
    /// 開けないものなら無い。
    folder: Option<Folder>,
}

/// いちばん外の名前と、その値の書いてある所。
fn members(blank: &str) -> Result<BTreeMap<String, Range<usize>>, String> {
    let all: BTreeMap<String, &RawValue> = serde_json::from_str(blank).map_err(|e| e.to_string())?;
    Ok(all.into_iter().map(|(name, value)| (name, place_in(blank, value))).collect())
}

fn entries(blank: &str, place: Range<usize>) -> Result<Vec<Entry>, String> {
    let all: Vec<&RawValue> =
        serde_json::from_str(&blank[place]).map_err(|_| "its \"folders\" is not a list")?;
    let entry = |raw: &&RawValue| {
        let value: Map<String, Value> = serde_json::from_str(raw.get()).unwrap_or_default();
        let text = |key| value.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
        Entry {
            place: place_in(blank, raw),
            folder: text("path").map(|path| Folder { path, name: text("name") }),
        }
    };
    Ok(all.iter().map(entry).collect())
}

/// `part` が `whole` の中のどこか。
fn place_in(whole: &str, part: &RawValue) -> Range<usize> {
    let part = part.get();
    let start = part.as_ptr().addr() - whole.as_ptr().addr();
    start..start + part.len()
}

fn write_line(folder: &Folder) -> String {
    let mut value = Map::new();
    value.extend(folder.name.iter().map(|name| ("name".to_owned(), Value::from(name.as_str()))));
    value.insert("path".into(), folder.path.as_str().into());
    let fields: Vec<_> = value.iter().map(|(key, value)| format!("\"{key}\": {value}")).collect();
    format!("{{ {} }}", fields.join(", "))
}

/// 1 段だけ下げた所に書く並び。
fn list(lines: &[String], indent: &str) -> String {
    if lines.is_empty() {
        return "[]".into();
    }
    let lines: Vec<_> = lines.iter().map(|line| format!("{indent}{indent}{line}")).collect();
    format!("[\n{}\n{indent}]", lines.join(",\n"))
}

/// 1 段の字下げ。
fn indent_of(text: &str) -> &str {
    let indent = |line: &str| line.len() - line.trim_start_matches([' ', '\t']).len();
    let lines = text.lines().filter(|line| !line.trim().is_empty());
    lines.map(|line| &line[..indent(line)]).find(|indent| !indent.is_empty()).unwrap_or(INDENT)
}
