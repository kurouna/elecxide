//! 配色。`Face` と `Part` に、実際の色を割り当てる。

use std::collections::BTreeMap;

use constants::style::{
    ADDED, ADDED_LINE, CODE_GROUND, CRT_LINE, FILLER, LINE, MIN_CONTRAST, MODIFIED, MODIFIED_LINE,
    MODIFIED_TEXT, REMOVED, REMOVED_LINE,
};
use serde_json::Value;

use crate::{Color, Face, Part, Style};

macro_rules! built_in {
    ($($name:literal,)*) => {
        &[$(($name, include_str!(concat!("../../../assets/themes/", $name, ".json"))),)*]
    };
}

/// 組み込みの配色。先頭が標準。
const BUILT_IN: &[(&str, &str)] = built_in![
    "classic",
    "slate-dark",
    "slate-light",
    "dark",
    "light",
    "cyber",
    "cute",
    "tokyo-night",
    "rose-pine-dawn",
    "gruvbox",
    "nord",
    "forest",
    "e-paper",
    "terminal-green",
    "terminal-amber",
    "terminal-white",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Theme {
    parts: BTreeMap<Part, Color>,
    /// 配色に書いてあるとおりのもの。
    faces: BTreeMap<Face, Style>,
    /// 書いていないものも決め、地に埋もれる色を除いたもの。`apply` が作り直す。
    styles: BTreeMap<Face, Style>,
    /// ブラウン管の画面をまねた配色。
    pub is_crt: bool,
}

impl Theme {
    pub const DEFAULT: &str = BUILT_IN[0].0;

    pub fn names() -> impl Iterator<Item = &'static str> {
        BUILT_IN.iter().map(|(name, _)| *name)
    }

    /// 組み込みの配色。知らない名前なら標準のもの。
    pub fn named(name: &str) -> Self {
        let (_, json) = BUILT_IN.iter().find(|(n, _)| *n == name).unwrap_or(&BUILT_IN[0]);
        let mut theme = Self::default();
        theme.apply(&serde_json::from_str(json).unwrap_or_default());
        theme
    }

    /// 書いてある色だけを替える。`extends` があれば、先にその配色にする。返すのは、読めなかった所の説明。
    pub fn apply(&mut self, spec: &Value) -> Vec<String> {
        let mut problems = Vec::new();
        if let Some(parent) = spec["extends"].as_str() {
            *self = Self::named(parent);
        }
        match &spec["crt"] {
            Value::Null => {}
            Value::Bool(on) => self.is_crt = *on,
            _ => problems.push("invalid value: crt".into()),
        }
        for (name, value) in entries(&spec["ui"]) {
            match (Part::named(name), value.as_str().and_then(Color::parse)) {
                (Some(part), Some(color)) => _ = self.parts.insert(part, color),
                (None, _) => problems.push(format!("unknown color: ui.{name}")),
                (_, None) => problems.push(format!("invalid color: ui.{name}")),
            }
        }
        for (name, value) in entries(&spec["faces"]) {
            match Face::named(name) {
                Some(face) => {
                    let style = self.faces.entry(face).or_default();
                    problems.extend(
                        restyle(style, value).map(|key| format!("invalid value: faces.{name}.{key}")),
                    );
                }
                None => problems.push(format!("unknown face: faces.{name}")),
            }
        }
        self.styles = Face::ALL.iter().map(|face| (*face, self.readable(*face))).collect();
        problems
    }

    /// 地の色に埋もれる文字は、ふつうの文字の色で出す。
    fn readable(&self, face: Face) -> Style {
        let written = self.faces.get(&face).copied();
        let style = written.unwrap_or_else(|| self.absent(face));
        // 線は文字でなく、補完の続きは行番号と同じく、わざと薄い
        let is_faint = face == Face::Line || face == Face::Suggestion && written.is_none();
        if style.background.is_some() || is_faint {
            return style;
        }
        let background = self.color(Part::Background);
        Style { color: style.color.filter(|c| c.contrast(background) >= MIN_CONTRAST), ..style }
    }

    pub fn color(&self, part: Part) -> Color {
        self.parts.get(&part).copied().unwrap_or_default()
    }

    pub fn style(&self, face: Face) -> Style {
        self.styles.get(&face).copied().unwrap_or_default()
    }

    /// 配色に書いていないもの。
    fn absent(&self, face: Face) -> Style {
        let nth = usize::from(!self.is_dark());
        let change = |colors: [u32; 2]| Color(colors[nth]);
        // 1 色だけの配色には、色の違いを持ち込まない
        let text = |colors| match self.is_crt {
            true => Style::default(),
            false => Style { color: Some(change(colors)), ..Style::default() },
        };
        let line = |colors| {
            let over =
                if self.is_crt { self.color(Part::Foreground).faded(CRT_LINE) } else { change(colors) };
            self.color(Part::Background).under(over)
        };
        let ground = |color| Style { background: Some(color), ..Style::default() };
        match face {
            Face::Added => text(ADDED),
            Face::Removed | Face::Notice => text(REMOVED),
            Face::Modified => text(MODIFIED),
            Face::AddedLine => ground(line(ADDED_LINE)),
            Face::RemovedLine => ground(line(REMOVED_LINE)),
            Face::ModifiedLine => ground(line(MODIFIED_LINE)),
            Face::ModifiedText => ground(line(MODIFIED_LINE).under(change(MODIFIED_TEXT))),
            Face::Filler => {
                let line = self.color(Part::LineNumber).faded(FILLER);
                Style { background: Some(self.color(Part::Background).under(line)), ..Style::default() }
            }
            Face::Strong => Style { bold: true, ..Style::default() },
            Face::Emphasis => Style { italic: true, ..Style::default() },
            Face::Strike => Style { strike: true, ..Style::default() },
            Face::Code | Face::CodeBlock => {
                let over = self.color(Part::Foreground).faded(CODE_GROUND);
                Style { background: Some(self.color(Part::Background).under(over)), ..Style::default() }
            }
            Face::Line => {
                let line = self.color(Part::LineNumber).faded(LINE);
                Style { color: Some(self.color(Part::Background).under(line)), ..Style::default() }
            }
            Face::Link => Style { underline: true, ..self.readable(Face::Function) },
            Face::ListMark => self.readable(Face::Keyword),
            // 本文と見間違えないよう、行番号と同じ薄さにする
            Face::Suggestion => Style { color: Some(self.color(Part::LineNumber)), ..Style::default() },
            _ => Style::default(),
        }
    }

    pub fn is_dark(&self) -> bool {
        self.color(Part::Background).luminance() < self.color(Part::Foreground).luminance()
    }
}

fn entries(value: &Value) -> impl Iterator<Item = (&String, &Value)> {
    value.as_object().into_iter().flatten()
}

/// 書いてある所だけを替える。返すのは、読めなかった項目。
fn restyle<'a>(style: &mut Style, spec: &'a Value) -> impl Iterator<Item = &'a String> {
    entries(spec).filter_map(move |(key, value)| {
        let color = || value.as_str().and_then(Color::parse);
        let read = match key.as_str() {
            "color" => color().map(|c| style.color = Some(c)),
            "background" => color().map(|c| style.background = Some(c)),
            "bold" => value.as_bool().map(|on| style.bold = on),
            "italic" => value.as_bool().map(|on| style.italic = on),
            "underline" => value.as_bool().map(|on| style.underline = on),
            "strike" => value.as_bool().map(|on| style.strike = on),
            _ => None,
        };
        read.is_none().then_some(key)
    })
}
