//! 元: elecxzy src/plugins/PluginHost.test.ts、PluginHost.security.test.ts。

use constants::plugin::{MAX_ERROR_LINES, MAX_MESSAGE, MAX_OUTPUT_VALUES};
use plugin::{Edit, Output, readable};
use proptest::prelude::*;

fn refused(json: &str) -> String {
    Output::from_json(json).expect_err(json)
}

#[test]
fn a_result_is_read() {
    let json =
        r#"{"edits":[{"start":1,"end":2,"text":"x"},{"text":"y"}],"cursor":3,"mark":1,"message":"done"}"#;
    let expected = Output {
        edits: vec![Edit { range: Some(1..2), text: "x".into() }, Edit { range: None, text: "y".into() }],
        cursor: Some(3),
        mark: Some(1),
        message: Some("done".into()),
        error: None,
    };
    assert_eq!(Output::from_json(json), Ok(expected));
}

#[test]
fn nothing_to_do_is_a_result() {
    for json in ["{}", r#"{"edits":[]}"#, r#"{"edits":null,"cursor":null,"message":""}"#] {
        assert_eq!(Output::from_json(json), Ok(Output::default()), "{json}");
    }
}

#[test]
fn a_failure_without_a_reason_is_still_a_failure() {
    assert_eq!(Output::from_json(r#"{"error":""}"#).expect("read").error.as_deref(), Some("It failed"));
}

#[test]
fn what_is_wrong_is_said() {
    for (json, said) in [
        ("1", "The result must be an object"),
        ("", "The result is not valid JSON"),
        (r#"{"edit":[]}"#, r#"The result has an unknown field "edit""#),
        (r#"{"edits":{}}"#, "The result: edits must be a list"),
        (r#"{"edits":[1]}"#, "An edit must be an object"),
        (r#"{"edits":[{"start":1,"text":""}]}"#, "An edit: write both start and end"),
        (r#"{"edits":[{"start":1,"end":2}]}"#, "An edit: text is missing"),
        (r#"{"edits":[{"start":-1,"end":2,"text":""}]}"#, "An edit: start must be a whole number"),
        (r#"{"edits":[{"start":1.5,"end":2,"text":""}]}"#, "An edit: start must be a whole number"),
        (r#"{"edits":[{"start":"1","end":2,"text":""}]}"#, "An edit: start must be a whole number"),
        (r#"{"edits":[{"text":1}]}"#, "An edit: text must be a string"),
        (r#"{"message":1}"#, "The result: message must be a string"),
        (r#"{"mark":1}"#, "The result: mark needs cursor"),
    ] {
        assert!(refused(json).starts_with(said), "{json}: {}", refused(json));
    }
}

#[test]
fn a_message_is_one_line_of_visible_characters() {
    let json = serde_json::json!({ "message": format!("a\u{1b}[31m\n{}", "あ".repeat(9999)) }).to_string();
    let message = Output::from_json(&json).expect("read").message.expect("message");
    assert!(message.starts_with("a [31m あ"), "{message}");
    assert_eq!(message.chars().count(), MAX_MESSAGE);
}

/// 値は書かれた文字の何十倍ものメモリを使う。読む前に数えて断る。文字列の中の記号は数えない。
#[test]
fn too_many_values_are_refused_before_they_are_read() {
    let many = format!(r#"{{"edits":[{}{{}}]}}"#, "{},".repeat(MAX_OUTPUT_VALUES));
    assert!(refused(&many).contains("values"), "{}", refused(&many));
    let text = r#"\"{,["#.repeat(MAX_OUTPUT_VALUES);
    let one = format!(r#"{{"edits":[{{"text":"{text}"}}]}}"#);
    assert_eq!(Output::from_json(&one).expect("read").edits.len(), 1);
}

#[test]
fn deep_nesting_does_not_use_up_the_stack() {
    assert!(refused(&"[".repeat(100_000)).contains("not valid JSON"));
}

proptest! {
    #[test]
    fn any_text_is_read_or_refused(
        json in r#"([\[\]{}:,"\\]|"edits"|"start"|"end"|"text"|"cursor"|あ|-1|1e99|null){0,40}"#,
    ) {
        _ = Output::from_json(&json);
    }
}

/// 行と桁はそのまま残る。下の行の `^` が、悪い所を指し続ける。
#[test]
fn errors_are_made_readable() {
    assert_eq!(readable("bad\n  2 | (\u{202e}\u{1b}x\tあ)\r\n    |  ^"), "bad\n  2 | (  x あ)\n    |  ^");
    assert_eq!(readable("a\u{2028}b\u{2066}c\u{61c}d\u{200b}e\0"), "a b c d e ");
    assert_eq!(readable(""), "");
    let long = readable(&format!("{}\n", "あ".repeat(MAX_MESSAGE + 1)).repeat(MAX_ERROR_LINES + 1));
    assert_eq!(long.lines().count(), MAX_ERROR_LINES);
    assert!(long.lines().all(|line| line.chars().count() == MAX_MESSAGE));
}
