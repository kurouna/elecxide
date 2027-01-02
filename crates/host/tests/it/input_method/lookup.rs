//! 元: elecxzy `electron/main/MozcLookupService{,.integration}.test.ts`

use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use editor::{Order, Reply};
use host::input_method::lookup::{Converted, Lookup, Place, look_up, run};
use host::process::control::Control;
use migemo::{Query, Segment};

/// 決まった答えを順に返すエンジン。
#[derive(Default)]
struct Fake {
    /// `space`、`right`、ひらがなの変換への答え。
    answers: VecDeque<Converted>,
    /// 空になるまでの `escape` の数。
    escapes: usize,
    knows_kana: bool,
    sent: Vec<String>,
}

impl Lookup for Fake {
    fn press(&mut self, key: &str) -> io::Result<Converted> {
        self.sent.push(key.into());
        match key {
            "space" | "right" => Ok(self.answers.pop_front().unwrap_or_default()),
            "escape" => {
                self.escapes = self.escapes.saturating_sub(1);
                Ok(Converted { is_empty: self.escapes == 0, ..Converted::default() })
            }
            _ => Ok(Converted::default()),
        }
    }

    fn convert_kana(&mut self, kana: &str) -> io::Result<Option<Converted>> {
        self.sent.push(kana.into());
        Ok(self.knows_kana.then(|| self.answers.pop_front().unwrap_or_default()))
    }

    fn renew(&mut self) -> io::Result<()> {
        self.sent.push("renew".into());
        Ok(())
    }
}

fn converted(readings: &[&str], target: usize, candidates: &[&str]) -> Converted {
    let owned = |all: &[&str]| all.iter().map(|s| (*s).to_owned()).collect();
    Converted {
        is_empty: false,
        readings: owned(readings),
        target: Some(target),
        candidates: owned(candidates),
    }
}

fn found(engine: &mut Fake, key: &str) -> Option<Vec<(String, usize)>> {
    let segments = look_up(engine, key, &mut || false).expect("engine")?;
    Some(segments.into_iter().map(|s| (s.reading, s.candidates.len())).collect())
}

#[test]
fn each_segment_is_asked_for_its_candidates() {
    let both = ["きしゃ", "が"];
    let answers = [converted(&both, 0, &["記者", "汽車"]), converted(&both, 1, &["が"])].into();
    let mut engine = Fake { answers, escapes: 2, ..Fake::default() };
    assert_eq!(found(&mut engine, "ki"), Some(vec![("きしゃ".into(), 2), ("が".into(), 1)]));
    assert_eq!(engine.sent, ["107", "105", "space", "right", "escape", "escape"]);
}

#[test]
fn there_are_limits() {
    let many = ["あ"; 6];
    let answers = (0..6).map(|at| converted(&many, at, &["亜"; 20])).collect();
    let mut engine = Fake { answers, escapes: 1, ..Fake::default() };
    assert_eq!(found(&mut engine, "a"), Some(vec![("あ".into(), 10); 4]));
    // 右へ動かなければ、そこまで
    let answers = [converted(&["あ", "い"], 0, &[]), converted(&["あ", "い"], 0, &[])].into();
    let mut engine = Fake { answers, escapes: 1, ..Fake::default() };
    assert_eq!(found(&mut engine, "a").expect("found").len(), 1);
    // 消えない文字は、セッションごと捨てる
    let mut engine = Fake { escapes: 99, ..Fake::default() };
    assert_eq!(found(&mut engine, "a"), Some(Vec::new()));
    assert_eq!(engine.sent.last().map(String::as_str), Some("renew"));
}

#[test]
fn hiragana_is_never_committed() {
    let answers = [converted(&["さがす"], 0, &["探す"])].into();
    let mut engine = Fake { answers, knows_kana: true, ..Fake::default() };
    assert_eq!(found(&mut engine, "さがす"), Some(vec![("さがす".into(), 1)]));
    assert_eq!(engine.sent, ["さがす", "renew"]);
    let mut engine = Fake::default();
    assert_eq!(found(&mut engine, "さがす"), Some(Vec::new()));
}

#[test]
fn a_newer_question_stops_the_keys() {
    let mut engine = Fake { escapes: 1, ..Fake::default() };
    let mut left = 2;
    let mut is_stale = || {
        left -= 1;
        left < 0
    };
    assert_eq!(look_up(&mut engine, "kisha", &mut is_stale).expect("engine"), None);
    // 打った分は消す
    assert_eq!(engine.sent, ["107", "105", "escape"]);
}

/// 頼んだ読みと、その答え。
type Found = Vec<(String, Vec<Segment>)>;

/// `keys` を順に頼み、`idle` だけ使わずに終わるまでの返事。
fn served(place: &Place<'_>, idle: Duration, keys: &[String]) -> (Found, Result<(), String>) {
    let (sender, replies) = channel();
    let control = Control::default();
    thread::scope(|s| {
        s.spawn(|| run(place, idle, &control, |reply, done| sender.send((reply, done)).expect("open")));
        let mut found = Vec::new();
        let mut keys = keys.iter();
        // 新しい頼みは前のものを止めるので、答えを待ってから次を頼む
        keys.next().into_iter().for_each(|key| control.tell(Order::Candidates(key.clone())));
        loop {
            match replies.recv_timeout(crate::LIMIT).expect("reply") {
                (Reply::Candidates(key, segments), false) => {
                    found.push((key, segments));
                    keys.next().into_iter().for_each(|key| control.tell(Order::Candidates(key.clone())));
                }
                (Reply::Ended(how), true) => return (found, how),
                other => panic!("{other:?}"),
            }
        }
    })
}

fn entries(dir: &Path) -> Vec<String> {
    let names = fs::read_dir(dir).expect("dir").map(|e| e.expect("entry").file_name());
    names.map(|name| name.into_string().expect("name")).collect()
}

#[test]
fn a_helper_that_cannot_start_leaves_nothing() {
    let dir = tempfile::tempdir().expect("dir");
    let (home, profile) = (dir.path().join("home"), dir.path().join("profile"));
    fs::create_dir(&profile).expect("profile");
    fs::write(profile.join("user_dictionary.db"), "x").expect("write");
    let place = Place { helper: &dir.path().join("none"), profile: &profile, home: &home };
    let (found, how) = served(&place, crate::LIMIT, &["kisha".into()]);
    assert!(found.is_empty() && how.is_err_and(|why| why.ends_with("(M-x mozc-restart)")));
    assert_eq!((entries(&home).len(), entries(&profile)), (0, vec!["user_dictionary.db".to_owned()]));
}

/// ネットワークの上のものは、写すだけでも相手に認証情報が送られる。
#[test]
fn a_dictionary_elsewhere_is_not_even_copied() {
    let dir = tempfile::tempdir().expect("dir");
    let home = dir.path().join("home");
    for profile in [r"\\127.0.0.1\elecxide-never\mozc", "mozc"] {
        let place = Place { helper: dir.path(), profile: Path::new(profile), home: &home };
        let (_, how) = served(&place, crate::LIMIT, &["kisha".into()]);
        assert!(how.is_err_and(|why| why.contains("the Mozc profile folder must be")), "{profile}");
        assert!(!home.exists(), "{profile}: 写し始めた");
    }
}

#[test]
fn what_was_stopped_does_not_start() {
    let dir = tempfile::tempdir().expect("dir");
    let place = Place { helper: dir.path(), profile: dir.path(), home: dir.path() };
    let (sender, replies) = channel();
    run(&place, crate::LIMIT, &crate::stopped(), |reply, done| sender.send((reply, done)).expect("open"));
    let all: Vec<_> = replies.try_iter().collect();
    assert!(matches!(&all[..], [(Reply::Ended(Ok(())), true)]), "{all:?}");
}

/// 起動を待つ間でも、止められたらすぐに終わり、写しを残さない。
#[test]
fn a_helper_that_never_answers_is_given_up_when_stopped() {
    // 何も言わないものと、名乗った後に黙るもの
    for greeting in ["starting", "((mozc-emacs-helper . t))"] {
        given_up_when_stopped(greeting);
    }
}

fn given_up_when_stopped(greeting: &str) {
    let dir = tempfile::tempdir().expect("dir");
    let (home, profile) = (dir.path().join("home"), dir.path().join("profile"));
    let helper = crate::silent_program(dir.path(), greeting);
    let place = Place { helper: &helper, profile: &profile, home: &home };
    let (sender, replies) = channel();
    let control = Control::default();
    thread::scope(|s| {
        s.spawn(|| run(&place, crate::LIMIT, &control, |reply, _| _ = sender.send(reply)));
        crate::wait_until("写し", || home.exists() && !entries(&home).is_empty());
        let begun = std::time::Instant::now();
        control.stop();
        assert!(matches!(replies.recv_timeout(crate::LIMIT), Ok(Reply::Ended(Ok(())))));
        assert!(begun.elapsed() < Duration::from_secs(8), "{greeting}: {:?}", begun.elapsed());
    });
    assert!(entries(&home).is_empty());
}

/// 前に落ちて残った写しは消す。新しいものは、ほかの窓が使っているかもしれない。
#[test]
fn old_copies_are_swept() {
    let dir = tempfile::tempdir().expect("dir");
    let home = dir.path().join("home");
    for name in ["mozc-lookup-1-0", "mozc-lookup-2-0", "mozc"] {
        fs::create_dir_all(home.join(name)).expect("dir");
        fs::write(home.join(name).join("user_dictionary.db"), "x").expect("write");
    }
    crate::make_old(&home.join("mozc-lookup-1-0"));
    crate::make_old(&home.join("mozc"));
    let place = Place { helper: &dir.path().join("none"), profile: &home.join("mozc"), home: &home };
    assert!(served(&place, crate::LIMIT, &["kisha".into()]).1.is_err());
    let mut left = entries(&home);
    left.sort();
    assert_eq!(left, ["mozc", "mozc-lookup-2-0"]);
}

/// 本物の helper。読みが、`migemo` の読みと合うことも確かめる。
#[test]
fn the_real_helper_is_asked() {
    let Some(helper) = crate::mozc_helper() else { return };
    let dir = tempfile::tempdir().expect("dir");
    let (home, profile) = (dir.path().join("home"), dir.path().join("profile"));
    let word =
        lexicon::Word {
            reading: "きしゃ".into(), word: "帰社王".into(), part: 1, comment: String::new()
        };
    host::lexicon::run(&profile, lexicon::Order::Add(word)).expect("dictionary");
    let typed = [
        "kisha",
        "watashinonamaeha",
        "gakkou",
        "shimbun",
        "toukyou",
        "chiisai",
        "tukue",
        "matcha",
        "onna",
        "konnichiha",
        "kan'i",
        "hon",
        "kitte",
        "ko-hi-",
        "zyagaimo",
        "thi-mu",
        "vaiorin",
        "wosagasu",
        "さがす",
        "わたしのなまえは",
        "kisha",
    ];
    let keys: Vec<_> =
        typed.iter().map(|typed| Query::read(typed).and_then(|q| q.key()).expect("key")).collect();
    let place = Place { helper: &helper, profile: &profile, home: &home };
    let (found, how) = served(&place, Duration::from_millis(100), &keys);
    if !cfg!(windows) && how.as_ref().is_err_and(|why| why.contains("only for typing")) {
        return eprintln!("skipped: {how:?}");
    }
    assert_eq!((how, found.len()), (Ok(()), keys.len()));
    for (typed, (key, segments)) in typed.iter().zip(&found) {
        let reading: String = segments.iter().map(|s| s.reading.as_str()).collect();
        let words = Query::read(typed).expect("query").needles(&[]);
        assert!(words.contains(&reading), "{typed} ({key}): {reading} が {words:?} に無い");
    }
    let has = |n: usize, word: &str| found[n].1[0].candidates.iter().any(|c| c == word);
    assert!(has(8, "女") && has(9, "こんにちは"), "{found:?}");
    assert!(has(0, "記者") && has(0, "汽車") && has(2, "学校") && has(18, "探す"), "{found:?}");
    // ユーザー辞書の語も出て、何度引いても順番は変わらない
    assert!(has(0, "帰社王"), "{:?}", found[0]);
    assert_eq!(found[0], found[20]);
    // 写しは残らず、元のフォルダには何も書かない
    assert_eq!((entries(&home).len(), entries(&profile)), (0, vec!["user_dictionary.db".to_owned()]));
}

/// 写しは使う人の辞書なので、ほかのプログラムが少しの間つかんでいても、消し残さない。
#[cfg(windows)]
#[test]
fn a_copy_held_for_a_moment_is_still_removed() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().expect("dir");
    let (home, profile) = (dir.path().join("home"), dir.path().join("profile"));
    fs::create_dir(&profile).expect("dir");
    for name in ["config1.db", "user_dictionary.db"] {
        fs::write(profile.join(name), "x").expect("write");
    }
    let helper = crate::silent_program(dir.path(), "starting");
    let place = Place { helper: &helper, profile: &profile, home: &home };
    let control = Control::default();
    thread::scope(|s| {
        s.spawn(|| run(&place, crate::LIMIT, &control, |_, _| {}));
        let copied =
            || if home.exists() { entries(&home) } else { Vec::new() }.first().map(|name| home.join(name));
        crate::wait_until("写し", || copied().is_some_and(|copy| copy.join("config1.db").exists()));
        let copy = copied().expect("copy");
        let held = fs::File::options().read(true).share_mode(0).open(copy.join("user_dictionary.db"));
        let held = held.expect("hold");
        control.stop();
        // 名前の順に消すので、片方が消えたなら、もう片方につかえたところ
        crate::wait_until("消し始め", || !copy.join("config1.db").exists());
        thread::sleep(Duration::from_millis(10));
        drop(held);
    });
    assert!(entries(&home).is_empty());
}
