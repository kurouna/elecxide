use std::path::PathBuf;

use lexicon::{Done, Entry, NOUN, Order, Storage, Word};
use proptest::prelude::*;

use crate::word;

fn varint(mut n: u64) -> Vec<u8> {
    let mut out = Vec::new();
    while n >= 0x80 {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
    out
}

fn number(field: u64, n: u64) -> Vec<u8> {
    [varint(field << 3), varint(n)].concat()
}

fn bytes(field: u64, content: &[u8]) -> Vec<u8> {
    [varint(field << 3 | 2), varint(content.len() as u64), content.to_vec()].concat()
}

/// ほかのツールが書いた辞書。知らない項目と、いちばん大きな番号を持つ。
fn sample() -> Vec<u8> {
    let train = [bytes(1, "きしゃ".as_bytes()), bytes(2, "汽車".as_bytes()), number(5, 1)].concat();
    let editor = [
        bytes(1, "えれく".as_bytes()),
        bytes(2, b"elecxzy"),
        bytes(4, "エディタ".as_bytes()),
        number(5, 13),
        bytes(77, b"?"),
    ];
    let first = [
        number(1, u64::MAX),
        number(2, 1),
        bytes(3, "Mozc の辞書".as_bytes()),
        bytes(4, &train),
        bytes(4, &editor.concat()),
        number(6, 0),
    ];
    let bare = [bytes(1, "あ".as_bytes()), bytes(2, "亜".as_bytes())].concat();
    let second = [number(1, 7), bytes(3, b"Emacs"), bytes(4, &bare)];
    let fixed = [vec![0x09, 1, 2, 3, 4, 5, 6, 7, 8], vec![0x1d, 9, 10, 11, 12]].concat();
    [fixed, bytes(2, &first.concat()), bytes(2, &second.concat())].concat()
}

fn read(bytes: &[u8]) -> Storage {
    Storage::read(bytes).expect("storage")
}

fn carry(storage: &mut Storage, order: Order) -> Result<Done, String> {
    storage.carry_out(order, |_| panic!("no file"))
}

fn add(storage: &mut Storage, word: Word) -> bool {
    carry(storage, Order::Add(word)).expect("add").is_change()
}

fn listed(storage: &Storage) -> Vec<String> {
    let entries = storage.entries().expect("entries");
    entries.iter().map(|e| format!("{}:{}/{}", e.dictionary, e.word.word, e.word.part)).collect()
}

fn entry(dictionary: &str, word: Word) -> Entry {
    Entry { dictionary: dictionary.into(), word }
}

#[test]
fn every_dictionary_is_read() {
    let storage = read(&sample());
    assert_eq!(listed(&storage), ["Mozc の辞書:汽車/1", "Mozc の辞書:elecxzy/13", "Emacs:亜/1"]);
    assert_eq!(storage.entries().expect("entries")[1].word.comment, "エディタ");
    assert_eq!(storage.write(), sample());
    assert_eq!(read(&[]), Storage::default());
}

#[test]
fn a_broken_file_is_refused() {
    for (what, broken) in [
        ("途中で切れた整数", vec![0x08, 0x96]),
        ("長さより短い中身", vec![0x12, 0x07, 0x74]),
        ("長すぎる整数", [vec![0x08], vec![0xff; 10], vec![1]].concat()),
        ("group", vec![0x0b]),
        ("番号 0", vec![0x00, 0x01]),
        ("足りない固定長", vec![0x0d, 1, 2]),
        ("中の辞書が壊れている", bytes(2, &[0x12, 0x09, 0x01])),
        ("中の語が壊れている", bytes(2, &bytes(4, &[0x0b]))),
    ] {
        assert!(Storage::read(&broken).is_err(), "{what}");
    }
}

#[test]
fn a_word_goes_to_a_dictionary_of_our_own() {
    let mut storage = read(&sample());
    let company = Word { comment: "あいさつ".into(), ..word("キシャ", " 貴社 ", NOUN) };
    assert!(add(&mut storage, company.clone()));
    let after = storage.write();
    // 前の中身はそのままで、辞書が 1 つ後ろに増えただけ
    assert!(after.starts_with(&sample()));
    let last = read(&after).entries().expect("entries").pop().expect("entry");
    assert_eq!(last, entry("elecxide", company.checked().expect("word")));
    // 同じ語は足さない。品詞が違えば別の語
    assert!(!add(&mut storage, word("きしゃ", "貴社", NOUN)));
    assert_eq!(storage.write(), after);
    assert!(add(&mut storage, word("きしゃ", "貴社", 4)));
    assert_eq!(listed(&storage)[3..], ["elecxide:貴社/1", "elecxide:貴社/4"]);
}

#[test]
fn only_that_word_is_deleted() {
    let mut storage = read(&sample());
    let train = word("きしゃ", "汽車", NOUN);
    add(&mut storage, train.clone());
    let missing = entry("Emacs", train.clone());
    let done = carry(&mut storage, Order::Delete(missing)).expect("delete");
    assert!(!done.is_change());
    assert!(carry(&mut storage, Order::Delete(entry("Mozc の辞書", train))).expect("delete").is_change());
    assert_eq!(listed(&storage), ["Mozc の辞書:elecxzy/13", "Emacs:亜/1", "elecxide:汽車/1"]);
    // 知らない項目は残る
    let written = storage.write();
    let has = |part: &[u8]| written.windows(part.len()).any(|w| w == part);
    assert!(has(&number(1, u64::MAX)) && has(&number(6, 0)) && has(&bytes(77, b"?")));
}

#[test]
fn a_word_is_changed_in_its_dictionary() {
    let mut storage = read(&sample());
    let old = entry("Emacs", word("あ", "亜", NOUN));
    let change = |storage: &mut Storage, old: &Entry, new| carry(storage, Order::Replace(old.clone(), new));
    let new = word("あ", "阿", NOUN);
    assert!(change(&mut storage, &old, new.clone()).expect("replace").is_change());
    assert_eq!(listed(&storage).last().map(String::as_str), Some("Emacs:阿/1"));
    // 変えなければ、書かない。無くなっていれば、断る
    let now = entry("Emacs", new.clone());
    assert!(!change(&mut storage, &now, new).expect("replace").is_change());
    let before = storage.clone();
    assert!(change(&mut storage, &old, word("い", "伊", NOUN)).expect_err("gone").contains("no longer"));
    assert!(change(&mut storage, &now, word("", "伊", NOUN)).is_err());
    assert_eq!(storage, before);
}

#[test]
fn a_change_into_another_word_makes_them_one() {
    let mut storage = Storage::default();
    add(&mut storage, Word { comment: "前".into(), ..word("あ", "亜", NOUN) });
    add(&mut storage, word("い", "伊", NOUN));
    let new = Word { comment: "後".into(), ..word("あ", "亜", NOUN) };
    let order = Order::Replace(entry("elecxide", word("い", "伊", NOUN)), new.clone());
    assert!(carry(&mut storage, order).expect("replace").is_change());
    assert_eq!(storage.entries().expect("entries"), [entry("elecxide", new)]);
}

#[test]
fn words_of_a_file() {
    let mut storage = Storage::default();
    add(&mut storage, word("きしゃ", "貴社", NOUN));
    let import = |storage: &mut Storage, text: &str| {
        storage.carry_out(Order::Import(PathBuf::from("a.txt")), |_| Ok(text.to_owned()))
    };
    let done = import(&mut storage, "きしゃ\t貴社\nきしゃ\t帰社\nきしゃ\t帰社\nだめ\nう\t浮\tカ行上二段")
        .expect("import");
    let Done::Imported { added, existing, invalid, skipped, .. } = done else { panic!("{done:?}") };
    assert_eq!((added, existing, invalid, skipped), (1, 2, 1, 1));
    assert_eq!(import(&mut storage, "\n"), Err("No words to import in a.txt".into()));
    assert!(
        import(&mut storage, "う\t浮\tカ行上二段").expect_err("none").contains("(1 with a part of speech")
    );
}

proptest! {
    /// でたらめなバイト列でも落ちず、読めたものは、もう一度書いて読んでも同じ。
    #[test]
    fn any_bytes(content in prop::collection::vec(any::<u8>(), 0..60)) {
        if let Ok(storage) = Storage::read(&content) {
            prop_assert_eq!(Storage::read(&storage.write()), Ok(storage));
        }
    }

    #[test]
    fn a_word_is_listed_once_and_deleted_alone(
        words in prop::collection::vec(("[あいー]{1,2}", "[亜伊]{1,2}", 0..3_usize), 1..15),
        pick in any::<prop::sample::Index>(),
    ) {
        let mut storage = read(&sample());
        let mut own: Vec<Word> = Vec::new();
        for (reading, text, part) in &words {
            let new = word(reading, text, *part);
            prop_assert_eq!(add(&mut storage, new.clone()), !own.contains(&new));
            if !own.contains(&new) {
                own.push(new);
            }
        }
        let gone = own.remove(pick.index(own.len()));
        carry(&mut storage, Order::Delete(entry("elecxide", gone))).expect("delete");
        let entries = read(&storage.write()).entries().expect("entries");
        let left: Vec<_> = entries.into_iter().skip(3).map(|e| e.word).collect();
        prop_assert_eq!(left, own);
    }
}

/// 同じ名前の辞書が 2 つあっても、変えるのは語のある方だけ。
#[test]
fn dictionaries_of_the_same_name_keep_their_own_words() {
    let named = |id, reading: &str, written: &str| {
        let word = [bytes(1, reading.as_bytes()), bytes(2, written.as_bytes())].concat();
        bytes(2, &[number(1, id), bytes(3, b"same"), bytes(4, &word)].concat())
    };
    let mut storage = read(&[named(1, "あ", "亜"), named(2, "い", "伊")].concat());
    let new = word("い", "位", NOUN);
    let order = Order::Replace(entry("same", word("い", "伊", NOUN)), new.clone());
    assert!(carry(&mut storage, order).expect("replace").is_change());
    let wanted = [named(1, "あ", "亜"), named(2, "い", "位")].concat();
    assert_eq!(storage.entries(), read(&wanted).entries(), "2 つ目の辞書に残る");
    assert_eq!(storage.write().len(), wanted.len() + number(5, 1).len());

    let mut twins = read(&[named(1, "い", "位"), named(2, "い", "位")].concat());
    assert!(carry(&mut twins, Order::Delete(entry("same", new))).expect("delete").is_change());
    assert_eq!(listed(&twins).len(), 1, "選んだ 1 行だけが消える");

    let mut others = read(&[named(1, "い", "位"), named(2, "い", "伊")].concat());
    let order = Order::Replace(entry("same", word("い", "伊", NOUN)), word("い", "位", NOUN));
    assert!(carry(&mut others, order).expect("replace").is_change());
    assert_eq!(others.entries(), read(&[named(1, "い", "位"), named(2, "い", "位")].concat()).entries());

    let mut twins = read(&[named(1, "い", "位"), named(2, "い", "位")].concat());
    let noted = Word { comment: "メモ".into(), ..word("い", "位", NOUN) };
    let order = Order::Replace(entry("same", word("い", "位", NOUN)), noted);
    assert!(carry(&mut twins, order).expect("replace").is_change());
    assert_eq!(listed(&twins).len(), 2, "注釈を変えても、もう片方は消えない");
}
