//! 元: elecxzy `utils/migemo/isearchMigemo.test.ts`、`test/e2e/specs/isearch.e2e.mjs`

use editor::{Bottom, Effect, HostEvent, Input, Order, Reply, Request, Task};
use migemo::Segment;
use settings::Settings;
use testkit::Harness;

fn harness(marked: &str) -> Harness {
    let mut h =
        Harness::with_settings(Settings { mozc_helper: Some("helper".into()), ..Settings::default() });
    h.open("a.txt", marked);
    h
}

fn echo(h: &Harness) -> String {
    match h.frame().bottom {
        Bottom::Echo(text) => text,
        other => panic!("{other:?}"),
    }
}

/// 日本語入力で確定した語。1 文字ずつではなく、まとめて届く。
fn search_for(h: &mut Harness, kana: &str) {
    h.keys("C-s");
    let _ = h.send(Input::Text(kana.into()));
}

/// 頼んだ読みを、頼んだ順に。
fn asked(h: &Harness) -> Vec<String> {
    let key = |e: &Effect| match e {
        Effect::Tell(_, Order::Candidates(key)) => Some(key.clone()),
        _ => None,
    };
    h.effects.iter().filter_map(key).collect()
}

fn tasks(h: &Harness) -> Vec<Request> {
    let task = |e: &Effect| match e {
        Effect::Start(request, Task::Candidates { .. }) => Some(*request),
        _ => None,
    };
    h.effects.iter().filter_map(task).collect()
}

fn answer(h: &mut Harness, key: &str, segments: &[(&str, &[&str])]) {
    let request = *tasks(h).last().expect("task");
    let segment = |(reading, words): &(&str, &[&str])| Segment {
        reading: (*reading).into(),
        candidates: words.iter().map(|w| (*w).into()).collect(),
    };
    let segments = segments.iter().map(segment).collect();
    h.answer_to(request, Reply::Candidates(key.into(), segments), false);
}

const KISHA: &[(&str, &[&str])] = &[("きしゃ", &["記者", "汽車"])];

#[test]
fn romaji_finds_kana_without_any_engine() {
    let mut h = Harness::new("|kis キシャ きしゃ kisha");
    h.keys("C-s k i s h a");
    assert_eq!(
        (h.state().as_str(), echo(&h).as_str()),
        ("kis キシャ| きしゃ kisha", "Migemo I-search: kisha")
    );
    h.keys("C-s");
    assert_eq!(h.state(), "kis キシャ きしゃ| kisha");
    h.keys("C-s");
    assert_eq!(h.state(), "kis キシャ きしゃ kisha|");
    assert_eq!(asked(&h), [""; 0]);
}

#[test]
fn candidates_bring_an_earlier_match() {
    let mut h = harness("|き 記者 きしゃ");
    h.keys("C-s k i s h a");
    assert_eq!(h.state(), "き 記者 きしゃ|");
    answer(&mut h, "kisha", KISHA);
    assert_eq!(h.state(), "き 記者| きしゃ");
    assert_eq!((asked(&h), tasks(&h).len()), (vec!["kisha".to_owned()], 1));
    // すべての一致に色が付く
    let row = &h.frame().windows[0].rows[0];
    let matches = row.spans.iter().filter(|(_, face)| *face == style::Face::Match).count();
    assert!(matches >= 1, "{:?}", row.spans);
}

#[test]
fn candidates_do_not_undo_a_move() {
    let mut h = harness("|記者 きしゃ きしゃ");
    h.keys("C-s k i s h a C-s");
    assert_eq!(h.state(), "記者 きしゃ きしゃ|");
    answer(&mut h, "kisha", KISHA);
    assert_eq!(h.state(), "記者 きしゃ きしゃ|");
    // 次からは、候補も見つかる
    h.keys("C-r C-r");
    assert_eq!(h.state(), "|記者 きしゃ きしゃ");
}

#[test]
fn a_move_that_found_nothing_goes_on_with_the_candidates() {
    let mut h = harness("|きしゃ 汽車 記者");
    h.keys("C-s k i s h a C-s");
    assert!(echo(&h).starts_with("Failing migemo I-search"), "{}", echo(&h));
    answer(&mut h, "kisha", KISHA);
    assert_eq!((h.state().as_str(), echo(&h).as_str()), ("きしゃ 汽車| 記者", "Migemo I-search: kisha"));
    // 端を回っていたら、回ったことを言い続ける。見つけていれば、そこから動かない
    let mut h = harness("汽車 |きしゃ");
    h.keys("C-s k i s h a C-s C-s");
    assert_eq!(echo(&h), "Wrapped migemo I-search: kisha");
    answer(&mut h, "kisha", KISHA);
    assert_eq!((h.state().as_str(), echo(&h).as_str()), ("汽車 きしゃ|", "Wrapped migemo I-search: kisha"));
    let mut h = harness("汽車 |x");
    h.keys("C-s k i s h a C-s C-s");
    answer(&mut h, "kisha", KISHA);
    assert_eq!((h.state().as_str(), echo(&h).as_str()), ("汽車| x", "Wrapped migemo I-search: kisha"));
}

#[test]
fn typing_on_searches_from_where_the_user_went() {
    let mut h = harness("|記者 汽車が 記者が");
    h.keys("C-s k i s h a");
    answer(&mut h, "kisha", KISHA);
    assert_eq!(h.state(), "記者| 汽車が 記者が");
    h.keys("g");
    assert_eq!(h.state(), "記者 汽車が| 記者が");
    h.keys("Backspace");
    assert_eq!(h.state(), "記者| 汽車が 記者が");
    h.keys("C-s C-s g a");
    assert_eq!(h.state(), "記者 汽車が 記者が|");
    // 覚えている読みは、もう頼まない
    assert_eq!(asked(&h), ["kisha", "kishaga"]);
}

#[test]
fn backward() {
    let mut h = harness("記者 汽車 きし|");
    h.keys("C-r k i s h a");
    answer(&mut h, "kisha", KISHA);
    assert_eq!(h.state(), "記者 |汽車 きし");
    h.keys("C-r");
    assert_eq!(h.state(), "|記者 汽車 きし");
}

#[test]
fn hiragana_waits_for_its_candidates() {
    let mut h = harness("|探す さがす");
    search_for(&mut h, "さがす");
    assert_eq!((h.state().as_str(), echo(&h).as_str()), ("|探す さがす", "Migemo I-search: さがす"));
    answer(&mut h, "さがす", &[("さがす", &["探す"])]);
    assert_eq!(h.state(), "探す| さがす");
}

#[test]
fn hiragana_does_not_wait_forever() {
    let mut h = harness("|探す さがす");
    search_for(&mut h, "さがす");
    h.elapse();
    assert_eq!(h.state(), "探す さがす|");
    // 遅れて届いても、打っただけなら探し直す
    answer(&mut h, "さがす", &[("さがす", &["探す"])]);
    assert_eq!(h.state(), "探す| さがす");
}

#[test]
fn keys_do_not_wait() {
    let mut h = harness("|さがす さがす x");
    search_for(&mut h, "さがす");
    h.keys("Enter");
    assert_eq!((h.state().as_str(), h.editor.is_searching()), ("さがす| さがす x", false));
    let mut h = harness("|さがす さがす x");
    search_for(&mut h, "さがす");
    h.keys("C-s");
    assert_eq!(h.state(), "さがす さがす| x");
    let mut h = harness("|さがす さがす x");
    search_for(&mut h, "さがす");
    h.keys("C-g");
    assert_eq!(h.state(), "|さがす さがす x");
    h.elapse();
    answer(&mut h, "さがす", &[("さがす", &["探す"])]);
    assert_eq!(h.state(), "|さがす さがす x");
}

#[test]
fn an_answer_to_an_older_question_is_only_remembered() {
    let mut h = harness("|記者 学校");
    h.keys("C-s k i s h a");
    h.keys("Backspace Backspace Backspace Backspace Backspace");
    h.type_text("gakkou");
    answer(&mut h, "kisha", KISHA);
    assert_eq!(h.state(), "|記者 学校");
    answer(&mut h, "gakkou", &[("がっこう", &["学校"])]);
    assert_eq!(h.state(), "記者 学校|");
    h.keys("C-g C-s k i s h a");
    assert_eq!(h.state(), "記者| 学校");
    assert_eq!(asked(&h).iter().filter(|key| *key == "kisha").count(), 1);
}

#[test]
fn a_task_that_ends_is_asked_again_but_not_forever() {
    let mut h = harness("|記者 さがす");
    h.keys("C-s k i s h a");
    // 使われないので終わるのと、すれ違った
    let first = tasks(&h)[0];
    h.answer_to(first, Reply::Ended(Ok(())), true);
    assert_eq!((tasks(&h).len(), asked(&h).len()), (2, 2));
    answer(&mut h, "kisha", KISHA);
    assert_eq!(h.state(), "記者| さがす");
    // 動かないものは、いつまでも起こさない
    h.keys("C-g");
    search_for(&mut h, "さがす");
    for _ in 0..3 {
        let last = *tasks(&h).last().expect("task");
        h.answer_to(last, Reply::Ended(Err("no".into())), true);
    }
    assert_eq!(h.state(), "記者 さがす|");
    assert!(echo(&h).ends_with("さがす [no kanji: no]"), "引けないわけを言う: {}", echo(&h));
    let before = tasks(&h).len();
    h.keys("C-g C-s g a k k o u");
    assert_eq!(tasks(&h).len(), before);
}

/// 場所を書いていなければ、同梱しているものを使う。
#[test]
fn the_bundled_helper_is_enough() {
    let own = |mozc: Option<&str>| {
        let mut h = Harness::with_environment(Settings::default(), |env| env.mozc = mozc.map(Into::into));
        h.open("a.txt", "|記者");
        h.keys("C-s k i s h a");
        tasks(&h).len()
    };
    assert_eq!((own(Some("bundled")), own(None)), (1, 0));
}

#[test]
fn a_new_dictionary_forgets_the_answers() {
    let mut h = harness("|記者");
    h.keys("C-s k i s h a");
    answer(&mut h, "kisha", KISHA);
    h.keys("C-g").command("mozc-restart");
    h.keys("C-s k i s h a");
    assert_eq!((tasks(&h).len(), asked(&h).len()), (2, 2));
}

#[test]
fn an_ordinary_search_stays_ordinary() {
    // 日本語の無い本文
    let mut h = harness("|kisha");
    h.keys("C-s k i s h a");
    assert_eq!((echo(&h).as_str(), asked(&h).len()), ("I-search: kisha", 0));
    // 正規表現と、設定で切ったとき
    let mut h = harness("|きしゃ kisha");
    h.keys("C-M-s k i s h a");
    assert_eq!(h.state(), "きしゃ kisha|");
    h.keys("C-g").command("toggle-migemo-search");
    h.keys("C-s k i s h a");
    assert_eq!((h.state().as_str(), echo(&h).as_str()), ("きしゃ kisha|", "I-search: kisha"));
    // 大文字のある問いと、ローマ字として読めない問い
    for (text, query) in [("|きしゃ Kisha", "Kisha"), ("|きしゃ str", "str")] {
        let mut h = harness(text);
        h.keys("C-s").type_text(query);
        assert_eq!(h.state(), format!("きしゃ {query}|"));
    }
}

#[test]
fn the_answer_after_the_buffer_changed() {
    let mut h = harness("|き 記者 きしゃ");
    h.keys("C-s k i s h a");
    let edits = editor::Edits {
        request: Request(0),
        buffer: h.editor.view().buffer,
        seq: h.editor.buffer().log().seq(),
        edits: vec![(0..0, "新しい\n".into())],
    };
    let _ = h.send(Input::Host(HostEvent::Edits(edits)));
    answer(&mut h, "kisha", KISHA);
    assert_eq!(h.state(), "新しい\nき 記者| きしゃ");
}
