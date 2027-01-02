//! モードラインに出すもの。何を、どちらの側に、どの順で出し、狭いときに何から省くかを決める。

use std::path::Path;

use constants::display::{COLUMN_SCAN_BYTES, SELECTION_COUNT_BYTES};
use constants::input_method::LATIN;
use settings::ImeIndicator;
use text::Wrap;

use crate::command::counted;
use crate::display::Rows;
use crate::editor::Editor;
use crate::environment::paths;
use crate::event::Action;
use crate::model::buffer::{Buffer, BufferKind, Outside};
use crate::model::view::View;
use crate::window::layout::WindowId;

/// 文字の見せ方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    /// いちばん見てほしいもの。
    Strong,
    /// 無くても困らないもの。
    Quiet,
    /// 気付いてほしい状態。
    Badge,
}

/// 狭いときに省く順。大きいものから省く。
mod rank {
    pub const ALWAYS: u8 = 0;
    pub const PLACE: u8 = 1;
    pub const MODE: u8 = 2;
    pub const CONTEXT: u8 = 3;
    pub const SELECTION: u8 = 4;
    pub const FORMAT: u8 = 5;
    pub const CLOCK: u8 = 6;
    pub const FOLDER: u8 = 7;
}

/// 文字の代わりに描く絵。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// 出したままにできる。
    Pin,
    /// 出したままにしている。
    Pinned,
}

/// ここで選べる設定の、今の値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// 選ぶコマンド。
    pub command: &'static str,
    pub text: String,
    /// 狭くても、最後まで残す。
    pub is_vital: bool,
}

/// 見えていない所で起きていること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// それを出すコマンド。
    pub command: &'static str,
    pub text: String,
    /// 狭くても残す。
    pub is_vital: bool,
    /// 読み上げるときに、どこに打っているかに添える。
    pub is_spoken: bool,
}

/// 並べて出す文字のひとまとまり。`action` があれば押せる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// 前のものとの間に置く文字。並びの先頭に来たら出さない。
    pub joint: &'static str,
    pub text: String,
    /// あれば、`text` の代わりに描く。
    pub icon: Option<Icon>,
    pub tone: Tone,
    pub action: Option<Action>,
    /// 狭いときに省く順 (`rank`)。0 は省かない。
    pub rank: u8,
}

impl Segment {
    fn new(rank: u8, tone: Tone, text: impl Into<String>) -> Self {
        Self { joint: SPACE, text: text.into(), icon: None, tone, action: None, rank }
    }

    fn plain(rank: u8, text: impl Into<String>) -> Self {
        Self::new(rank, Tone::Plain, text)
    }

    fn after(self, joint: &'static str) -> Self {
        Self { joint, ..self }
    }

    fn runs(self, command: &'static str) -> Self {
        Self { action: Some(Action::Command(command)), ..self }
    }
}

/// 狭いときに、`rank` 以上のものを省く。
///
/// 間に文字を置かずにつないであるもの (フォルダと名前) は、前が消えると、その前の文字を引き継ぐ。
pub fn drop_segments(side: &mut Vec<Segment>, rank: u8) {
    let mut left = None;
    side.retain_mut(|segment| {
        if segment.joint.is_empty() {
            segment.joint = left.unwrap_or_default();
        }
        let is_kept = segment.rank < rank;
        left = (!is_kept).then_some(segment.joint);
        is_kept
    });
}

/// 選んでいる量。とても多ければ文字は数えない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selected {
    pub lines: usize,
    pub chars: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModeLine {
    pub is_panel: bool,
    /// 出したままにするか。サイドバーのいちばん上のペインだけが持つ。
    pub pinned: Option<bool>,
    /// 狭ければ、`actions` より先に省く。
    pub choices: Vec<Choice>,
    /// 作って見せる一覧。文字コードや言語は意味が無いので出さない。
    pub is_driven_by_keys: bool,
    /// ここで使うコマンドと、そのキーと名前。
    pub actions: Vec<(&'static str, String)>,
    /// 折り返し方。折り返さなければ `None`。
    pub wrap: Option<&'static str>,
    pub name: String,
    /// ファイルのあるフォルダ。区切りで終わる。
    pub dir: String,
    pub is_modified: bool,
    pub is_read_only: bool,
    /// ディスクの上のファイルが、読んだときと違う。
    pub outside: Outside,
    /// 1 から始まる行と桁。桁は、行がとても長いと数えない。
    pub line: usize,
    pub column: Option<usize>,
    pub selected: Option<Selected>,
    /// 比べているなら、違いの数と何番目か。
    pub comparison: Option<String>,
    /// 最後に選んだ本文のペインだけが持つ。
    pub notice: Option<Notice>,
    pub branch: Option<String>,
    pub encoding: String,
    pub line_ending: &'static str,
    pub language: &'static str,
    pub is_overwrite: bool,
    /// マクロを記録している。
    pub is_recording: bool,
    /// 日本語入力の状態。
    pub input_method: Option<String>,
    pub clock: Option<String>,
}

const WRAPS_WORDS: &str = "Word";
const SPACE: &str = " ";
const BAR: &str = " | ";

impl ModeLine {
    /// 左に寄せるものと、右に寄せるもの。
    pub fn segments(&self) -> [Vec<Segment>; 2] {
        if self.is_panel { self.panel() } else { [self.left(), self.right()] }
    }

    fn panel(&self) -> [Vec<Segment>; 2] {
        let segment = |rank: u8, command: &'static str, text: &str| {
            Segment::new(rank, Tone::Quiet, text).after("  ").runs(command)
        };
        let choice =
            |c: &Choice| segment(if c.is_vital { rank::PLACE } else { rank::CONTEXT }, c.command, &c.text);
        let mut right: Vec<_> = self.choices.iter().map(choice).collect();
        right.extend(self.actions.iter().map(|(command, text)| segment(rank::MODE, command, text)));
        if let Some(is_pinned) = self.pinned {
            let (icon, tone) = if is_pinned { (Icon::Pinned, Tone::Plain) } else { (Icon::Pin, Tone::Quiet) };
            let pin = Segment { icon: Some(icon), ..Segment::new(rank::PLACE, tone, "") };
            right.push(pin.after("  ").runs("panel-toggle-pin"));
            right.push(Segment::new(rank::ALWAYS, Tone::Quiet, "×").after("  ").runs("delete-window"));
        }
        [vec![Segment::new(rank::ALWAYS, Tone::Strong, &self.name)], right]
    }

    /// 状態と、ファイルのパスか名前。
    fn left(&self) -> Vec<Segment> {
        let badge = |text: &str| Segment::new(rank::ALWAYS, Tone::Badge, text).after("  ");
        let mut all = Vec::new();
        all.extend(self.is_recording.then(|| badge("[REC]").runs("end-kbd-macro")));
        all.push(
            Segment::plain(rank::ALWAYS, if self.is_modified { "●" } else { "--" })
                .after("  ")
                .runs("read-only-mode"),
        );
        // `*Occur*` は `%Occur%`、`a.txt` は `%a.txt%`
        let bare = self.name.strip_prefix('*').and_then(|name| name.strip_suffix('*'));
        let bare = bare.filter(|_| self.is_read_only).unwrap_or(&self.name);
        let mark = if self.is_read_only { "%" } else { "" };
        let mut path = Vec::new();
        if self.is_read_only {
            path.push(Segment::plain(rank::ALWAYS, mark));
        }
        if !self.dir.is_empty() {
            path.push(Segment::plain(rank::FOLDER, &self.dir));
        }
        path.push(Segment::new(rank::ALWAYS, Tone::Strong, bare).runs("switch-to-buffer"));
        if self.is_read_only {
            path.push(Segment::plain(rank::ALWAYS, mark));
        }
        path.iter_mut().skip(1).for_each(|s| s.joint = "");
        all.extend(path);
        all.extend(self.comparison.as_ref().map(|told| badge(told).runs("diff-next-difference")));
        all.extend(match self.outside {
            Outside::Same => None,
            Outside::Changed => Some(badge("[Disk]").runs("revert-buffer")),
            Outside::Gone => Some(badge("[Gone]").runs("save-buffer")),
        });
        all.extend(self.notice.as_ref().map(|notice| {
            let rank = if notice.is_vital { rank::ALWAYS } else { rank::CONTEXT };
            Segment { rank, ..badge(&format!("[{}]", notice.text)).runs(notice.command) }
        }));
        all
    }

    fn right(&self) -> Vec<Segment> {
        let bar = |rank: u8, text: &str| Segment::plain(rank, text).after(BAR);
        let mut all = Vec::new();
        let is_list = self.is_driven_by_keys || !self.actions.is_empty();
        if is_list {
            let segment = |(command, text): &(&'static str, String)| bar(rank::MODE, text).runs(command);
            all.extend(self.actions.iter().map(segment));
        } else {
            all.push(bar(rank::FORMAT, &self.encoding.to_uppercase()).runs("set-encoding"));
            all.push(Segment::plain(rank::FORMAT, self.line_ending).after(":").runs("set-line-terminator"));
            all.push(bar(rank::MODE, self.language).runs("set-highlight-mode"));
        }
        all.extend(self.branch.as_ref().map(|branch| bar(rank::CONTEXT, branch).runs("toggle-git-sidebar")));
        if !is_list {
            all.extend(self.is_overwrite.then(|| bar(rank::MODE, "Ovwrt").runs("toggle-overwrite-mode")));
            all.extend(self.wrap.map(|wrap| {
                let is_word = wrap == WRAPS_WORDS;
                bar(rank::FORMAT, wrap).runs(if is_word {
                    "visual-line-mode"
                } else {
                    "toggle-truncate-lines"
                })
            }));
            all.extend(self.input_method.as_ref().map(|m| bar(rank::CONTEXT, m).runs("toggle-input-method")));
        }
        let column = self.column.map_or("??".into(), |c| c.to_string());
        all.push(bar(rank::PLACE, &format!("L:{} C:{column}", self.line)).runs("goto-line"));
        all.extend(self.selected.map(|s| Segment::plain(rank::SELECTION, s.to_string())));
        all.extend(self.clock.as_ref().map(|clock| bar(rank::CLOCK, clock)));
        all
    }
}

impl std::fmt::Display for Selected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let lines = (self.lines > 1 || self.chars.is_none()).then(|| counted(self.lines, "line"));
        let shown = lines.into_iter().chain(self.chars.map(|n| counted(n, "char")));
        write!(f, "({})", shown.collect::<Vec<_>>().join(", "))
    }
}

impl Editor {
    fn actions_of(&self, buffer: &Buffer) -> Vec<(&'static str, String)> {
        let Some(layer) = buffer.layer else { return Vec::new() };
        let keymap = self.keyboard.keymaps.layer(layer);
        let shown = |(command, label): &(&'static str, &str)| {
            let key = keymap.keys_of(command).into_iter().next().unwrap_or_default();
            (*command, format!("{key} {label}"))
        };
        buffer.actions.iter().map(shown).collect()
    }

    /// 日本語入力の状態として出す文字。
    fn input_mode(&self) -> Option<String> {
        let state = self.notes.input_method.clone();
        match self.settings().ime_indicator {
            ImeIndicator::Auto => state,
            ImeIndicator::On => state.or_else(|| Some(LATIN.into())),
            ImeIndicator::Off => None,
        }
    }

    /// 位置は描いているもの (`view` と `rows`) の、ほかはペインのバッファのことを出す。
    pub(super) fn mode_line(
        &self,
        window: WindowId,
        buffer: &Buffer,
        view: &View,
        rows: &Rows<'_>,
    ) -> ModeLine {
        if buffer.kind == BufferKind::Panel {
            return ModeLine {
                is_panel: true,
                pinned: self.panel_pin(window),
                choices: self.agent_choices(view.buffer),
                actions: self.actions_of(buffer),
                name: self.agent_title(view.buffer).unwrap_or_else(|| buffer.name.clone()),
                ..ModeLine::default()
            };
        }
        let is_active = window == self.windows.target();
        let text = rows.text;
        let at = text.line_col(view.cursor);
        let column = (at.col <= COLUMN_SCAN_BYTES).then(|| {
            let line = text.slice(view.cursor - at.col..view.cursor);
            text::display_width(&line, self.settings().tab_width) + 1
        });
        let selected = view.region(text).filter(|r| is_active && !r.is_empty() && !view.is_rectangle());
        let selected = selected.map(|r| Selected {
            lines: text.line_of(r.end) - text.line_of(r.start) + 1,
            chars: (r.len() <= SELECTION_COUNT_BYTES)
                .then(|| text.chunks(r).map(|chunk| chunk.chars().count()).sum()),
        });
        ModeLine {
            is_panel: false,
            pinned: None,
            choices: Vec::new(),
            is_driven_by_keys: buffer.is_driven_by_keys(),
            actions: self.actions_of(buffer),
            wrap: rows
                .screen
                .wrap
                .filter(|_| buffer.form().is_none())
                .map(|wrap| if wrap == Wrap::Word { WRAPS_WORDS } else { "Wrap" }),
            name: buffer.name.clone(),
            dir: buffer
                .dir()
                .map(|dir| paths::dir_label(Path::new(&paths::abbreviate(dir, &self.env))))
                .unwrap_or_default(),
            is_modified: buffer.is_modified(),
            is_read_only: buffer.read_only,
            outside: buffer.outside,
            line: at.line + 1,
            column,
            selected,
            comparison: self.diff_label(window),
            notice: is_active.then(|| self.agent_notice()).flatten(),
            branch: self.branch_of(buffer),
            encoding: buffer.encoding.clone(),
            line_ending: buffer.line_ending.label(),
            language: self.preview_label(view.buffer).unwrap_or(buffer.language.name),
            is_overwrite: self.keyboard.overwrite,
            is_recording: is_active && self.keyboard.macros.is_recording(),
            input_method: self.input_mode().filter(|_| is_active),
            clock: self.clock.shown.clone().filter(|_| is_active),
        }
    }

    /// ウィンドウの題。サイドバーを選んでいても、本文のファイルを出す。
    pub fn title(&self) -> String {
        let buffer = &self.buffers[self.windows.target_view().buffer];
        let mark = if buffer.is_modified() { "● " } else { "" };
        let dir = buffer.dir().map(|dir| format!(" - {}", paths::abbreviate(dir, &self.env)));
        format!("{mark}{}{}", buffer.name, dir.unwrap_or_default())
    }
}
