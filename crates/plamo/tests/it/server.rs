//! 元: elecxzy `electron/main/translate/sse.test.ts`、`TranslateService.test.ts` の「外部サーバー」。

use plamo::Prompt;
use plamo::server::{self, Completion, End, Part};
use proptest::prelude::*;

use crate::{cut, cuts};

const STREAM: &str = "data: {\"index\":0,\"content\":\"素早い\",\"stop\":false}\r\n\n\
    data: {\"content\":\"キツネ\"}\n: comment\nevent: x\ndata: [DONE]\ndata: null\n\
    data: {\"content\":5}\ndata: {\"content\":\"\",\"stop\":true,\"stop_type\":\"limit\"}";

fn read(parts: &[&[u8]]) -> Vec<Part> {
    let mut completion = Completion::default();
    let mut all: Vec<_> = parts.iter().flat_map(|part| completion.take(part)).collect();
    all.extend(completion.finish());
    all
}

fn part(text: &str, end: Option<End>) -> Part {
    Part { text: text.into(), end }
}

#[test]
fn a_stream_is_read_line_by_line() {
    let expected = [part("素早い", None), part("キツネ", None), part("", None), part("", Some(End::Cut))];
    assert_eq!(read(&[STREAM.as_bytes()]), expected);
    assert_eq!(
        read(&[b"data:{\"content\":\"a\",\"stop\":true,\"stop_type\":\"eos\"}\n"]),
        [part("a", Some(End::Whole))]
    );
}

/// 途中が欠けた訳を、できたものとして渡さない。elecxzy は、壊れた行を黙って飛ばす。
#[test]
fn a_stream_that_went_wrong_ends_with_the_reason() {
    let failed = |why: &str| part("", Some(End::Failed(why.into())));
    let long = [b"data: ".as_slice(), &vec![b'x'; 2 << 20], b"\n"].concat();
    for (line, why) in [
        (&b"data: {\"error\":{\"code\":500,\"message\":\"out of\\nmemory\"}}\n"[..], "out of memory"),
        (b"data: {\"error\":\"x\"}\n", "an error"),
        (b"data: {\"content\":\n", "a broken line"),
        (&long, "a line that is too long"),
    ] {
        assert_eq!(read(&[line])[0], failed(why), "{why}");
    }
    assert_eq!(read(&[b"data: {\"content\":\"a\",\"error\":null}\n"]), [part("a", None)]);
}

#[test]
fn what_is_asked_is_json() {
    let asked = server::complete(&Prompt("a\"b".into()), 256);
    let expected = r#"{"prompt":"a\"b","stream":true,"temperature":0,"n_predict":256,"stop":["<|plamo:tag|>","<|plamo:bos|>"],"cache_prompt":true}"#;
    assert_eq!((asked.path, asked.body.as_deref()), ("/completion", Some(expected)));
    let asked = server::tokenize("あ");
    assert_eq!(asked.body.as_deref(), Some(r#"{"content":"あ","add_special":true}"#));
    assert_eq!((server::health().body, server::props().path), (None, "/props"));
}

#[test]
fn tokens_are_counted() {
    assert_eq!(server::count(br#"{"tokens":[1,2,3]}"#), Some(3));
    for wrong in [&b"[]"[..], b"{\"tokens\":3}", b"oops", b""] {
        assert_eq!(server::count(wrong), None);
    }
}

#[test]
fn only_plamo_translate_is_used() {
    let props = |model: &str, context: &str| {
        let body =
            format!(r#"{{"model_path":"{model}","default_generation_settings":{{"n_ctx":{context}}}}}"#);
        server::context_of(body.as_bytes())
    };
    assert_eq!(props("C:/m/PLaMo-3-Translate-2b.gguf", "4096"), Some(4096));
    assert_eq!(props("plamo-3-translate", "0"), Some(16_384));
    assert_eq!(props("llama-3.gguf", "4096"), None);
    assert_eq!(server::context_of(b"{}"), None);
}

#[test]
fn an_answer_is_given_room() {
    // 短い原文にも余裕を残し、長い原文には 4 倍まで
    assert_eq!(server::room(16_384, 10, 100), Some(256));
    assert_eq!(server::room(16_384, 1000, 2000), Some(4000));
    assert_eq!(server::room(2048, 1000, 1500), Some(548));
    assert_eq!(server::room(2048, 1000, 2048 - 64), Some(64));
    assert_eq!(server::room(2048, 1000, 2048 - 63), None);
    assert_eq!(server::room(2048, usize::MAX, 9999), None);
}

#[test]
fn a_failure_is_one_line() {
    assert_eq!(
        server::failure(500, br#"{"error":{"message":"the slot\nis busy"}}"#),
        "HTTP 500: the slot is busy"
    );
    assert_eq!(server::failure(404, b"<html>"), "HTTP 404");
    let long = format!(r#"{{"error":{{"message":"{}"}}}}"#, "あ".repeat(999));
    assert_eq!(server::failure(400, long.as_bytes()).chars().count(), "HTTP 400: ".len() + 200);
}

proptest! {
    #[test]
    fn it_reads_the_same_however_it_is_cut(cuts in cuts()) {
        prop_assert_eq!(read(&cut(STREAM.as_bytes(), &cuts)), read(&[STREAM.as_bytes()]));
    }

    #[test]
    fn noise_never_breaks_it(parts in prop::collection::vec("(data: |\\{|\\}|\"content\"|\"stop\":|true|[,:\n\r\"x]){0,12}", 0..10)) {
        let parts: Vec<_> = parts.iter().map(String::as_bytes).collect();
        _ = read(&parts);
    }
}
