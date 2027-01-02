//! 編集機能のすべて。外の世界 (ファイル、時計、画面、OS) には触らない。
//!
//! 入口は [`Editor`]。`handle` で入力を渡し、`take_effects` で頼みごとを受け取り、`frame` で表示する内容を得る。

mod command;
mod commands;
mod display;
mod editor;
mod environment;
mod event;
mod extension;
mod input;
mod model;
mod outside;
mod search;
mod window;

pub use command::{ArgSpec, CommandResult, CommandSpec, Prefix, Source, Traits};
pub use commands::{Catalog, LAYERS, QUIT_KEY, linked_file};
pub use display::arrange::{Arrangement, Cell};
pub use display::fold::{CUT, fit, fit_question};
pub use display::form::{Stroke, StrokeKind};
pub use display::frame::{
    Bottom, CodeFrame, Cursor, Frame, Label, NOTICE_GAP, PictureFrame, Popup, Row, RowItem, Tab, TabBar,
    WindowFrame, notice_room, tail_room,
};
pub use display::mode_line::{Choice, Icon, ModeLine, Notice, Segment, Selected, Tone, drop_segments};
pub use display::place::Block;
pub use editor::Editor;
pub use environment::Environment;
pub use event::{
    Action, DirEntry, Effect, FileDialog, FileList, FileMatches, FileState, FolderComparison, GrepQuery,
    Handled, HostEvent, Input, Likeness, LoadedFile, Manuscript, MatchedLine, OpenError, Order, Outcome,
    Page, Pick, Preedit, Project, Renamed, Reply, Request, RunRequest, SaveError, SaveGuard, SaveRequest,
    SavedFile, SearchEnd, SearchSummary, Sizes, Store, Symbol, Task,
};
pub use extension::Edits;
pub use input::keys::keymap::{Keymap, Keymaps, Lookup};
pub use input::keys::{Chord, Key, describe};
pub use input::prompt::completion::{
    common_prefix, filter as filter_candidates, resolve as resolve_candidate,
};
pub use input::prompt::jump::{Jump, jump};
pub use model::buffer::{Buffer, BufferId, BufferKind, FileStamp, Outside, SavePoint};
pub use model::doc::{Doc, Point};
pub use model::file_kind::FileKind;
pub use model::kill_ring::{Kill, KillRing, KillSide};
pub use model::language::Language;
pub use model::layer::Layer;
pub use model::listing::{OPEN_MARK, Role};
pub use model::marks::blocks::{BlockRow, Side};
pub use model::revision::{Basis, Revision};
pub use model::undo::EditKind;
pub use model::view::{Shape, View};
pub use outside::host::{Cells, Host, Measure, TextMeasure, Typeface};
pub use window::layout::{Axis, Content, Layout, Rect, Weight, WindowId};
pub use window::windows::{Border, BorderId, Edge, Windows};

pub use document::{Drawings, Format, Ink, Picture, PictureFormat, PictureSource, Sheet};
pub use environment::paths::{is_network, is_same_ignoring_case, join};
pub use settings::CursorShape;
pub use text::{char_width, grapheme_end, grapheme_start};
pub use transform::DateTime;
