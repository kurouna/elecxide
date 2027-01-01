//! 外の世界との受け渡し。ここから先の仕事は `Effect` で頼み、答えは `HostEvent` で受け取る。

pub(crate) mod auto_save;
pub(crate) mod changes;
pub(crate) mod clock;
pub(crate) mod files;
pub(crate) mod host;
pub(crate) mod incoming;
pub(crate) mod jobs;
pub(crate) mod lookup;
pub(crate) mod memory;
pub(crate) mod projects;
pub(crate) mod registers;
pub(crate) mod session;
