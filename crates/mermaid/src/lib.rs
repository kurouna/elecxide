//! mermaid の図を SVG にする。mermaid-rs-renderer を知るのはここだけ。
//!
//! 道具は、入れ子の深いものでスタックが溢れ、線の多いものでは何十秒も終わらない。編集器の中では呼ばず、別のプロセスで動かす。

use std::panic::catch_unwind;

use document::{Fault, Ink};
use mermaid_rs_renderer::{
    DiagramKind, LayoutConfig, ParseError, Theme, compute_layout, parse_mermaid, render_svg, validator,
};
use style::Color;

/// 地に重ねる文字の色の濃さ。
const FILL: f32 = 0.08;
const GROUP: f32 = 0.04;
const BORDER: f32 = 0.45;
const LINE: f32 = 0.7;

/// 円グラフの扇の色と、上に置く文字の色。道具の暗い配色は地に沈むので、地によらず明るい扇に暗い文字を置く。
const SLICES: [&str; 12] = [
    "#8fb4f0", "#f2b27a", "#9ed89a", "#f09a9a", "#c3a6ee", "#ecd982", "#86d6cd", "#f0a8d0", "#c4dc86",
    "#94d0f0", "#d6bc9c", "#b8bec8",
];
const ON_SLICE: &str = "#222222";

/// 絵か、読めない理由。道具は、書きかけの図で落ちることがある。それも、読めないものとして返す。
pub fn draw(source: &str, ink: &Ink) -> Result<String, Fault> {
    catch_unwind(|| draw_with_tool(source, ink))
        .unwrap_or_else(|_| Err(mistake("this diagram cannot be read".into())))
}

fn mistake(reason: String) -> Fault {
    Fault::Source(format!("Mermaid: {reason}"))
}

fn draw_with_tool(source: &str, ink: &Ink) -> Result<String, Fault> {
    match validator::validate(source) {
        // 宣言した人のほかに、後から出てくる人がいてもよい。道具の検査だけが断る
        Ok(()) | Err(ParseError::UnknownParticipant { .. }) => {}
        Err(error) => return Err(mistake(error.to_string())),
    }
    let graph = parse_mermaid(source).map_err(|error| mistake(error.to_string()))?.graph;
    let theme = theme(ink, graph.kind);
    let config = LayoutConfig::default();
    Ok(render_svg(&compute_layout(&graph, &theme, &config), &theme, &config))
}

/// 道具が明るい地の色を決め打ちしている種類。暗い地に置くと、文字が読めない。
fn has_fixed_colors(kind: DiagramKind) -> bool {
    use DiagramKind::{C4, Quadrant, Requirement, Sankey, Timeline};
    matches!(kind, C4 | Quadrant | Requirement | Sankey | Timeline)
}

fn theme(ink: &Ink, kind: DiagramKind) -> Theme {
    let is_fixed = has_fixed_colors(kind);
    let base = if ink.is_dark && !is_fixed { Theme::dark() } else { Theme::mermaid_default() };
    let quotes = |c: char| matches!(c, '"' | '\'' | '<' | '>' | '&' | ',' | ';' | '\\');
    let font_family = format!("{}, sans-serif", ink.font.replace(quotes, ""));
    let base = Theme { font_family, font_size: ink.size, ..base };
    if is_fixed {
        return base;
    }
    let color = |amount: f32| hex(ink.background.under(ink.foreground.faded(amount)));
    let (background, text) = (color(0.), color(1.));
    let (fill, group, border, line) = (color(FILL), color(GROUP), color(BORDER), color(LINE));
    Theme {
        pie_colors: SLICES.map(Into::into),
        pie_section_text_color: ON_SLICE.into(),
        pie_stroke_color: background.clone(),
        pie_outer_stroke_color: border.clone(),
        pie_opacity: 1.,
        primary_color: fill.clone(),
        primary_text_color: text.clone(),
        primary_border_color: border.clone(),
        line_color: line.clone(),
        secondary_color: fill.clone(),
        tertiary_color: group.clone(),
        edge_label_background: background.clone(),
        cluster_background: group,
        cluster_border: border.clone(),
        background,
        sequence_actor_fill: fill.clone(),
        sequence_actor_border: border.clone(),
        sequence_actor_line: line,
        sequence_note_fill: fill.clone(),
        sequence_note_border: border.clone(),
        sequence_activation_fill: fill,
        sequence_activation_border: border,
        pie_title_text_color: text.clone(),
        pie_legend_text_color: text.clone(),
        text_color: text,
        ..base
    }
}

fn hex(color: Color) -> String {
    let [r, g, b] = color.rgb();
    format!("#{r:02x}{g:02x}{b:02x}")
}
