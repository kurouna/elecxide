use serde_json::{Value, json};

use crate::input;

fn written(marked: &str) -> Value {
    serde_json::from_str(&input(marked).to_json()).expect("json")
}

#[test]
fn everything_a_plugin_may_know_is_written() {
    let expected = json!({
        "command": "shout", "text": "あ\"b\"\n", "cursor": 5, "selection": { "start": 3, "end": 5 },
        "fileName": "a.txt", "language": "Text",
    });
    assert_eq!(written("あ¦\"b|\"\n"), expected);
}

#[test]
fn an_empty_selection_is_no_selection() {
    assert_eq!(written("a¦|b")["selection"], Value::Null);
}
