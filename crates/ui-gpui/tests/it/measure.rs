//! 入っている書体で、実際に組む。

use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use editor::{TextMeasure, Typeface};
use gpui::{ShapedLine, TextSystem, WindowTextSystem, black, px};
use settings::Settings;
use style::Style;
use ui_gpui::draw::fonts;
use ui_gpui::draw::measure::{Metrics, Ours};

fn metrics(fonts: &[&str], font_size: usize) -> Metrics {
    // いくつものスレッドで同時に用意すると、DirectWrite が、ある書体を無いと答えることがある
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    // 画面なしの方は、どの文字も同じ高さの偽物を返す
    let system = TextSystem::new(gpui_platform::current_platform(false).text_system());
    fonts::add_bundled(&system);
    let mut installed = system.all_font_names();
    assert!(!installed.is_empty(), "本物の書体で試す");
    installed.sort();
    let fonts = fonts.iter().map(|f| (*f).to_owned()).collect();
    let settings = Settings { fonts, font_size: font_size as _, ..Settings::default() };
    Metrics::new(Rc::new(WindowTextSystem::new(Arc::new(system))), installed.into(), &settings)
}

/// 何も選ばなければ、書体を入れていない PC でも JetBrains Mono で描く。
#[test]
fn the_bundled_font_is_the_standard_one() {
    let (m, chosen) = (metrics(&[], 20), metrics(&["JetBrains Mono"], 20));
    // JetBrains Mono の半角は、大きさの 0.6 倍
    for text in ["i", "M", "0"] {
        assert!((m.width(text) - 12.).abs() < 0.01, "{text}: {}", m.width(text));
        assert!((chosen.width(text) - 12.).abs() < 0.01, "{text}");
    }
    let font_of = |bold, italic| {
        let style = Style { bold, italic, ..Style::default() };
        m.shape("a", &[(1, style)], black()).runs[0].font_id
    };
    let fonts = [font_of(false, false), font_of(true, false), font_of(false, true), font_of(true, true)];
    for (at, font) in fonts.iter().enumerate() {
        assert!(!fonts[..at].contains(font), "太字と斜体は、別の書体で描く: {fonts:?}");
    }
}

/// モードライン、タブ、ミニバッファ、サイドバーの一覧は、本文の書体と大きさを替えても同じに見える。
#[test]
fn the_bars_and_the_minibuffer_have_fonts_of_their_own() {
    let text = "UTF-8:LF | JSON | あ | L:3 C:122";
    for typeface in [Typeface::Bars, Typeface::Field, Typeface::List] {
        let look = |m: &Metrics| (m.of(typeface).width(text), m.of(typeface).line_height);
        let standard = look(&metrics(&[], 14));
        for (fonts, size) in [(&["Consolas"][..], 14), (&["BIZ UDPゴシック"], 14), (&[], 40)] {
            assert_eq!(look(&metrics(fonts, size)), standard, "{typeface:?} {fonts:?} {size}");
        }
        let own = metrics(&[], 14).of(Typeface::Text(&["Consolas".to_owned()]));
        assert_eq!(look(&own), standard, "バッファの書体にも引かれない");
        assert_eq!(look(&own.of(typeface)), standard, "中では、これより替わらない");
    }
    let m = metrics(&[], 14);
    // 区切りの空白は、等幅の書体より狭い
    assert!(m.of(Typeface::Bars).width(" | ") < metrics(&["Consolas"], 12).width(" | "));
    // 段を描くたびに尋ねるので、同じものを使い回す
    for typeface in [Typeface::Bars, Typeface::Field, Typeface::List] {
        let [a, b] = [(); 2].map(|()| m.in_typeface(typeface).expect("fixed"));
        assert!(Rc::ptr_eq(&a, &b), "{typeface:?}");
    }
    let field = m.of(Typeface::Field);
    assert_eq!(field.width("i"), field.width("M"), "ミニバッファは等幅");
}

/// 日本語の Windows は `Meiryo` を `メイリオ` と呼ぶ。どちらで書いても同じ書体になる。
#[test]
fn a_font_is_found_by_its_english_name_too() {
    let widths = |name| ["i", "M"].map(|text| metrics(&[name], 20).width(text));
    // この書体の無い PC では、どちらも標準のもの
    assert_eq!(widths("Meiryo"), widths("メイリオ"));
}

/// `->` や `!=` を 1 つの絵につなげない。打った文字がそのまま見える。
#[test]
fn letters_are_not_joined() {
    let m = metrics(&[], 20);
    let glyphs = |shaped: &ShapedLine| -> Vec<_> {
        shaped.runs.iter().flat_map(|run| run.glyphs.iter().map(|g| g.id)).collect()
    };
    let shape = |text: &str| glyphs(&m.shape(text, &[(text.len(), Style::default())], black()));
    for text in ["->", "!=", "===", "www", "//"] {
        let apart: Vec<_> = text.chars().flat_map(|c| shape(&c.to_string())).collect();
        assert_eq!(shape(text), apart, "{text}");
    }
}

/// 日本語や絵文字を打っても、同じ段の文字は上下に動かない。
#[test]
fn every_row_has_its_letters_on_the_same_line() {
    for fonts in [&["Consolas"][..], &["BIZ UDPゴシック"], &[]] {
        for font_size in [10, 14, 23] {
            let whole = metrics(fonts, font_size);
            let arial = whole.of(Typeface::Text(&["Arial".to_owned()]));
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
    let arial = m.of(Typeface::Text(&["Arial".to_owned()]));
    assert!(
        !arial.is(&m)
            && arial.of(Typeface::Text(&["Arial".to_owned()])).is(&arial)
            && arial.of(Typeface::Text(&[])).is(&arial)
    );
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
