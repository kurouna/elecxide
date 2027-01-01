//! 元: elecxzy `utils/mozc/userDictList.test.ts`、`keybinds/MozcUserDictCommands.test.ts`

use editor::{Bottom, Effect, Reply, Task};
use lexicon::{Answer, Done, Entry, Order, PARTS, Storage, Word};
use testkit::Harness;

/// 頼まれた辞書の仕事をして、答える。無ければ落ちる。
fn work(h: &mut Harness, storage: &mut Storage) -> Order {
    let at = h.effects.iter().position(|e| matches!(e, Effect::Start(_, Task::Lexicon { .. })));
    let Effect::Start(request, Task::Lexicon { order, .. }) = h.effects.remove(at.expect("order")) else {
        unreachable!()
    };
    let answer = storage.carry_out(order.clone(), |_| Ok("あ\t亜\nい\t伊\n漢\t漢".into()));
    let answer =
        answer.map(|done| lexicon::Answer { done, entries: storage.entries().expect("entries") }.into());
    h.answer_to(request, Reply::Lexicon(answer), true);
    order
}

fn listing(storage: &mut Storage) -> Harness {
    let mut h = Harness::new("|");
    h.command("mozc-user-dict-list");
    work(&mut h, storage);
    h
}

fn line(h: &Harness) -> String {
    let text = h.editor.buffer().text();
    let line = text.line_of(h.editor.view().cursor());
    h.text().lines().nth(line).unwrap_or_default().to_owned()
}

fn prompt(h: &Harness) -> (String, String) {
    match h.frame().bottom {
        Bottom::Prompt { label, input, .. } => (label, input.text),
        Bottom::Echo(text) => (text, String::new()),
    }
}

fn reloads(h: &Harness) -> usize {
    h.effects.iter().filter(|e| matches!(e, Effect::ReloadInputMethod)).count()
}

#[test]
fn an_empty_dictionary() {
    let h = listing(&mut Storage::default());
    let lines: Vec<_> = h.editor.buffer().text().to_string().lines().map(str::to_owned).collect();
    assert_eq!(h.editor.buffer().name, "*Mozc User Dictionary*");
    assert_eq!(lines[0], "a add  e edit  d delete  i import  g refresh  n/p next/previous  q quit");
    assert!(lines[2].starts_with("Reading") && lines[2].ends_with("Comment"));
    assert_eq!(lines[3..], ["(no words yet)"]);
    assert_eq!(reloads(&h), 0);
}

#[test]
fn a_word_is_asked_for_and_added() {
    let mut storage = Storage::default();
    let mut h = Harness::new("この¦貴社|は");
    h.command("mozc-user-dict-add");
    assert_eq!(prompt(&h), ("Word: ".into(), "貴社".into()));
    h.keys("Enter").type_text("記者").keys("Enter");
    // 漢字のよみは断り、尋ねたまま
    assert!(h.message().contains("hiragana") || prompt(&h).0.contains("Reading of 貴社"), "{:?}", prompt(&h));
    h.keys("Backspace Backspace").type_text("キシャ").keys("Enter");
    assert_eq!(prompt(&h).0, "Part of speech (default 名詞): ");
    h.keys("Enter").type_text("会社").keys("Enter");
    work(&mut h, &mut storage);
    let entries = storage.entries().expect("entries");
    let added = &entries[0].word;
    assert_eq!((&*added.reading, &*added.word, added.part, &*added.comment), ("きしゃ", "貴社", 1, "会社"));
    assert_eq!((h.message(), reloads(&h)), ("Added 貴社 (きしゃ, 名詞)", 1));
    assert_eq!(h.editor.buffer().name, "test.txt");
    // もうあるものは、書かず、読み直させない
    h.execute("mozc-user-dict-add", &["貴社", "きしゃ", "名詞", ""]);
    work(&mut h, &mut storage);
    assert_eq!((h.message(), reloads(&h)), ("貴社 (きしゃ, 名詞) is already there", 1));
}

#[test]
fn words_are_listed_by_reading_in_even_columns() {
    let mut storage = Storage::default();
    let mut h = listing(&mut storage);
    for (word, reading, part) in [("elecxzy", "えれく", "アルファベット"), ("亜", "あ", "名詞")]
    {
        h.execute("mozc-user-dict-add", &[word, reading, part, "x"]);
        work(&mut h, &mut storage);
        // 足した行へ動く
        assert!(line(&h).contains(word), "{}", h.text());
    }
    let text = h.text();
    let rows: Vec<_> = text.lines().skip(3).collect();
    assert!(rows[0].starts_with("あ ") && rows[1].starts_with("えれく "), "{rows:?}");
    let column = |row: &str, word: &str| text::display_width(&row[..row.find(word).expect("word")], 1);
    assert_eq!(column(rows[0], "亜"), column(rows[1], "elecxzy"));
}

#[test]
fn a_word_is_changed_and_deleted_on_its_line() {
    let mut storage = Storage::default();
    let mut h = listing(&mut storage);
    h.keys("e");
    assert_eq!(h.message(), "No word on this line");
    h.execute("mozc-user-dict-add", &["亜", "あ", "人名", "x"]);
    work(&mut h, &mut storage);
    h.keys("e");
    assert_eq!(prompt(&h), ("Word: ".into(), "亜".into()));
    h.keys("Backspace").type_text("阿").keys("Enter");
    assert_eq!(prompt(&h).1, "あ");
    h.keys("Enter");
    assert_eq!(prompt(&h).0, "Part of speech (default 人名): ");
    h.keys("Enter Enter");
    work(&mut h, &mut storage);
    assert_eq!(h.message(), "Changed 亜 to 阿 (あ, 人名)");
    assert!(line(&h).contains("阿"));
    h.keys("d");
    assert_eq!(prompt(&h).0, "Delete 阿 (あ, 人名)? (y or n) ");
    h.keys("n");
    assert_eq!(storage.entries().expect("entries").len(), 1);
    h.keys("d y");
    work(&mut h, &mut storage);
    assert_eq!((h.message(), reloads(&h)), ("Deleted 阿", 3));
    assert!(h.text().ends_with("(no words yet)"));
}

/// 同じ語が 2 つの辞書にあれば、変えた方の行に居る。
#[test]
fn the_line_of_the_changed_dictionary_is_kept() {
    let word =
        |comment: &str| Word { reading: "あ".into(), word: "亜".into(), part: 1, comment: comment.into() };
    let entry = |dictionary: &str, word| Entry { dictionary: dictionary.into(), word };
    for (at, name) in ["one", "two"].into_iter().enumerate() {
        let mut h = listing(&mut Storage::default());
        h.keys("g");
        let sent = h.effects.iter().position(|e| matches!(e, Effect::Start(_, Task::Lexicon { .. })));
        let Effect::Start(request, _) = h.effects.remove(sent.expect("order")) else { unreachable!() };
        let done = Done::Replaced { old: entry(name, word("old")), new: word("new"), is_new: true };
        let entries = vec![entry("one", word("new")), entry("two", word("new"))];
        h.answer_to(request, Reply::Lexicon(Ok(Answer { done, entries }.into())), true);
        let line = h.editor.buffer().text().line_of(h.editor.view().cursor());
        assert_eq!(line, 3 + at, "{}", h.text());
    }
}

#[test]
fn words_of_a_file_are_added() {
    let mut storage = Storage::default();
    let mut h = listing(&mut storage);
    h.keys("i").type_text("words.txt").keys("Enter");
    assert!(matches!(work(&mut h, &mut storage), Order::Import(path) if path.ends_with("words.txt")));
    assert_eq!(h.message(), "Imported 2 words (0 already there, 1 line not read)");
    assert_eq!(h.text().lines().count(), 5);
}

/// 触るだけで、認証情報が送られる。
#[cfg(windows)]
#[test]
fn a_network_file_is_not_read() {
    let mut h = Harness::new("|");
    h.command("mozc-user-dict-import").keys("C-a C-k").type_text(r"\\host\share\a.txt").keys("Enter");
    assert!(!h.effects.iter().any(|e| matches!(e, Effect::Start(_, Task::Lexicon { .. }))));
}

#[test]
fn a_failure_is_told_and_changes_nothing() {
    let mut h = Harness::new("|");
    h.command("mozc-user-dict-list");
    let request = h.effects.iter().find_map(|e| match e {
        Effect::Start(request, Task::Lexicon { .. }) => Some(*request),
        _ => None,
    });
    h.answer_to(
        request.expect("order"),
        Reply::Lexicon(Err("The user dictionary cannot be read".into())),
        true,
    );
    assert_eq!((h.message(), reloads(&h)), ("The user dictionary cannot be read", 0));
    assert_eq!(h.editor.buffer().name, "test.txt");
}

#[test]
fn every_part_of_speech_can_be_chosen() {
    let mut storage = Storage::default();
    let mut h = Harness::new("|");
    for name in PARTS {
        h.command("mozc-user-dict-add").type_text("亜").keys("Enter").type_text("あ").keys("Enter");
        h.type_text(name).keys("Enter Enter");
        work(&mut h, &mut storage);
        assert!(h.message().ends_with(&format!("{name})")), "{name}: {}", h.message());
    }
}
