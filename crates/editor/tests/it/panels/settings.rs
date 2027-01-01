//! 設定のサイドバー。元: elecxzy `components/SettingsSidebar*.dom.test.tsx`

use editor::{Bottom, Effect, HostEvent, Input, WindowFrame};
use settings::Setting;
use testkit::Harness;

fn panel(h: &Harness) -> WindowFrame {
    h.frame().windows.into_iter().find(|w| w.is_panel).expect("panel")
}

fn row(h: &Harness) -> (String, String) {
    let w = panel(h);
    let row = &w.rows[w.cursor.expect("cursor").row];
    (row.text.trim().to_owned(), row.tail.clone().map(|(tail, _)| tail).unwrap_or_default())
}

fn bottom(h: &Harness) -> String {
    match h.frame().bottom {
        Bottom::Echo(s) => s,
        Bottom::Prompt { label, input, .. } => label + &input.text,
    }
}

/// 設定を開き、`key` の行へ動く。
fn at(key: &str) -> Harness {
    let mut h = Harness::new("|text");
    h.keys("C-c s");
    go_to(&mut h, key);
    h
}

fn go_to(h: &mut Harness, key: &str) {
    let label = Setting::find(key).expect(key).label;
    h.keys("M-<");
    for _ in 0..100 {
        if row(h).0 == label {
            return;
        }
        h.keys("j");
    }
    panic!("no {key}");
}

#[test]
fn every_setting_is_listed() {
    let mut h = Harness::new("|text");
    h.keys("C-c s");
    Setting::all().for_each(|s| go_to(&mut h, s.key));
}

#[test]
fn a_flag_turns_on_and_off() {
    let mut h = at("lineNumberMode");
    assert_eq!(row(&h), ("Line number mode".into(), "off".into()));
    assert_eq!(bottom(&h), "Whether line numbers appear in the gutter");
    h.keys("Enter");
    assert!(h.editor.settings().line_numbers);
    assert_eq!((row(&h).1.as_str(), panel(&h).is_active), ("● on", true));
    assert_eq!(bottom(&h), "Whether line numbers appear in the gutter. Standard: off");
    h.keys("Space");
    assert_eq!(row(&h).1, "off");
}

#[test]
fn a_number_steps_and_can_be_typed() {
    let mut h = at("tabWidth");
    h.keys("l l h");
    assert_eq!(row(&h).1, "● 5");
    h.keys("Enter");
    h.type_text("8");
    h.keys("Enter");
    assert_eq!((h.editor.settings().tab_width, panel(&h).is_active), (8, true));
    h.keys("r");
    assert_eq!((row(&h).1.as_str(), bottom(&h).as_str()), ("4", "Tab width reset to 4"));
    assert!(h.effects.iter().any(|e| matches!(e, Effect::Remember { key: "tabWidth", .. })));
}

#[test]
fn a_choice_goes_round_and_what_has_no_next_says_so() {
    let mut h = at("crtEffect");
    h.keys("h");
    assert_eq!(row(&h).1, "● off");
    h.keys("l");
    assert_eq!(row(&h).1, "auto");
    go_to(&mut h, "fontFamily");
    h.keys("l");
    assert_eq!(bottom(&h), "Press Enter to type a value");
}

#[test]
fn sections_close_and_words_narrow() {
    let mut h = Harness::new("|text");
    h.keys("C-c s");
    let all = panel(&h).rows.len();
    h.keys("h");
    assert!(panel(&h).rows[1].text.starts_with('▾'), "次の見出し");
    h.keys("/");
    h.type_text("git trust");
    let texts = |h: &Harness| panel(h).rows.into_iter().map(|r| r.text).collect::<Vec<_>>();
    assert_eq!(texts(&h), ["Filter: git trust", "▾ Files", "    Trusted Git repositories"]);
    assert_eq!(panel(&h).cursor.map(|c| c.row), Some(2), "最初に見つかった項目を選ぶ");
    h.keys("Enter");
    assert_eq!(texts(&h).len(), 3);
    h.keys("/");
    assert_eq!(bottom(&h), "Filter settings: git trust");
    h.keys("C-g l");
    assert_eq!(panel(&h).rows.len(), all, "やめれば、すべて見せる");
    h.keys("/").type_text("show-git-branch");
    assert_eq!(panel(&h).cursor.map(|c| c.row), Some(2), "`M-x` の名前でも見つかる");
    h.keys("C-g l");
    // 閉じるボタンも、問いをやめるのは同じ
    h.type_text("x").keys("/").type_text("git trust");
    let _ = h.send(Input::Host(HostEvent::CloseRequested));
    assert_eq!(panel(&h).rows.len(), all);
}
