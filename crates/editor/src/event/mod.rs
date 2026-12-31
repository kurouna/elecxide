//! `Editor` に入るものと、`Editor` から出るもの。

mod effect;
mod found;
mod input;
mod reply;
mod task;

pub use effect::{Effect, FileDialog, Order, Outcome, Request, RunRequest, SaveGuard, SaveRequest, Store};
pub use found::{
    DirEntry, FileList, FileMatches, FileState, FolderComparison, Likeness, LoadedFile, MatchedLine,
    OpenError, Project, Renamed, SaveError, SavedFile, SearchEnd, SearchSummary, Symbol,
};
pub use input::{Action, Handled, HostEvent, Input, Pick, Preedit, Sizes};
pub use reply::Reply;
pub use task::{GrepQuery, Manuscript, Page, Task};
