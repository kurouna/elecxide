//! 元: elecxzy src/plugins/PluginHost.load.test.ts、PluginHost.test.ts (`sanitizeMessage`)。

use constants::plugin::{MAX_COMMANDS, MAX_DOC};
use plugin::Manifest;
use proptest::prelude::*;

fn refused(json: &str) -> String {
    Manifest::from_json(json).expect_err(json)
}

#[test]
fn a_plugin_names_itself_and_its_commands() {
    let json =
        r#"{"name":"Case","version":"1.2","commands":[{"name":"up-case","description":"Up"},{"name":"x2"}]}"#;
    let m = Manifest::from_json(json).expect("manifest");
    assert_eq!((m.name.as_str(), m.version.as_str()), ("Case", "1.2"));
    let commands: Vec<_> = m.commands.iter().map(|c| (c.name.as_str(), c.description.as_str())).collect();
    assert_eq!(commands, [("up-case", "Up"), ("x2", "")]);
}

#[test]
fn a_name_that_cannot_be_typed_like_the_others_is_refused() {
    for name in ["", "Upper", "1up", "a b", "a_b", "-a", "a-", "大文字", "a\\u0000", &"a".repeat(65)] {
        let said = refused(&format!(r#"{{"commands":[{{"name":"{name}"}}]}}"#));
        assert!(said.contains("cannot be a command name"), "{name}: {said}");
    }
}

#[test]
fn what_is_missing_or_misspelt_is_said() {
    for (json, said) in [
        ("[]", "The description must be an object"),
        ("{", "The description is not valid JSON"),
        ("{}", "It has no commands"),
        (r#"{"commands":{}}"#, "The description: commands must be a list"),
        (r#"{"command":"a"}"#, r#"The description has an unknown field "command""#),
        (r#"{"commands":["a"]}"#, "A command must be an object"),
        (r#"{"commands":[{"description":"a"}]}"#, "A command has no name"),
        (r#"{"commands":[{"name":1}]}"#, "A command: name must be a string"),
        (r#"{"commands":[{"name":"a"},{"name":"a"}]}"#, "It has two commands named a"),
    ] {
        assert!(refused(json).starts_with(said), "{json}: {}", refused(json));
    }
    let many: Vec<_> = (0..=MAX_COMMANDS).map(|n| format!(r#"{{"name":"a{n}"}}"#)).collect();
    assert!(refused(&format!(r#"{{"commands":[{}]}}"#, many.join(","))).contains("over"));
}

/// 説明は `M-x` の 1 行に出る。
#[test]
fn a_description_is_one_short_line_of_visible_characters() {
    let read = |doc: &str| {
        let json = serde_json::json!({ "commands": [{ "name": "a", "description": doc }] }).to_string();
        Manifest::from_json(&json).expect("manifest").commands.remove(0).description
    };
    assert_eq!(read("  a\u{0}\n\tb\u{202e}c  "), "a b c");
    let long = read(&"あ".repeat(MAX_DOC + 1));
    assert_eq!((long.chars().count(), long.ends_with('…')), (MAX_DOC, true));
    assert_eq!(read(&"あ".repeat(MAX_DOC)).chars().count(), MAX_DOC);
}

proptest! {
    #[test]
    fn any_text_is_read_or_refused(json in r#"([\[\]{}:,"\\]|"commands"|"name"|a|1|null){0,40}"#) {
        _ = Manifest::from_json(&json);
    }
}
