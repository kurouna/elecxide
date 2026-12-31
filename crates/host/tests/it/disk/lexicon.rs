//! 元: elecxzy `electron/main/mozcUserDictService.test.ts`

use std::fs;
use std::path::Path;
use std::thread;

use ::lexicon::{Answer, Done, Entry, NOUN, Order, Word};
use host::lexicon::run;

fn word(reading: &str, word: &str) -> Word {
    Word { reading: reading.into(), word: word.into(), part: NOUN, comment: String::new() }
}

fn add(profile: &Path, reading: &str, text: &str) -> Answer {
    run(profile, Order::Add(word(reading, text))).expect("add")
}

fn names(profile: &Path) -> Vec<String> {
    fs::read_dir(profile)
        .expect("dir")
        .map(|e| e.expect("entry").file_name().into_string().expect("name"))
        .collect()
}

#[test]
fn a_file_is_made_only_for_a_word() {
    let dir = tempfile::tempdir().expect("dir");
    let profile = dir.path().join("profile");
    assert!(run(&profile, Order::List).expect("list").entries.is_empty());
    assert!(!profile.exists());
    assert!(add(&profile, "きしゃ", "貴社").done.is_change());
    assert_eq!(names(&profile), ["user_dictionary.db"]);
    // もうある語は、書かない
    assert!(!add(&profile, "きしゃ", "貴社").done.is_change());
    assert_eq!(names(&profile), ["user_dictionary.db"]);
}

#[test]
fn the_file_before_the_change_is_kept() {
    let dir = tempfile::tempdir().expect("dir");
    let file = dir.path().join("user_dictionary.db");
    add(dir.path(), "きしゃ", "貴社");
    let before = fs::read(&file).expect("file");
    let answer = add(dir.path(), "きしゃ", "記者");
    assert_eq!(fs::read(dir.path().join("user_dictionary.db.bak")).expect("backup"), before);
    let gone = Entry { dictionary: "elecxide".into(), word: word("きしゃ", "貴社") };
    assert_eq!(answer.entries[0], gone);
    let left = run(dir.path(), Order::Delete(gone.clone())).expect("delete").entries;
    assert_eq!(left.iter().map(|e| &*e.word.word).collect::<Vec<_>>(), ["記者"]);
    assert!(!run(dir.path(), Order::Delete(gone)).expect("delete").done.is_change());
    assert_eq!(names(dir.path()).len(), 2, "一時ファイルが残っている");
}

#[test]
fn a_broken_file_is_left_alone() {
    let dir = tempfile::tempdir().expect("dir");
    let file = dir.path().join("user_dictionary.db");
    fs::write(&file, [0x12, 0x09, 0x01]).expect("write");
    for order in [Order::List, Order::Add(word("あ", "亜"))] {
        assert!(run(dir.path(), order).expect_err("broken").contains("cannot be read"));
    }
    assert_eq!(fs::read(&file).expect("file"), [0x12, 0x09, 0x01]);
    assert_eq!(names(dir.path()).len(), 1);
}

#[test]
fn orders_at_the_same_time_all_remain() {
    let dir = tempfile::tempdir().expect("dir");
    thread::scope(|s| {
        for text in ["亜", "阿", "吾", "我", "安", "案"] {
            s.spawn(|| add(dir.path(), "あ", text));
        }
    });
    assert_eq!(run(dir.path(), Order::List).expect("list").entries.len(), 6);
}

#[test]
fn words_are_read_from_a_file_in_any_encoding() {
    let dir = tempfile::tempdir().expect("dir");
    let (profile, file) = (dir.path().join("p"), dir.path().join("words.txt"));
    let content = "!Microsoft IME Dictionary Tool\r\nきしゃ\t貴社\t名詞\r\nでんき\t電気\tふしぎ品詞\r\n";
    for encoding in ["utf-16le", "shift_jis", "utf-8"] {
        fs::write(&file, host::codec::encode(std::iter::once(content), encoding).expect("text"))
            .expect("write");
        let answer = run(&profile, Order::Import(file.clone())).expect("import");
        let Done::Imported { added, existing, unknown, .. } = answer.done else {
            panic!("{:?}", answer.done)
        };
        assert_eq!((added + existing, unknown), (2, vec!["ふしぎ品詞".to_owned()]), "{encoding}");
    }
}

#[test]
fn a_file_that_cannot_be_imported_changes_nothing() {
    let dir = tempfile::tempdir().expect("dir");
    let (profile, empty, large) =
        (dir.path().join("p"), dir.path().join("empty.txt"), dir.path().join("large.txt"));
    fs::write(&empty, "").expect("write");
    let file = fs::File::create(&large).expect("large");
    file.set_len(constants::lexicon::MAX_IMPORT_BYTES + 1).expect("len");
    for (path, why) in [
        (empty, "No words"),
        (large, "too large"),
        (dir.path().join("none"), "Cannot open"),
        (dir.path().to_owned(), "directory"),
    ] {
        let told = run(&profile, Order::Import(path)).expect_err(why);
        assert!(told.contains(why), "{told}");
    }
    assert!(!profile.exists());
}
