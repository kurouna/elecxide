//! 左右に並べた比較。元: elecxzy `src/utils/diff/DiffSession.test.ts`、`dirDiff.test.ts`、
//! `src/keybinds/DiffCommands.test.ts`

mod folders;
mod session;

use editor::{Row, WindowFrame};
use testkit::{Harness, root};

fn path(name: &str) -> String {
    root().join(name).to_string_lossy().into_owned()
}

/// 2 つのファイルを比べている所から始める。
fn compared(a: &str, b: &str) -> Harness {
    let mut h = Harness::default();
    h.write("a.txt", a);
    h.write("b.txt", b);
    h.execute("diff", &[&path("a.txt"), &path("b.txt")]);
    h
}

/// 左右のペイン。
fn sides(h: &Harness) -> [WindowFrame; 2] {
    let frame = h.frame();
    let windows: Vec<_> = frame.windows.into_iter().filter(|w| !w.is_panel).collect();
    windows.try_into().expect("two panes")
}

/// 印と本文。空けた段は `.`。
fn shown(w: &WindowFrame) -> Vec<String> {
    let line = |r: &Row| match (r.is_inserted, r.sign) {
        (true, _) => ".".to_owned(),
        (false, sign) => format!("{}{}", sign.map_or(' ', |(c, _)| c), r.text),
    };
    w.rows.iter().map(line).collect()
}

/// 左右のカーソルのある行の番号。
fn cursors(h: &Harness) -> [usize; 2] {
    sides(h).map(|w| w.rows[w.cursor.expect("cursor").row].line)
}

fn texts(h: &Harness) -> [String; 2] {
    sides(h).map(|w| h.editor.buffer_of(w.buffer).expect("buffer").text().to_string())
}

fn names(h: &Harness) -> Vec<String> {
    sides_names(h.frame().windows)
}

fn sides_names(windows: Vec<WindowFrame>) -> Vec<String> {
    windows.into_iter().map(|w| w.mode_line.name).collect()
}

fn label(h: &Harness) -> String {
    let active = h.frame().windows.into_iter().find(|w| w.is_active).expect("active");
    active.mode_line.comparison.unwrap_or_default()
}
