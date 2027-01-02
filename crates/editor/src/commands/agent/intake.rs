//! 相手から届いたものを、取り込む前に整える。
//!
//! 見せ方も使い方も 1 つではないので、使う所ごとに直すと、どこかで忘れる。入る所で 1 度だけ直す。

use std::path::{Component, Path, PathBuf};

use ::agent::{Choice, Event, Knob, ToolChange, ToolContent, one_line};
use constants::agent::TITLE_CHARS;

use crate::environment::paths;

/// 1 行に収めた題。相手の書いたものなので、見えない文字も見せる。
pub(super) fn title_of(title: &str) -> String {
    let title = one_line(title);
    match title.char_indices().nth(TITLE_CHARS) {
        Some((end, _)) => format!("{}…", &title[..end]),
        None => title,
    }
}

/// `root` で働く相手から届いたもの。相手に返す番号と値は、そのまま残す。
pub(super) fn plain(mut event: Event, root: &Path) -> Event {
    match &mut event {
        Event::Knobs(knobs) => knobs.iter_mut().for_each(name_plainly),
        Event::Tool(tool) => fold_paths(tool, root),
        Event::Asked(question) => fold_paths(&mut question.tool, root),
        _ => {}
    }
    event
}

fn name_plainly(knob: &mut Knob) {
    let name = |name: &str, id: &str| Some(title_of(name)).filter(|n| !n.is_empty()).unwrap_or(title_of(id));
    knob.name = name(&knob.name, &knob.id);
    for Choice { id, name: shown, about } in &mut knob.choices {
        (*shown, *about) = (name(shown, id), title_of(about));
    }
}

/// `..` のあるパスを畳む。同じファイルを 2 つに数えず、git の言う名前とも比べられる。ほかは、題の中の名前と同じ形のまま残す。
fn fold_paths(tool: &mut ToolChange, root: &Path) {
    let fold = |path: &mut PathBuf| {
        if path.components().any(|part| part == Component::ParentDir) {
            *path = paths::clean(&paths::join(root, path));
        }
    };
    tool.places.iter_mut().flatten().for_each(|place| fold(&mut place.path));
    for content in tool.content.iter_mut().flatten() {
        if let ToolContent::Change(change) = content {
            fold(&mut change.path);
        }
    }
}
