//! 図を描く道具の表。どの言葉をどの道具で描くかは、ここだけが決める。

use std::panic::{AssertUnwindSafe, catch_unwind};

use constants::preview::MAX_DIAGRAM_BYTES;
use document::{Draw, Fault, Ink, Picture};

/// 書かれたものから SVG を作る。
pub type Engine = fn(&str, &Ink) -> Result<String, Fault>;

/// 言葉と、描く道具。
///
/// 道具を替えるときは、クレートを足してここの 1 行を替える。
pub const ENGINES: &[(&str, Engine)] = &[("mermaid", mermaid::draw)];

/// 道具がどう失敗しても、文書は見せられるようにする。
pub struct Engines<'a>(pub &'a [(&'a str, Engine)]);

impl Engines<'_> {
    fn find(&self, language: &str) -> Option<Engine> {
        self.0.iter().find(|(name, _)| *name == language).map(|(_, engine)| *engine)
    }
}

impl Draw for Engines<'_> {
    fn knows(&self, language: &str) -> bool {
        self.find(language).is_some()
    }

    fn draw(&self, language: &str, source: &str, ink: &Ink) -> Result<Picture, Fault> {
        let failed = |reason: &str| Fault::Engine(format!("Cannot draw {language}: {reason}"));
        let engine = self.find(language).ok_or_else(|| failed("no engine"))?;
        if source.len() > MAX_DIAGRAM_BYTES {
            return Err(Fault::Source(format!("Too large to draw: {} bytes", source.len())));
        }
        // 道具は `source` と `ink` を読むだけなので、途中で止まっても壊れたものは残らない
        let svg = catch_unwind(AssertUnwindSafe(|| engine(source, ink)));
        let svg = svg.map_err(|_| failed("the engine stopped"))??;
        Picture::read(svg.as_bytes()).ok_or_else(|| failed("the engine made an unreadable picture"))
    }
}
