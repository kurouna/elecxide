//! 入っている書体で、実際に組む。

use std::rc::Rc;
use std::sync::Arc;

use gpui::{TextSystem, WindowTextSystem, black};
use settings::Settings;
use style::Style;
use ui_gpui::draw::measure::Metrics;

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
            for m in [whole.of(&["Arial".to_owned()]), whole] {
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
