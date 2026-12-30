//! mermaid の図。元: elecxzy `test/mermaidRendererContract.ts`、`src/utils/mermaid/peleRenderer.dom.test.ts`

use std::collections::BTreeSet;

use document::{Fault, Ink, Picture, PictureSource};
use mermaid_rs_renderer::{DiagramKind, parse_mermaid};
use proptest::prelude::*;
use style::Color;

const DARK: Ink = ink(Color(0x1e1e_2eff), Color(0xcdd6_f4ff), true);
const LIGHT: Ink = ink(Color(0xffff_ffff), Color(0x2222_22ff), false);

const fn ink(background: Color, foreground: Color, is_dark: bool) -> Ink {
    Ink { background, foreground, is_dark, font: String::new(), size: 14. }
}

/// 種類ごとの小さな図と、中に出るはずの言葉。
const KINDS: &[(&str, &str)] = &[
    ("flowchart TD\n A[開始] -->|はい| B{判断}\n subgraph 囲み\n B --> C((丸))\n end", "開始"),
    ("graph LR; A-->B", "B"),
    (
        "sequenceDiagram\n participant A as 利用者\n A->>B: 挨拶\n B-->>A: 返事\n Note over A,B: 覚え書き",
        "利用者",
    ),
    ("classDiagram\n Animal <|-- Duck\n Duck : +swim()", "swim"),
    ("stateDiagram-v2\n [*] --> 待機\n 待機 --> [*]", "待機"),
    ("erDiagram\n CUSTOMER ||--o{ ORDER : places", "places"),
    ("pie title 果物\n \"りんご\" : 40\n \"Banana\" : 60", "りんご"),
    ("gantt\n dateFormat YYYY-MM-DD\n section 設計\n 調査 :a1, 2026-01-01, 10d", "調査"),
    ("mindmap\n  root((中心))\n    枝", "中心"),
    ("gitGraph\n commit\n branch dev\n commit", "dev"),
    ("journey\n title 一日\n section 朝\n 起きる: 5: 私", "起きる"),
    ("timeline\n title 歴史\n 2024 : 開始", "歴史"),
    ("quadrantChart\n x-axis Low --> High\n A: [0.3, 0.6]", "High"),
    ("xychart-beta\n x-axis [1月, 2月]\n bar [10, 50]", "1月"),
    ("requirementDiagram\n requirement r {\n id: 1\n text: t\n }", "ID: 1"),
    ("sankey-beta\nA,B,10", "10"),
    ("block-beta\n columns 2\n a b", "b"),
    (
        "C4Context\n title 全体\n Person(a, \"利用者\")\n System(b, \"編集器\")\n Rel(a, b, \"使う\")",
        "利用者",
    ),
    ("zenuml\n A->B: greet", "greet"),
    ("packet-beta\n 0-15: \"Source\"\n 16-31: \"Target\"", "Source"),
    ("kanban\n todo[これから]\n  a[調べる]", "調べる"),
    ("architecture-beta\n service db(database)[Store]\n service web(server)[Web]\n db:L -- R:web", "Store"),
    ("radar-beta\n axis a[\"速さ\"], b[\"軽さ\"], c[\"広さ\"]\n curve x[\"X\"]{1,2,3}", "速さ"),
    ("treemap-beta\n\"Root\"\n    \"Leaf\": 10", "Leaf"),
];

/// 道具の知っている種類の名前。種類が増えると、ここがコンパイルできなくなる。そのときは `COUNT` と `KINDS` にも足す。
fn name(kind: DiagramKind) -> String {
    use DiagramKind::*;
    match kind {
        Flowchart | Class | State | Sequence | Er | Pie | Mindmap | Journey | Timeline | Gantt
        | Requirement | GitGraph | C4 | Sankey | Quadrant | ZenUML | Block | Packet | Kanban
        | Architecture | Radar | Treemap | XYChart => format!("{kind:?}"),
    }
}
const COUNT: usize = 23;

#[test]
fn no_kind_is_left_out() {
    let kind = |(source, _): &(&str, _)| name(parse_mermaid(source).expect(source).graph.kind);
    let kinds: BTreeSet<_> = KINDS.iter().map(kind).collect();
    assert_eq!(kinds.len(), COUNT, "{kinds:?}");
}

fn draw(source: &str, ink: &Ink) -> String {
    mermaid::draw(source, ink).unwrap_or_else(|fault| panic!("{source}: {fault:?}"))
}

#[test]
fn every_kind_becomes_a_picture() {
    for (source, word) in KINDS {
        for ink in [&DARK, &LIGHT] {
            let svg = draw(source, ink);
            assert!(svg.contains(word), "{word} が無い: {svg}");
            let picture = Picture::read(svg.as_bytes()).unwrap_or_else(|| panic!("{source}"));
            assert!(picture.width < 4000. && picture.height < 4000., "{source}");
        }
    }
}

/// 地と文字は、編集器の色と書体に合わせる。
#[test]
fn colors_and_the_font_come_from_the_editor() {
    let mut ink = DARK;
    ink.font = "My \"Font\" <&".into();
    let svg = draw("flowchart LR\n A --> B", &ink);
    assert!(svg.contains("#1e1e2e") && svg.contains("#cdd6f4"), "{svg}");
    assert!(svg.contains("My Font"), "{svg}");
    assert!(Picture::read(svg.as_bytes()).is_some() && !svg.contains("<&"), "{svg}");
    let big =
        |size| Picture::read(draw("graph LR; AAAA-->B", &Ink { size, ..LIGHT }).as_bytes()).map(|p| p.width);
    assert!(big(28.) > big(14.));
}

/// 色を選べない種類は、暗い画面でも明るい地に描く。
#[test]
fn kinds_with_fixed_colors_stay_readable() {
    for (source, _) in KINDS {
        let is_fixed =
            ["C4", "timeline", "quadrant", "requirement", "sankey"].iter().any(|k| source.starts_with(k));
        assert_eq!(draw(source, &DARK).contains("#1e1e2e"), !is_fixed, "{source}");
    }
}

/// 円の中の文字は、暗い画面でも扇の色の上で読める。
#[test]
fn pie_labels_stand_out() {
    let slices: String = (1..=12).map(|n| format!("\n \"{n}\" : 1")).collect();
    let svg = draw(&format!("pie{slices}"), &DARK);
    let after = |text: &str, mark: &str| {
        text.split(mark)
            .nth(1)
            .and_then(|v| Color::parse(v.split('"').next()?))
            .unwrap_or_else(|| panic!("{text}"))
    };
    let label = svg.split("<text").find(|t| t.contains('%')).expect("a label");
    let text = after(label, "fill=\"");
    let slices: Vec<_> = svg.split("<path").skip(1).filter(|p| p.contains("fill=\"#")).collect();
    assert!(slices.len() >= 12, "{svg}");
    for slice in slices {
        assert!(!slice.contains("opacity=\"0"), "透けると、下の地と混ざる: {slice}");
        assert!(after(slice, "fill=\"").contrast(text) > 4.5, "{slice}");
    }
}

#[test]
fn mistakes_are_told() {
    for source in ["", " \n", "not a diagram at all", "\0\u{1}", "%% 覚え書き"] {
        assert!(matches!(mermaid::draw(source, &DARK), Err(Fault::Source(_))), "{source:?}");
    }
    let Err(Fault::Source(reason)) = mermaid::draw("flowchart LR\n A --> B\n subgraph x\n C", &DARK) else {
        panic!("閉じていない囲み")
    };
    assert!(reason.contains("line 3"), "{reason}");
}

/// 前置きと注記があっても描く。
#[test]
fn front_matter_and_comments_are_skipped() {
    for head in ["---\ntitle: t\n---\n", "%% note\n", "%%{init: {'theme':'forest'}}%%\n", "\n\n"] {
        assert!(draw(&format!("{head}flowchart LR\n A --> B"), &DARK).contains(">B<"), "{head}");
    }
}

/// 図に書かれたものは、描く側で働かない。
#[test]
fn nothing_in_a_diagram_reaches_outside() {
    let source = "flowchart LR\n A[\"<img src=x onerror=alert(1)><script>x</script>\"] --> B\n \
                  click A \"javascript:alert(1)\"\n click B \"https://evil-host/\"";
    let svg = draw(source, &DARK);
    let picture = Picture::read(svg.as_bytes()).expect("a picture");
    let PictureSource::Bytes(bytes) = &picture.source else { panic!("{picture:?}") };
    let safe = String::from_utf8_lossy(bytes).into_owned();
    for bad in ["<script", "<img", "<foreignObject", "javascript:", "evil-host"] {
        assert!(!safe.contains(bad), "{bad}: {safe}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    /// 書きかけでも、絵か理由のどちらかになる。
    #[test]
    fn unfinished_text_never_panics(n in 0..KINDS.len(), cut in 0..80usize, junk in "[\\[\\]{}()|:;>\"%\\-ａ \n]{0,6}", at in 0..80usize) {
        let mut source: String = KINDS[n].0.chars().take(cut).collect();
        let at = source.char_indices().map(|(i, _)| i).nth(at).unwrap_or(source.len());
        source.insert_str(at, &junk);
        let _ = mermaid::draw(&source, &LIGHT);
    }
}
