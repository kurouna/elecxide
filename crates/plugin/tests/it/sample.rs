//! Rust で書いた見本 (`examples/plugins/shout`) が、約束のとおりに受け答えする。

use plugin::{Brake, Manifest, Output};

use crate::input;

#[path = "../../../../examples/plugins/shout/src/shout.rs"]
mod shout;

fn run(command: &str, marked: &str) -> plugin::Change {
    let input = plugin::Input { command: command.into(), ..input(marked) };
    let output = Output::from_json(&shout::run(&input.to_json())).expect("result");
    output.check(&input, &Brake::default()).expect("fits")
}

#[test]
fn the_sample_keeps_the_promise() {
    let manifest = Manifest::from_json(&shout::describe()).expect("manifest");
    let names: Vec<_> = manifest.commands.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["shout", "count-letters"]);
    assert_eq!(run("shout", "あ¦é|a").edits, [(3..5, "É".into())]);
    assert_eq!(run("shout", "|aB").edits, [(0..1, "A".into())]);
    assert_eq!(run("count-letters", "|a 1あ").message.as_deref(), Some("2 letters"));
}

#[test]
fn the_sample_tells_what_went_wrong() {
    let said = Output::from_json(&shout::run("{}")).expect("result").error;
    assert_eq!(said.as_deref(), Some("There is no text"));
}
