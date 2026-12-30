mod brake;
mod change;
mod input;
mod manifest;
mod output;
mod sample;

use plugin::Input;

/// `あ|い` のように書いた本文。`|` がカーソル、`¦` が選択のもう一方の端。
fn input(marked: &str) -> Input {
    let cursor = marked.replace('¦', "").find('|').expect("cursor");
    let mark = marked.replace('|', "").find('¦');
    Input {
        command: "shout".into(),
        text: marked.replace(['|', '¦'], "").into(),
        cursor,
        selection: mark.map(|m| m.min(cursor)..m.max(cursor)).filter(|r| !r.is_empty()),
        file_name: Some("a.txt".into()),
        language: "Text".into(),
    }
}
