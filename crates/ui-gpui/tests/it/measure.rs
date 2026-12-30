//! 入っている書体で、実際に組む。

use std::rc::Rc;
use std::sync::Arc;

use editor::TextMeasure;
use gpui::{TextSystem, WindowTextSystem, black, px};
use settings::Settings;
use style::Style;
use ui_gpui::draw::measure::{Metrics, Ours};

fn metrics(fonts: &[&str], font_size: usize) -> Metrics {
    // 画面なしの方は、どの文字も同じ高さの偽物を返す
    let system = TextSystem::new(gpui_platform::current_platform(false).text_system());
    let mut installed = system.all_font_names();
    assert!(!installed.is_empty(), "本物の書体で試す");
    installed.sort();
    let fonts = fonts.iter().map(|f| (*f).to_owned()).collect();
    let settings = Settings { fonts, font_size: font_size as _, ..Settings::default() };
    Metrics::new(Rc::new(WindowTextSystem::new(Arc::new(system))), installed.into(), &settings)
}

/// 日本語や絵文字を打っても、同じ段の文字は上下に動かない。
#[test]
fn every_row_has_its_letters_on_the_same_line() {
    for fonts in [&["Consolas"][..], &["BIZ UDPゴシック"], &[]] {
        for font_size in [10, 14, 23] {
            let whole = metrics(fonts, font_size);
            let arial = whole.of(&["Arial".to_owned()]);
            // 見出しの大きさでも
            for m in [arial.scaled(1.5), arial.scaled(1.), whole.scaled(1.3), whole.scaled(1.)] {
                let line_at = |text: &str| {
                    let shaped = m.shape(text, &[(text.len(), Style::default())], black());
                    let (ascent, descent) = (f32::from(shaped.ascent), f32::from(shaped.descent));
                    // gpui が線を引く高さ
                    m.drop_of(&shaped) + (m.line_height - ascent - descent) / 2. + ascent
                };
                let plain = line_at("abc");
                assert!(
                    m.drop_of(&m.shape("abc", &[(3, Style::default())], black())).abs() < 0.01,
                    "英字は動かさない"
                );
                for text in ["abc漢字", "かな", "abc😀", "한글"] {
                    assert!((line_at(text) - plain).abs() < 0.01, "{fonts:?} {font_size} {text}");
                }
            }
        }
    }
}

/// 右から左へ書く文字の中でも、カーソルは文字の間に来て、押した所の文字を返す。
#[test]
fn places_follow_the_shaped_letters() {
    let m = metrics(&["Consolas"], 20);
    let line = "abc שלום def";
    let x = |at: usize| m.x_at(line, at);
    let word = 4..4 + "שלום".len();
    assert!(x(word.start) > x(word.start + 2), "右から左へ進む");
    assert!((x(word.end) - x(word.start)).abs() < 0.01, "語の後の空白は、語の右に描く");
    for (at, _) in line.char_indices().filter(|(at, _)| *at != word.end) {
        let is_leftward = word.contains(&at);
        let inside = x(at) + if is_leftward { -2. } else { 2. };
        assert_eq!(m.byte_at(line, inside), at);
    }
    for joined in ["👨‍👩‍👧‍👦", "🇯🇵", "👍🏽", "e\u{301}"] {
        let line = format!("{joined}|");
        let (start, end) = (m.x_at(&line, 0), m.x_at(&line, joined.len()));
        assert!(start == 0. && end > 0., "{joined}: {end}");
        assert_eq!(m.byte_at(&line, end / 4.), 0, "{joined}");
        assert_eq!(m.byte_at(&line, end + 1.), joined.len(), "{joined}");
    }
}

/// 同じ書体に何度替えても、同じもの。描く側と押す側で、替える回数が違ってよい。
#[test]
fn choosing_the_same_fonts_again_changes_nothing() {
    let m = metrics(&["Consolas"], 14);
    let arial = m.of(&["Arial".to_owned()]);
    assert!(!arial.is(&m) && arial.of(&["Arial".to_owned()]).is(&arial) && arial.of(&[]).is(&arial));
}

#[test]
fn styles_become_lines_and_shapes() {
    let m = metrics(&["Consolas"], 14);
    let run = |style| m.run(3, style, black());
    let struck = run(Style { strike: true, color: Some(style::Color(0xFF00_00FF)), ..Style::default() });
    let line = struck.strikethrough.expect("a line");
    assert_eq!((line.thickness, line.color, struck.underline), (px(1.), Some(struck.color), None));
    assert_ne!(struck.color, black());
    let link = run(Style { underline: true, bold: true, ..Style::default() });
    assert_eq!((link.strikethrough, link.underline.expect("a line").color), (None, Some(black())));
    assert_eq!(link.font.weight, gpui::FontWeight::BOLD);
}

/// クリップボードにあるのが自分の写したものなら、ほかのアプリからは何も来ていない。
#[test]
fn what_was_copied_here_does_not_come_from_others() {
    let text = |s: &str| Some(s.to_owned());
    let mut ours = Ours::default();
    assert_eq!((ours.others(text("a")), ours.others(None)), (text("a"), None));
    ours.wrote("a");
    assert_eq!((ours.others(text("a")), ours.others(text("b"))), (None, text("b")));
    ours.wrote("b");
    assert_eq!((ours.others(text("a")), ours.others(text("b"))), (text("a"), None));
}
