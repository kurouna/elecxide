use constants::effects::{CRT_EDGE, CRT_SCANLINE};
use proptest::prelude::*;
use serde_json::json;
use style::{Color, Face, Part, Theme};

#[test]
fn colours_are_written_in_three_ways() {
    assert_eq!(Color::parse("#fa0"), Some(Color(0xFFAA_00FF)));
    assert_eq!(Color::parse(" #12ab34 "), Some(Color(0x12AB_34FF)));
    assert_eq!(Color::parse("#12ab3480"), Some(Color(0x12AB_3480)));
    for wrong in ["", "red", "#", "#12", "#12345", "#12345g", "12ab34"] {
        assert_eq!(Color::parse(wrong), None, "{wrong}");
    }
}

#[test]
fn contrast_goes_from_one_to_twenty_one() {
    let (black, white) = (Color(0xFF), Color(0xFFFF_FFFF));
    assert_eq!(black.contrast(black), 1.);
    assert!((black.contrast(white) - 21.).abs() < 0.01);
    assert_eq!(black.contrast(white), white.contrast(black));
}

#[test]
fn terminal_themes_imitate_a_crt() {
    for name in Theme::names() {
        assert_eq!(Theme::named(name).is_crt, name.starts_with("terminal-"), "{name}");
    }
    let mut theme = Theme::named("terminal-green");
    assert_eq!(theme.apply(&json!({"crt": false})), [""; 0]);
    assert!(!theme.is_crt);
    assert_eq!(theme.apply(&json!({"crt": "yes"})), ["invalid value: crt"]);
}

/// 走査線と周辺の暗がりを重ねても、本文が読める。
#[test]
fn text_stays_readable_behind_the_glass() {
    let shade = 1. - (1. - CRT_SCANLINE) * (1. - CRT_EDGE) * (1. - CRT_EDGE);
    for name in Theme::names() {
        let theme = Theme::named(name);
        let text = theme.color(Part::Foreground).under(Color(0xFF).faded(shade));
        let contrast = text.contrast(theme.color(Part::Background).under(Color(0xFF).faded(shade)));
        assert!(contrast >= 4.5, "{name}: {contrast}");
    }
}

#[test]
fn a_colour_can_be_laid_over_another() {
    let (white, black) = (Color(0xFFFF_FFFF), Color(0xFF));
    assert_eq!(white.under(black), black);
    assert_eq!(white.under(black.faded(0.)), white);
    assert_eq!(white.under(black.faded(0.4)), Color(0x9999_99FF));
}

/// 色の違い (CIE76)。元: elecxzy `components/diff/diffPalette.test.ts`
fn difference(a: Color, b: Color) -> f32 {
    let lab = |color: Color| {
        let [r, g, b] = [24, 16, 8].map(|shift| {
            let v = (color.0 >> shift & 0xFF) as f32 / 255.;
            if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        });
        let bend = |t: f32| if t > 0.008_856 { t.cbrt() } else { 7.787 * t + 16. / 116. };
        let x = bend((r * 0.4124 + g * 0.3576 + b * 0.1805) / 0.950_47);
        let y = bend(r * 0.2126 + g * 0.7152 + b * 0.0722);
        let z = bend((r * 0.0193 + g * 0.1192 + b * 0.9505) / 1.088_83);
        [116. * y - 16., 500. * (x - y), 200. * (y - z)]
    };
    lab(a).into_iter().zip(lab(b)).map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt()
}

#[test]
fn built_in_themes_are_complete_and_readable() {
    let names: Vec<_> = Theme::names().collect();
    assert_eq!((names.len(), names[0]), (16, Theme::DEFAULT));
    for name in names {
        let json = std::fs::read_to_string(format!("../../assets/themes/{name}.json")).expect(name);
        let spec = serde_json::from_str(&json).expect(name);
        let mut theme = Theme::default();
        assert_eq!(theme.apply(&spec), [""; 0], "{name}");
        assert_eq!(theme, Theme::named(name));

        let color = |part| theme.color(part);
        for part in Part::ALL {
            assert_ne!(color(*part), Color(0), "{name} に {} が無い", part.name());
        }
        let pairs = [
            (Part::Foreground, Part::Background, 4.5),
            (Part::Cursor, Part::Background, 3.),
            (Part::LineNumber, Part::Background, 2.),
            (Part::TitleBarForeground, Part::TitleBarBackground, 3.),
            (Part::ModeLineForeground, Part::ModeLineBackground, 3.),
            (Part::InactiveModeLineForeground, Part::InactiveModeLineBackground, 3.),
            (Part::MinibufferForeground, Part::MinibufferBackground, 4.5),
            (Part::Foreground, Part::PopupBackground, 4.5),
        ];
        for (text, under, least) in pairs {
            let contrast = color(text).contrast(color(under));
            assert!(contrast >= least, "{name}: {} {contrast}", text.name());
        }
        // 文字に重ねる地の色は、その上の文字が読めて、ふつうの地と見分けられる
        for face in [Face::Region, Face::Match, Face::CurrentMatch, Face::Paren, Face::Label, Face::Selected]
        {
            let style = theme.style(face);
            let under = style.background.unwrap_or_else(|| panic!("{name}: {}", face.name()));
            let contrast = style.color.unwrap_or(color(Part::Foreground)).contrast(under);
            assert!(contrast >= 4., "{name}: {} {contrast}", face.name());
            assert!(under.contrast(color(Part::Background)) >= 1.15, "{name}: {}", face.name());
        }
        // 比べて色を付けた行の上でも、本文が読めて、ふつうの行と見分けられる
        for face in [Face::AddedLine, Face::RemovedLine, Face::ModifiedLine, Face::ModifiedText] {
            let under = theme.style(face).background.unwrap_or_else(|| panic!("{name}: {}", face.name()));
            let contrast = color(Part::Foreground).contrast(under);
            assert!(contrast >= 4.5, "{name}: {} {contrast}", face.name());
        }
        // 明るさだけでは、黄色の地が見分けられるか分からない
        let ground = |face| theme.style(face).background.expect("ground");
        for face in [Face::AddedLine, Face::RemovedLine, Face::ModifiedLine] {
            let found = difference(ground(face), color(Part::Background));
            assert!(found >= 18., "{name}: {} {found}", face.name());
        }
        let found = difference(ground(Face::ModifiedText), ground(Face::ModifiedLine));
        assert!(found >= 8., "{name}: {found}");
        // `apply` が捨てる前の色を見る
        for (face, style) in spec["faces"].as_object().into_iter().flatten() {
            let own = style["color"].as_str().filter(|_| style["background"].is_null());
            let contrast =
                own.map_or(21., |c| Color::parse(c).expect("color").contrast(color(Part::Background)));
            assert!(contrast >= 3., "{name}: {face} {contrast}");
        }
    }
}

#[test]
fn dark_themes_are_told_from_light_ones() {
    let dark = Theme::names().filter(|n| Theme::named(n).is_dark());
    let expected = ["slate-dark", "dark", "cyber", "tokyo-night", "gruvbox", "forest"];
    let expected = expected.into_iter().chain(["terminal-green", "terminal-amber", "terminal-white"]);
    assert_eq!(dark.collect::<Vec<_>>(), expected.collect::<Vec<_>>());
}

#[test]
fn an_unknown_name_gives_the_default() {
    assert_eq!(Theme::named("nope"), Theme::named(Theme::DEFAULT));
}

#[test]
fn only_what_is_written_changes() {
    let base = Theme::named("nord");
    let mut theme = base.clone();
    let spec = json!({"ui": {"cursor": "#ff0000"}, "faces": {"comment": {"bold": true}}});
    assert_eq!(theme.apply(&spec), [""; 0]);
    assert_eq!(theme.color(Part::Cursor), Color(0xFF00_00FF));
    assert_eq!(theme.color(Part::Background), base.color(Part::Background));
    let (new, old) = (theme.style(Face::Comment), base.style(Face::Comment));
    assert_eq!((new.bold, new.color, new.italic), (true, old.color, old.italic));
}

#[test]
fn mistakes_are_explained_and_the_rest_is_used() {
    let mut theme = Theme::named("slate-dark");
    let old = theme.style(Face::Comment);
    let spec = json!({
        "ui": {"cursor": "red", "curser": "#fff", "background": "#000"},
        "faces": {"commnet": {}, "comment": {"color": 3, "blink": true}},
    });
    let problems = [
        "invalid color: ui.cursor",
        "unknown color: ui.curser",
        "unknown face: faces.commnet",
        "invalid value: faces.comment.color",
        "invalid value: faces.comment.blink",
    ];
    assert_eq!(theme.apply(&spec), problems);
    assert_eq!(theme.color(Part::Background), Color(0xFF));
    assert_eq!(theme.style(Face::Comment), old);
}

#[test]
fn text_that_would_vanish_uses_the_plain_colour() {
    let mut theme = Theme::named("slate-dark");
    let keyword = theme.style(Face::Keyword).color.expect("color");
    let [r, g, b] = keyword.rgb();
    theme.apply(&json!({"ui": {"background": format!("#{r:02x}{g:02x}{b:02x}")}}));
    assert_eq!(theme.style(Face::Keyword).color, None);
    assert!(theme.style(Face::Region).background.is_some());
}

proptest! {
    #[test]
    fn any_specification_is_survived(key in "[a-z.-]{0,12}", value in "[#0-9a-f]{0,9}") {
        let mut theme = Theme::named("nord");
        theme.apply(&json!({"ui": {key.clone(): value.clone()}, "faces": {key.clone(): value, "tag": key}}));
        prop_assert!(Part::ALL.iter().all(|p| theme.color(*p) != Color(0) || p.name() == key));
    }
}

#[test]
fn changes_can_be_told_apart_in_every_theme() {
    for name in Theme::names() {
        let theme = Theme::named(name);
        let faces = [Face::Added, Face::Removed, Face::Modified].map(|face| theme.style(face).color);
        for color in faces.into_iter().flatten() {
            assert!(color.contrast(theme.color(Part::Background)) >= 3., "{name}: {color:?}");
        }
        assert_eq!(faces.iter().flatten().count(), if theme.is_crt { 0 } else { 3 }, "{name}");
    }
}

/// 書式のある文書の文字は、置かれる地の上で読めて、飾りの線と地は見分けられる。
#[test]
fn documents_are_readable_in_every_theme() {
    for name in Theme::names() {
        let theme = Theme::named(name);
        let ground = |face| theme.style(face).background.unwrap_or_else(|| panic!("{name}: {face:?}"));
        let (page, code) = (theme.color(Part::Background), ground(Face::CodeBlock));
        let contrast =
            |face, under| theme.style(face).color.unwrap_or(theme.color(Part::Foreground)).contrast(under);
        for face in [
            Face::Heading,
            Face::Strong,
            Face::Emphasis,
            Face::Strike,
            Face::Link,
            Face::ListMark,
            Face::Notice,
        ] {
            for under in [page, ground(Face::Code)] {
                assert!(contrast(face, under) >= 3., "{name}: {} {}", face.name(), contrast(face, under));
            }
        }
        // コードの色分け
        for face in Face::ALL.iter().take_while(|face| **face != Face::Heading) {
            assert!(contrast(*face, code) >= 3., "{name}: {} {}", face.name(), contrast(*face, code));
        }
        for under in [code, ground(Face::Code)] {
            assert!(theme.color(Part::Foreground).contrast(under) >= 4.5, "{name}");
            assert!(under.contrast(page) >= 1.05, "{name}: コードの地");
        }
        let line = theme.style(Face::Line).color.expect("a colour").contrast(page);
        assert!(line >= 1.2, "{name}: 線 {line}");
        assert!(theme.style(Face::Link).underline && theme.style(Face::Strike).strike, "{name}");
        assert!(theme.style(Face::Strong).bold && theme.style(Face::Emphasis).italic, "{name}");
    }
}

/// 配色に書いていない色も、使う人が替えた地に埋もれない。
#[test]
fn colours_nobody_wrote_do_not_vanish_either() {
    for face in [Face::Notice, Face::Added, Face::Modified] {
        let mut theme = Theme::named("slate-dark");
        let [r, g, b] = theme.style(face).color.expect("color").rgb();
        theme.apply(&json!({"ui": {"background": format!("#{r:02x}{g:02x}{b:02x}"), "foreground": "#000"}}));
        let shown = theme.style(face).color.unwrap_or(theme.color(Part::Foreground));
        assert!(shown.contrast(theme.color(Part::Background)) >= 3., "{}", face.name());
    }
}

/// 地の色を戻せば、文字の色も戻る。
#[test]
fn a_colour_comes_back_with_its_ground() {
    let base = Theme::named("slate-dark");
    let [keyword, ground] = [base.style(Face::Keyword).color.expect("color"), base.color(Part::Background)];
    let paint = |theme: &mut Theme, color: Color| {
        let [r, g, b] = color.rgb();
        theme.apply(&json!({"ui": {"background": format!("#{r:02x}{g:02x}{b:02x}")}}));
    };
    let mut theme = base.clone();
    paint(&mut theme, keyword);
    assert_eq!(theme.style(Face::Keyword).color, None);
    paint(&mut theme, ground);
    assert!(theme == base);
}
