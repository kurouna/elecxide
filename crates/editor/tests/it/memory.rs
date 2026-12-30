//! 元: elecxzy `utils/savePlace.test.ts`、`hooks/useBookmarks.test.ts`、`useBufferManager` の最近のファイル

use editor::{Effect, Outcome, Store};
use serde_json::{Map, Value, json};
use settings::Settings;
use testkit::{Harness, root};

/// 書き残すことの、いちばん新しい値。
fn kept(h: &Harness, name: &str) -> Value {
    let kept = h.effects.iter().rev().find_map(|e| match e {
        Effect::Remember { store: Store::State, key, value } if *key == name => Some(value.clone()),
        _ => None,
    });
    kept.unwrap_or(Value::Null)
}

fn full(name: &str) -> String {
    root().join(name).to_string_lossy().into_owned()
}

fn state(value: Value) -> Map<String, Value> {
    value.as_object().expect("object").clone()
}

#[test]
fn opened_files_are_recent() {
    let mut h = Harness::new("|");
    h.open("a.txt", "a|");
    h.open("b.txt", "b|");
    h.open("a.txt", "a|");
    let recent = kept(&h, "recentFiles");
    assert_eq!(recent.as_array().expect("array")[..2], [json!(full("a.txt")), json!(full("b.txt"))]);
    h.keys("C-x C-f").type_text("new.txt").keys("Enter");
    assert_eq!(kept(&h, "recentFiles"), recent, "まだ無いファイルは入れない");
    h.type_text("x").keys("C-x C-s");
    assert_eq!(kept(&h, "recentFiles")[0], json!(full("new.txt")));
}

#[test]
fn a_recent_file_is_picked() {
    let mut h = Harness::new("|");
    h.keys("C-c c");
    h.write("one.txt", "1");
    h.write("two.txt", "2");
    h.editor.restore(&state(json!({ "recentFiles": [full("one.txt"), full("two.txt")] })));
    h.keys("C-c c").type_text("two").keys("Enter");
    assert_eq!(h.text(), "2");
}

#[test]
fn a_reopened_file_starts_where_it_was_left() {
    let mut h = Harness::new("|");
    h.open("a.txt", "one\nt日wo|\nthree");
    h.keys("C-b C-x k Enter");
    assert_eq!(kept(&h, "savedPlaces"), json!([{ "path": full("a.txt"), "line": 1, "column": 5 }]));
    h.keys("C-x C-f").type_text("a.txt").keys("Enter");
    assert_eq!(h.state(), "one\nt日w|o\nthree");
    h.keys("M-< C-x k Enter");
    assert_eq!(kept(&h, "savedPlaces"), json!([]), "先頭なら覚えない");
}

#[test]
fn places_are_kept_when_quitting() {
    let mut h = Harness::new("|");
    h.open("a.txt", "one|");
    h.open("b.txt", "two|");
    h.keys("C-x C-c");
    assert!(h.has_quit());
    assert_eq!(kept(&h, "savedPlaces").as_array().map(Vec::len), Some(2));
}

#[test]
fn a_place_past_the_end_is_pulled_back() {
    for (line, column, expected) in [(0, 99, "ab|\nc"), (9, 0, "|ab\nc")] {
        let mut h = Harness::new("|");
        h.write("a.txt", "ab\nc");
        let place = json!({ "path": full("a.txt"), "line": line, "column": column });
        h.editor.restore(&state(json!({ "savedPlaces": [place, 3, { "path": 1 }] })));
        h.keys("C-x C-f").type_text("a.txt").keys("Enter");
        assert_eq!(h.state(), expected);
    }
}

#[test]
fn places_can_be_turned_off() {
    let mut h = Harness::with_settings(Settings { save_place: false, ..Settings::default() });
    h.open("a.txt", "one|");
    h.keys("C-x k Enter");
    assert_eq!(kept(&h, "savedPlaces"), Value::Null);
}

#[test]
fn bookmarks_are_set_listed_and_removed() {
    let mut h = Harness::new("|");
    h.keys("C-x r l");
    assert_eq!(h.message(), "No bookmarks yet (C-x r m to add one)");
    h.open("a.txt", "a|");
    h.keys("C-x r m");
    assert_eq!(h.message(), format!("Bookmark set: {}", full("a.txt")));
    h.keys("C-x r m");
    assert_eq!(h.message(), format!("Already bookmarked: {}", full("a.txt")));
    h.open("b.txt", "b|");
    h.command("bookmark-toggle").keys("C-c b");
    assert_eq!(h.text(), format!("a.txt  {}\nb.txt  {}", full("a.txt"), full("b.txt")));
    h.keys("n Enter");
    assert_eq!(h.text(), "b");
    h.keys("C-c b d");
    assert_eq!(h.text(), format!("b.txt  {}", full("b.txt")));
    assert_eq!(kept(&h, "bookmarks"), json!([full("b.txt")]));
    h.keys("d d");
    assert_eq!((h.text().as_str(), h.message()), ("", "No bookmark here"));
}

#[test]
fn a_command_reports_how_it_ended() {
    let mut h = Harness::new("a|");
    let mut run = |name: &str, args: &[&str]| {
        let args = args.iter().map(|&a| a.to_owned()).collect();
        h.editor.execute(name, None, args, &mut h.host)
    };
    assert_eq!(run("beginning-of-buffer", &[]), Outcome::Done(None));
    assert_eq!(run("undo", &[]), Outcome::Failed("No further undo information".into()));
    assert_eq!(run("nothing", &[]), Outcome::Failed("Unknown command: nothing".into()));
    assert_eq!(run("goto-line", &["x"]), Outcome::Failed("Please enter a number".into()));
    let too_many = "Too many arguments for goto-line";
    assert_eq!(run("goto-line", &["1", "2"]), Outcome::Failed(too_many.into()));
    assert_eq!(run("goto-line", &[]), Outcome::Asking("Goto line: ".into()));
}
