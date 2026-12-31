//! 起動したときと `M-x about-elecxide` で見せる案内。
//! 元: elecxzy `utils/startupScreen.ts`
//!
//! 中身は同梱の HTML で、プレビューと同じ道で描く。書いてあるキーは、使う人の割り当てを引いて差し込む。
//! `command:` のリンクはこの案内の中でだけ効き、ほかの HTML に書いてあっても動かない。

use std::sync::Arc;

use constants::{APP_NAME, VERSION};
use document::{Format, Picture};

use super::NONE;
use super::preview::looks::ink;
use crate::command::CommandSpec;
use crate::editor::Editor;
use crate::event::{Manuscript, Reply, Task};
use crate::model::buffer::{Buffer, BufferKind};
use crate::model::layer::Layer;

pub(super) const LAYER: Layer = Layer("about");

const PAGE: &str = include_str!("../../../../assets/about/about.html");
const BANNER: &str = include_str!("../../../../assets/about/banner.svg");
/// コマンドを動かすリンクの頭。
const COMMAND: &str = "command:";
/// 見出しの絵の種類。
const SVG: &str = "image/svg+xml";

pub(super) const COMMANDS: &[CommandSpec] = &[CommandSpec::new(
    "about-elecxide",
    "Show the welcome page with the essential keys and where to find help",
    NONE,
    |c| {
        c.editor.show_about();
        Ok(())
    },
)];

impl Editor {
    /// 起動したままで、まだ何も開いても打ってもいなければ、案内を見せる。
    pub fn show_startup(&mut self) {
        let is_blank = |b: &Buffer| b.kind == BufferKind::Scratch && b.text().is_empty();
        let is_untouched = self.buffers.iter().count() == 1 && self.buffers.iter().all(|(_, b)| is_blank(b));
        if self.settings().show_startup_screen && is_untouched {
            self.show_about();
        }
    }

    /// キーの割り当ては変わるので、見せるたびに作り直す。
    fn show_about(&mut self) {
        let shown = self.buffers.find(|b| b.layer == Some(LAYER));
        let id = shown.unwrap_or_else(|| {
            let mut buffer = Buffer::listing(&format!("*{APP_NAME}*"), self.env.line_ending);
            buffer.layer = Some(LAYER);
            buffer.actions = &[("preview-follow-link", "run"), ("quit-window", "quit")];
            self.buffers.add(buffer)
        });
        let task = Task::Typeset {
            manuscript: Manuscript::Text(self.about_page().as_str().into(), Format::Html),
            ink: ink(self.settings()),
            dir: None,
            drawings: Arc::default(),
        };
        self.start(task, Some(id), |e, answer, _| {
            let Reply::Typeset { sheet, .. } = answer.reply else { return };
            if let Some(buffer) = answer.owner.and_then(|id| e.buffers.get_mut(id)) {
                buffer.show_sheet(*sheet);
                e.follow_edits();
            }
        });
        self.show_buffer(id);
    }

    /// `{{…}}` を埋めた案内。
    fn about_page(&self) -> String {
        let mut page = String::with_capacity(PAGE.len() + BANNER.len() * 2);
        let mut rest = PAGE;
        while let Some((before, (name, after))) =
            rest.split_once("{{").and_then(|(before, after)| Some((before, after.split_once("}}")?)))
        {
            page.push_str(before);
            match name {
                "version" => page.push_str(VERSION),
                "banner" => page.push_str(&Picture::embed(SVG, BANNER.as_bytes())),
                _ => match name.strip_prefix("key:") {
                    Some(command) => page.push_str(&self.about_key(command)),
                    None => debug_assert!(false, "知らない差し込み: {name}"),
                },
            }
            rest = after;
        }
        page + rest
    }

    /// コマンドを動かす、いちばん短いキー。割り当てが無ければ `M-x` から。
    fn about_key(&self, command: &str) -> String {
        let keys = self.keyboard.keymaps.keys_of(&[Layer::GLOBAL], command);
        let key = keys.into_iter().next().unwrap_or_else(|| format!("M-x {command}"));
        let key = key.replace('&', "&amp;").replace('<', "&lt;");
        format!("<kbd>{key}</kbd>")
    }
}

/// 案内の中のリンクが動かすコマンド。
pub(super) fn command_of(buffer: &Buffer, link: &str) -> Option<String> {
    link.strip_prefix(COMMAND).filter(|_| buffer.layer == Some(LAYER)).map(ToOwned::to_owned)
}
