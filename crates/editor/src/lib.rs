//! 編集機能のすべて。外の世界 (ファイル、時計、画面、OS) には触らない。
//!
//! 入口は [`Editor`]。`handle` で入力を渡し、`take_effects` で頼みごとを受け取り、`frame` で表示する内容を得る。

mod buffer;
mod command;
mod commands;
mod completion;
mod dispatch;
mod display;
mod doc;
mod editor;
mod event;
mod extension;
mod face;
mod files;
mod frame;
mod highlight;
mod host;
mod key;
mod keymap;
mod kill_ring;
mod language;
mod layout;
mod marker;
mod minibuffer;
mod mode;
mod mouse;
mod options;
mod paths;
mod replace;
mod search;
mod undo;
mod view;
mod windows;

pub use buffer::{Buffer, BufferId, BufferKind, FileStamp, SavePoint};
pub use command::{ArgSpec, CommandResult, CommandSpec, Prefix, Source, Traits};
pub use commands::Catalog;
pub use completion::{common_prefix, filter as filter_candidates, resolve as resolve_candidate};
pub use doc::{Doc, Point};
pub use editor::Editor;
pub use event::{
    DirEntry, Effect, Handled, HostEvent, Input, LoadedFile, OpenError, Preedit, Request, SaveError,
    SaveGuard, SaveRequest, SavedFile,
};
pub use extension::{Edits, Invocation};
pub use face::Face;
pub use frame::{Bottom, Cursor, Frame, ModeLine, Popup, Row, WindowFrame};
pub use host::{Cells, Host, TextMeasure};
pub use key::{Chord, Key, describe};
pub use keymap::{Keymap, Keymaps, Layer, Lookup};
pub use kill_ring::{KillRing, KillSide};
pub use language::Language;
pub use layout::{Axis, Content, Layout, Rect, WindowId};
pub use options::{Environment, Options};
pub use undo::EditKind;
pub use view::View;
pub use windows::Windows;

pub use text::char_width;
