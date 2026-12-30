//! 並べたものの見た目を決める設定。変わったら、並べ直す。

use std::path::{Path, PathBuf};

use document::Ink;
use serde_json::{Map, Value};
use settings::Settings;
use style::Part;

/// 本文のほかに、絵を変えるもの。
#[derive(Clone, Debug, PartialEq)]
pub(in crate::commands) struct Looks {
    theme: String,
    colors: Map<String, Value>,
    font: String,
    size: usize,
    /// 画像を探し始めるフォルダ。
    pub dir: Option<PathBuf>,
}

impl Looks {
    pub fn is(&self, settings: &Settings, dir: Option<&Path>) -> bool {
        self.dir.as_deref() == dir
            && self.theme == settings.theme
            && self.colors == settings.colors
            && self.size == settings.font_size
            && self.font == font(settings)
    }

    pub fn of(settings: &Settings, dir: Option<&Path>) -> Self {
        Self {
            theme: settings.theme.clone(),
            colors: settings.colors.clone(),
            font: font(settings).into(),
            size: settings.font_size,
            dir: dir.map(ToOwned::to_owned),
        }
    }
}

/// 空なら、OS の標準の書体。
fn font(settings: &Settings) -> &str {
    settings.fonts.first().map_or("", String::as_str)
}

pub(in crate::commands) fn ink(settings: &Settings) -> Ink {
    let theme = settings.theme();
    Ink {
        background: theme.color(Part::Background),
        foreground: theme.color(Part::Foreground),
        is_dark: theme.is_dark(),
        font: font(settings).into(),
        size: settings.font_size as f32,
    }
}
