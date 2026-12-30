//! 配色。`Face` と画面の部品に、実際の色を割り当てる。

use std::collections::BTreeMap;

use editor::Face;
use serde_json::Value;

/// `0xRRGGBBAA`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Color(pub u32);

impl Color {
    /// `#rrggbb` か `#rrggbbaa`。
    fn parse(s: &str) -> Option<Self> {
        let hex = s.strip_prefix('#').filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))?;
        let value = u32::from_str_radix(hex, 16).ok()?;
        match hex.len() {
            6 => Some(Self(value << 8 | 0xFF)),
            8 => Some(Self(value)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub color: Option<Color>,
    pub background: Option<Color>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Theme {
    pub background: Color,
    pub foreground: Color,
    pub cursor: Color,
    pub line_number: Color,
    pub mode_line_background: Color,
    pub mode_line_foreground: Color,
    pub inactive_mode_line_background: Color,
    pub inactive_mode_line_foreground: Color,
    pub minibuffer_background: Color,
    pub minibuffer_foreground: Color,
    pub popup_background: Color,
    pub popup_border: Color,
    pub scrollbar: Color,
    faces: BTreeMap<Face, Style>,
}

/// 組み込みの配色。先頭が標準。
const BUILT_IN: &[(&str, &str)] = &[
    ("slate-dark", include_str!("../../../assets/themes/slate-dark.json")),
    ("slate-light", include_str!("../../../assets/themes/slate-light.json")),
];

impl Theme {
    pub fn names() -> impl Iterator<Item = &'static str> {
        BUILT_IN.iter().map(|(name, _)| *name)
    }

    /// 知らない名前なら標準の配色と、その理由。
    pub fn named(name: &str) -> (Self, Option<String>) {
        let found = BUILT_IN.iter().find(|(n, _)| *n == name);
        let problem = found.is_none().then(|| format!("Unknown theme: {name}"));
        let (_, json) = found.unwrap_or(&BUILT_IN[0]);
        (Self::parse(json).unwrap_or_default(), problem)
    }

    pub fn parse(json: &str) -> Result<Self, String> {
        let root: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let ui = |key: &str| {
            let color = root["ui"][key].as_str().and_then(Color::parse);
            color.ok_or_else(|| format!("missing or invalid color: ui.{key}"))
        };
        let mut theme = Self {
            background: ui("background")?,
            foreground: ui("foreground")?,
            cursor: ui("cursor")?,
            line_number: ui("line-number")?,
            mode_line_background: ui("mode-line-background")?,
            mode_line_foreground: ui("mode-line-foreground")?,
            inactive_mode_line_background: ui("inactive-mode-line-background")?,
            inactive_mode_line_foreground: ui("inactive-mode-line-foreground")?,
            minibuffer_background: ui("minibuffer-background")?,
            minibuffer_foreground: ui("minibuffer-foreground")?,
            popup_background: ui("popup-background")?,
            popup_border: ui("popup-border")?,
            scrollbar: ui("scrollbar")?,
            faces: BTreeMap::new(),
        };
        let faces = root["faces"].as_object().ok_or("missing: faces")?;
        for (name, style) in faces {
            let (face, _) =
                Face::ALL.iter().find(|(_, n)| n == name).ok_or(format!("unknown face: {name}"))?;
            let color = |key: &str| match style.get(key) {
                None => Ok(None),
                Some(v) => {
                    let color = v.as_str().and_then(Color::parse);
                    color.map(Some).ok_or(format!("invalid color: faces.{name}.{key}"))
                }
            };
            let flag = |key: &str| style[key].as_bool().unwrap_or(false);
            theme.faces.insert(
                *face,
                Style {
                    color: color("color")?,
                    background: color("background")?,
                    bold: flag("bold"),
                    italic: flag("italic"),
                    underline: flag("underline"),
                },
            );
        }
        Ok(theme)
    }

    pub fn style(&self, face: Face) -> Style {
        self.faces.get(&face).copied().unwrap_or_default()
    }
}
