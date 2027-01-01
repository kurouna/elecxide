//! 元: elecxzy `utils/mozc/{routing,MozcController}.test.ts`、`electron/main/MozcService.integration.test.ts`

mod helper;
mod lexicon;
mod lookup;
mod sexp;

use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use editor::{Chord, Input, Preedit};
use host::input_method::{Composer, Engine, Mozc, Reply, Routed};

/// ローマ字を打つと `[abc]` と変換中になり、`enter` で確定する。
#[derive(Debug, Default)]
struct Fake {
    typed: String,
    sent: Rc<RefCell<Vec<String>>>,
}

impl Engine for Fake {
    fn name(&self) -> &'static str {
        "Fake"
    }

    fn send(&mut self, key: &str) -> io::Result<Reply> {
        self.sent.borrow_mut().push(key.into());
        let mut committed = String::new();
        match key {
            "enter" => committed = std::mem::take(&mut self.typed),
            "escape" => self.typed.clear(),
            "down" => return Ok(self.candidate(1)),
            "f9" => return Err(io::ErrorKind::BrokenPipe.into()),
            "49" if self.typed.is_empty() => return Ok(Reply::default()),
            key => self.typed.extend(key.parse::<u8>().ok().map(char::from)),
        }
        let preedit = Preedit { text: self.typed.clone(), ..Preedit::default() };
        Ok(Reply { consumed: true, committed, preedit, taken_back: None })
    }

    /// 候補は `感じ` `漢字` `幹事`。どれを選んでいるかは `down` の数で決まる。
    fn reconvert(&mut self, text: &str) -> io::Result<Option<Reply>> {
        self.sent.borrow_mut().push(format!("reconvert {text}"));
        Ok(match text {
            "漢字" => Some(self.candidate(0)),
            "？" => Some(Reply { consumed: true, ..Reply::default() }),
            _ => None,
        })
    }

    fn undo(&mut self) -> io::Result<Option<Reply>> {
        self.sent.borrow_mut().push("undo".into());
        self.typed = "back".into();
        let preedit = Preedit { text: self.typed.clone(), ..Preedit::default() };
        Ok(Some(Reply { consumed: true, preedit, taken_back: Some(2), ..Reply::default() }))
    }

    fn set_context(&mut self, text: &str) -> io::Result<()> {
        self.sent.borrow_mut().push(format!("context {text}"));
        Ok(())
    }
}

impl Fake {
    fn candidate(&mut self, n: usize) -> Reply {
        let candidates: Vec<String> = ["感じ", "漢字", "幹事"].map(String::from).into();
        self.typed = candidates[n].clone();
        let preedit = Preedit { text: self.typed.clone(), target: Some(0..6), selected: Some(n), candidates };
        Reply { consumed: true, preedit, ..Reply::default() }
    }
}

fn on() -> Composer<Fake> {
    let mut c = Composer::new(Fake::default());
    c.toggle().expect("toggle");
    c
}

fn press(c: &mut Composer<Fake>, key: &str) -> (String, bool) {
    let Routed { inputs, pass } = c.key(Chord::parse(key).expect("key"), || None).expect("reply");
    (show(&inputs), pass)
}

#[test]
fn everything_passes_while_off() {
    let mut c = Composer::new(Fake::default());
    assert_eq!(press(&mut c, "a"), (String::new(), true));
}

#[test]
fn letters_compose_and_enter_commits() {
    let mut c = on();
    assert_eq!(press(&mut c, "a"), ("[a]".into(), false));
    assert_eq!(press(&mut c, "b"), ("[ab]".into(), false));
    assert_eq!(press(&mut c, "Enter"), ("+ab[]".into(), false));
    // 変換中でなければ、改行もカーソルの移動も編集器のもの
    assert_eq!(press(&mut c, "Enter"), (String::new(), true));
    assert_eq!(press(&mut c, "C-f"), (String::new(), true));
}

#[test]
fn a_command_key_commits_first() {
    let mut c = on();
    press(&mut c, "a");
    assert_eq!(press(&mut c, "C-a"), ("+a[]".into(), true));
}

#[test]
fn cancelling_drops_what_was_typed() {
    let mut c = on();
    press(&mut c, "a");
    assert_eq!(press(&mut c, "C-g"), ("[]".into(), false));
    assert_eq!(press(&mut c, "C-g"), (String::new(), true));
}

#[test]
fn a_key_the_engine_ignores_goes_to_the_editor() {
    assert_eq!(press(&mut on(), "1"), (String::new(), true));
}

#[test]
fn turning_off_commits() {
    let mut c = on();
    press(&mut c, "a");
    assert_eq!(c.toggle().expect("toggle").len(), 2);
    assert!(!c.is_on());
}

#[test]
fn a_dead_engine_is_an_error() {
    let mut c = on();
    press(&mut c, "a");
    assert!(c.key(Chord::parse("F9").expect("key"), || None).is_err());
}

fn show(inputs: &[Input]) -> String {
    let show = |i: &Input| match i {
        Input::Text(s) => format!("+{s}"),
        Input::Preedit(p) => format!("[{}]", p.text),
        other => panic!("{other:?}"),
    };
    inputs.iter().map(show).collect()
}

#[test]
fn reconverting_starts_from_the_text_as_it_is() {
    let mut c = Composer::new(Fake::default());
    let inputs = c.reconvert("漢字").expect("engine").inputs;
    assert_eq!(show(&inputs), "[漢字]", "先頭の候補の「感じ」ではなく、元の表記を選ぶ");
    assert!(c.is_on(), "切っていても入る");
    assert_eq!(press(&mut c, "Enter"), ("+漢字[]".into(), false));
}

/// 何も打たずに離れれば、本文は元のまま。
#[test]
fn leaving_an_untouched_reconversion_changes_nothing() {
    let mut c = on();
    let _ = c.reconvert("漢字").expect("engine");
    assert_eq!(press(&mut c, "C-f"), ("[]".into(), true));
    let _ = c.reconvert("漢字").expect("engine");
    assert_eq!(show(&c.commit().expect("commit")), "[]");
    let _ = c.reconvert("漢字").expect("engine");
    press(&mut c, "Down");
    assert_eq!(press(&mut c, "C-f"), ("+漢字[]".into(), true), "候補を動かした後なら、見えているもの");
}

#[test]
fn what_cannot_be_reconverted_is_refused() {
    let mut c = Composer::new(Fake::default());
    assert!(c.reconvert("？").expect("engine").refusal.is_some());
    assert!(c.reconvert("x").expect("engine").refusal.is_some());
    assert!(!c.is_on());
}

/// 変換中に頼むと、先に確定する。その後で断られても、確定した文字は失わない。
#[test]
fn a_refusal_keeps_what_was_committed() {
    for text in ["？", "x"] {
        let mut c = on();
        press(&mut c, "a");
        assert_eq!(show(&c.reconvert(text).expect("engine").inputs), "+a[][]");
    }
}

#[test]
fn only_the_last_commit_can_be_taken_back() {
    let mut c = on();
    assert!(c.undo_commit("ab").expect("engine").refusal.is_some());
    press(&mut c, "a");
    press(&mut c, "b");
    press(&mut c, "Enter");
    assert!(c.undo_commit("xy").expect("engine").refusal.is_some(), "別の文字");
    press(&mut c, "a");
    press(&mut c, "b");
    press(&mut c, "Enter");
    assert_eq!(show(&c.undo_commit("ab").expect("engine").inputs), "[back]");
    press(&mut c, "Enter");
    press(&mut c, "1"); // エンジンに届いたが、使われなかった
    assert!(c.undo_commit("back").expect("engine").refusal.is_some());
}

/// エンジンの消したい長さが本文と違えば、消さない。
#[test]
fn a_different_length_is_not_taken_back() {
    let mut c = on();
    press(&mut c, "a");
    press(&mut c, "Enter");
    assert!(c.undo_commit("a").expect("engine").refusal.is_some());
    assert_eq!(press(&mut c, "C-f"), (String::new(), true), "変換中ではない");
}

/// 手がかりは、打ち始めの 1 打の前にだけ送る。
#[test]
fn the_context_goes_before_the_first_key() {
    let fake = Fake::default();
    let sent = fake.sent.clone();
    let mut c = Composer::new(fake);
    c.toggle().expect("toggle");
    for key in ["a", "b", "Enter", "C-f"] {
        let _ = c.key(Chord::parse(key).expect("key"), || Some("前".into())).expect("reply");
    }
    assert_eq!(*sent.borrow(), ["context 前", "97", "98", "enter"]);
}

/// 本物の helper での変換し直しと、確定の取り消し。
#[test]
fn the_real_helper_converts_again_and_takes_back() {
    let Some(helper) = crate::mozc_helper() else { return };
    let profile = tempfile::tempdir().expect("profile");
    let mut c =
        Composer::new(Mozc::start_typing(&helper, &profile.path().join("mozc"), &|| false).expect("start"));
    let again = c.reconvert("漢字").expect("engine");
    if !cfg!(windows) && again.refusal.is_some() {
        return eprintln!("skipped: this helper cannot convert text again");
    }
    assert_eq!(show(&again.inputs), "[漢字]");
    let key = |c: &mut Composer<Mozc>, key: &str| {
        c.key(Chord::parse(key).expect("key"), || Some("東京の\"\\\"".into())).expect("reply").inputs
    };
    key(&mut c, "Down");
    let done = key(&mut c, "Enter");
    let [Input::Text(text), Input::Preedit(_)] = &done[..] else { panic!("{done:?}") };
    let back = c.undo_commit(text).expect("engine").inputs;
    assert_eq!(show(&back), format!("[{text}]"));
    assert_eq!(show(&key(&mut c, "C-g")), "[]");
    assert_eq!(show(&key(&mut c, "a")), "[あ]");
}

/// 本物の helper。
#[test]
fn the_real_helper_converts() {
    let Some(helper) = crate::mozc_helper() else { return };
    let profile = tempfile::tempdir().expect("profile");
    let mut c =
        Composer::new(Mozc::start_typing(&helper, &profile.path().join("mozc"), &|| false).expect("start"));
    c.toggle().expect("toggle");
    let mut last = Vec::new();
    for key in ["n", "i", "h", "o", "n", "g", "o"] {
        last = c.key(Chord::parse(key).expect("key"), || None).expect("reply").inputs;
    }
    assert!(matches!(&last[..], [Input::Preedit(p)] if p.text == "にほんご"), "{last:?}");
    let space = Chord::parse("Space").expect("key");
    c.key(space, || None).expect("reply");
    let shown = c.key(space, || None).expect("reply").inputs;
    assert!(
        matches!(&shown[..], [Input::Preedit(p)] if p.candidates.len() > 1 && p.selected == Some(1) && p.target.is_some()),
        "{shown:?}"
    );
    let done = c.key(Chord::parse("Enter").expect("key"), || None).expect("reply").inputs;
    assert!(
        matches!(&done[..], [Input::Text(t), Input::Preedit(p)] if !t.is_empty() && p.text.is_empty()),
        "{done:?}"
    );
}

#[test]
fn only_places_on_this_computer_are_used() {
    let dir = tempfile::tempdir().expect("dir");
    let (here, share) = (dir.path().join("mozc"), PathBuf::from(r"\\127.0.0.1\elecxide-never\mozc"));
    let refused = |helper: &Path, profile: &Path| {
        let why = Mozc::start_typing(helper, profile, &|| false).expect_err("refused").to_string();
        assert!(!here.exists(), "{why}: フォルダを作った");
        why
    };
    for elsewhere in [Path::new("mozc"), &share] {
        let why = refused(elsewhere, &here);
        assert!(why.starts_with("the Mozc helper must be "), "{why}");
        let why = refused(&dir.path().join("helper"), elsewhere);
        assert!(why.starts_with("the Mozc profile folder must be "), "{why}");
    }
}

/// 差し替えたときに、版と一緒に書いた値を直し忘れない。
#[test]
fn the_bundled_helper_is_the_one_written_down() {
    if !cfg!(windows) {
        return;
    }
    let vendor = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/mozc");
    let exe = vendor.join("mozc_emacs_helper.exe");
    let told = std::process::Command::new("certutil").arg("-hashfile").arg(exe).arg("SHA256").output();
    let told = String::from_utf8_lossy(&told.expect("certutil").stdout).into_owned();
    let hash = told.lines().map(str::trim).find(|l| l.len() == 64).expect("hash");
    let written = std::fs::read_to_string(vendor.join("README.md")).expect("README");
    assert!(written.contains(&format!("exe の SHA-256 | `{hash}`")), "{hash}");
}
