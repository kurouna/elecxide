//! 読める書式。

/// 元の書式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Markdown,
    /// 飾りの無い文。単語で折り返して読む。
    Text,
}
