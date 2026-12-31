//! 元: elecxzy `TranslateService.test.ts` の「訳し方」と「空の訳文」。エンジンは、試験が演じる。

use constants::translate::MAX_CHARS;
use proptest::prelude::*;
use translate::{Answer, Engine, Event, Halt, Job, Language, Passage, Style, Translation, check, translate};

type Reply = Box<dyn FnMut(&Passage<'_>) -> Result<Answer, Halt>>;

/// 渡された片と、文体と、前の片。
type Heard = (String, Option<Style>, Vec<(String, String)>);

struct Fake {
    is_ready: bool,
    prepared: Result<(), Halt>,
    reply: Reply,
    heard: Vec<Heard>,
}

impl Fake {
    fn new(reply: impl FnMut(&Passage<'_>) -> Result<Answer, Halt> + 'static) -> Self {
        Self { is_ready: true, prepared: Ok(()), reply: Box::new(reply), heard: Vec::new() }
    }

    /// 括弧で囲んで返す。
    fn bracketing() -> Self {
        Self::new(|p| Ok(whole(format!("[{}]", p.text))))
    }
}

fn whole(text: String) -> Answer {
    Answer { text, is_cut: false }
}

impl Engine for Fake {
    fn is_ready(&mut self) -> bool {
        self.is_ready
    }

    fn prepare(&mut self) -> Result<(), Halt> {
        self.prepared.clone()
    }

    fn translate(&mut self, passage: &Passage<'_>, hear: &mut dyn FnMut(&str)) -> Result<Answer, Halt> {
        self.heard.push((passage.text.into(), passage.style, passage.history.to_vec()));
        let answer = (self.reply)(passage)?;
        // 1 文字ずつ届く
        answer.text.chars().for_each(|c| hear(c.encode_utf8(&mut [0; 4])));
        Ok(answer)
    }
}

fn job(text: &str, target: &str) -> Job {
    Job { text: text.into(), target: Language::find(target).expect("language"), style: None }
}

fn run(job: &Job, engine: &mut Fake) -> (Result<Translation, Halt>, Vec<Event>) {
    let mut events = Vec::new();
    let result = translate(job, engine, &mut |event| events.push(event));
    (result, events)
}

fn streamed(events: &[Event]) -> String {
    events.iter().filter_map(|e| if let Event::Text(text) = e { Some(&**text) } else { None }).collect()
}

#[test]
fn only_the_words_are_translated() {
    let (done, events) = run(&job("  A\n\n\n\tB\nC\n", "ja"), &mut Fake::bracketing());
    let done = done.expect("translated");
    assert_eq!(done.text, "  [A]\n\n\n\t[B\nC]\n");
    assert_eq!(streamed(&events), done.text);
    assert_eq!(done.summary(Language::find("ja").expect("ja")), "Translated into Japanese");
}

#[test]
fn progress_counts_the_blocks() {
    let (_, events) = run(&job("A\n\nB", "ja"), &mut Fake::bracketing());
    let counts: Vec<_> = events
        .iter()
        .filter_map(|e| if let Event::Progress { done, total } = e { Some((*done, *total)) } else { None })
        .collect();
    assert_eq!(counts, [(0, 2), (1, 2), (2, 2)]);
    assert!(!events.contains(&Event::Starting), "起きているエンジンは、起こさない");
}

#[test]
fn a_sleeping_engine_is_started_first() {
    let mut engine = Fake::bracketing();
    engine.is_ready = false;
    let (_, events) = run(&job("A", "ja"), &mut engine);
    assert_eq!(events[..2], [Event::Starting, Event::Progress { done: 0, total: 1 }]);

    engine.prepared = Err(Halt::Failed("no engine".into()));
    engine.heard.clear();
    let (failed, events) = run(&job("A", "ja"), &mut engine);
    assert_eq!((failed, events), (Err(Halt::Failed("no engine".into())), vec![Event::Starting]));
    assert!(engine.heard.is_empty());
}

#[test]
fn the_last_two_pairs_go_along() {
    let mut engine = Fake::bracketing();
    _ = run(&job("A\n\nB\n\nC\n\nD", "ja"), &mut engine);
    let pair = |s: &str| (s.to_owned(), format!("[{s}]"));
    let history: Vec<_> = engine.heard.into_iter().map(|(_, _, history)| history).collect();
    assert_eq!(history, [vec![], vec![pair("A")], vec![pair("A"), pair("B")], vec![pair("B"), pair("C")]]);
}

#[test]
fn an_empty_answer_keeps_the_words_and_is_counted() {
    let mut engine =
        Fake::new(|p| Ok(whole(if p.text == "B" { " \n".into() } else { format!("[{}]", p.text) })));
    let (done, events) = run(&job("A\n\nB\n\nC", "en"), &mut engine);
    let done = done.expect("translated");
    assert_eq!((&*done.text, done.untranslated), ("[A]\n\nB\n\n[C]", 1));
    assert_eq!(streamed(&events), done.text);
    // 訳せなかったものは、手本にしない
    assert_eq!(engine.heard[2].2, [("A".into(), "[A]".into())]);
}

#[test]
fn what_is_missing_is_told() {
    let english = Language::find("en").expect("en");
    let told =
        |is_cut, untranslated| Translation { text: String::new(), is_cut, untranslated }.summary(english);
    assert_eq!(told(true, 0), "Translated into English (some blocks were cut off at the output limit)");
    assert_eq!(told(false, 1), "Translated into English (1 block came back empty and was left as is)");
    assert_eq!(
        told(true, 3),
        "Translated into English (some blocks were cut off at the output limit; 3 blocks came back empty and were left as is)"
    );
}

#[test]
fn a_cut_answer_marks_the_whole() {
    let mut engine = Fake::new(|p| Ok(Answer { text: p.text.into(), is_cut: p.text == "A" }));
    assert!(run(&job("A\n\nB", "en"), &mut engine).0.expect("translated").is_cut);
}

#[test]
fn spaces_around_an_answer_are_dropped() {
    let mut engine = Fake::new(|_| Ok(whole(" \n one two \n".into())));
    let (done, events) = run(&job("- \nA\n\nB", "en"), &mut engine);
    assert_eq!(done.expect("translated").text, "one two\n\none two");
    assert_eq!(streamed(&events), "one two\n\none two");
    assert!(!events.contains(&Event::Text(String::new())));
}

#[test]
fn sentences_of_a_long_block_are_joined_for_the_target() {
    // 1,200 文字を超えると、文で分かれる
    let text = format!("{}。{}。", "あ".repeat(1000), "い".repeat(1000));
    let mut engine = Fake::new(|_| Ok(whole("x".into())));
    assert_eq!(run(&job(&text, "en"), &mut engine).0.expect("translated").text, "x x");
    assert_eq!(run(&job(&text, "ja"), &mut engine).0.expect("translated").text, "xx");
    let text = format!("{}.\n{}.", "a".repeat(1000), "b".repeat(1000));
    assert_eq!(run(&job(&text, "ja"), &mut engine).0.expect("translated").text, "x\nx");
}

#[test]
fn a_style_is_only_sent_with_japanese() {
    for (target, sent) in [("ja", Some(Style::Polite)), ("en", None), ("ja-easy", None)] {
        let mut engine = Fake::bracketing();
        _ = run(&Job { style: Some(Style::Polite), ..job("A", target) }, &mut engine);
        assert_eq!(engine.heard[0].1, sent, "{target}");
    }
}

#[test]
fn a_halt_ends_it_at_once() {
    for halt in [Halt::Canceled, Halt::Failed("gone".into())] {
        let told = halt.clone();
        let mut engine =
            Fake::new(move |p| if p.text == "B" { Err(told.clone()) } else { Ok(whole(p.text.into())) });
        let (result, _) = run(&job("A\n\nB\n\nC", "ja"), &mut engine);
        assert_eq!((result, engine.heard.len()), (Err(halt), 2));
    }
}

proptest! {
    /// 訳を変えないエンジンなら、文の間の空白のほかは元のまま。流したものも、終わりの訳文と同じ。
    #[test]
    fn the_layout_is_kept(text in "([a-c]{1,3}|[ \t\n]|\\. |。|あ|🚂){0,40}") {
        let mut engine = Fake::new(|p| Ok(whole(p.text.into())));
        let (done, events) = run(&job(&text, "en"), &mut engine);
        let done = done.expect("translated");
        prop_assert_eq!(&done.text, &text);
        prop_assert_eq!(streamed(&events), text);
        prop_assert_eq!(done.untranslated, 0);
    }

    /// 訳文がどこで切れて届いても、前後の空白だけが落ちる。
    #[test]
    fn a_stream_is_trimmed_however_it_is_cut(answer in "[ \r\n　ab]{0,30}") {
        let given = answer.clone();
        let mut engine = Fake::new(move |_| Ok(whole(given.clone())));
        let (done, events) = run(&job("x", "en"), &mut engine);
        let expected = if answer.trim().is_empty() { "x" } else { answer.trim() };
        prop_assert_eq!(streamed(&events), expected);
        prop_assert_eq!(done.expect("translated").text, expected);
        // 受け取る側は、1 つずつ改行をそろえる
        let texts = events.iter().filter_map(|e| if let Event::Text(part) = e { Some(part) } else { None });
        prop_assert!(!{ texts }.any(|part| part.ends_with('\r')), "CRLF が分かれる");
    }
}

/// 長さの上限ちょうどは訳せる。文字で数え、分かれて渡されても同じ。
#[test]
fn the_limit_counts_characters() {
    let whole = "あ".repeat(MAX_CHARS);
    let (a, b) = whole.split_at(whole.len() / 2 - whole.len() / 2 % 3);
    assert_eq!(check([a, b].into_iter()), Ok(()));
    assert!(check([a, b, "x"].into_iter()).expect_err("long").contains("20001 characters"));
    assert!(check([" ", "\n\u{3000}"].into_iter()).is_err());
}
