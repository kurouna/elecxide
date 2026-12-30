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
mod files;
mod host;
mod input;
mod jobs;
mod memory;
mod model;
mod paths;
mod search;
mod window;

pub use command::{ArgSpec, CommandResult, CommandSpec, Prefix, Source, Traits};
pub use commands::{Catalog, LAYERS, QUIT_KEY};
pub use display::blocks::{BlockRow, Side};
pub use display::frame::{
    Bottom, Cursor, Frame, Label, ModeLine, Popup, Row, Segment, Tab, TabBar, WindowFrame,
};
pub use editor::{Block, Editor};
pub use environment::Environment;
pub use event::{
    Action, DirEntry, Effect, FileList, FileMatches, GrepQuery, Handled, HostEvent, Input, LoadedFile,
    MatchedLine, OpenError, Outcome, Preedit, Renamed, Reply, Request, SaveError, SaveGuard, SaveRequest,
    SavedFile, SearchEnd, SearchSummary, Store, Task,
};
pub use extension::{Edits, Invocation};
pub use host::{Cells, Host, TextMeasure};
pub use input::completion::{common_prefix, filter as filter_candidates, resolve as resolve_candidate};
pub use input::key::{Chord, Key, describe};
pub use input::keymap::{Keymap, Keymaps, Layer, Lookup};
pub use model::buffer::{Buffer, BufferId, BufferKind, FileStamp, SavePoint};
pub use model::doc::{Doc, Point};
pub use model::kill_ring::{Kill, KillRing, KillSide};
pub use model::language::Language;
pub use model::undo::EditKind;
pub use model::view::{Shape, View};
pub use window::layout::{Axis, Content, Layout, Rect, WindowId};
pub use window::windows::{Border, BorderId, Edge, Windows};

pub use text::char_width;
pub use transform::DateTime;
