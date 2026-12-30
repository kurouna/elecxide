//! 書記素クラスタの境界。カーソルは、結合文字や絵文字の並びの途中に止まらない。

use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete};

use crate::Text;

impl Text {
    /// `at` より後ろの最初の境界。末尾なら `None`。
    pub fn next_grapheme(&self, at: usize) -> Option<usize> {
        let at = self.floor(at);
        self.step(at, |cursor, chunk, start| cursor.next_boundary(chunk, start), at)
    }

    /// `at` より前の最後の境界。先頭なら `None`。
    pub fn prev_grapheme(&self, at: usize) -> Option<usize> {
        let at = self.floor(at);
        self.step(at, |cursor, chunk, start| cursor.prev_boundary(chunk, start), at.saturating_sub(1))
    }

    fn step(
        &self,
        at: usize,
        advance: impl Fn(&mut GraphemeCursor, &str, usize) -> Result<Option<usize>, GraphemeIncomplete>,
        first: usize,
    ) -> Option<usize> {
        let mut cursor = GraphemeCursor::new(at, self.len(), true);
        let (mut chunk, mut start) = self.chunk_at(first)?;
        loop {
            match advance(&mut cursor, chunk, start) {
                Ok(found) => return found,
                Err(GraphemeIncomplete::NextChunk) => (chunk, start) = self.chunk_at(start + chunk.len())?,
                Err(GraphemeIncomplete::PrevChunk) => {
                    (chunk, start) = self.chunk_at(start.checked_sub(1)?)?
                }
                Err(GraphemeIncomplete::PreContext(end)) => {
                    let (context, context_start) = self.chunk_at(end.checked_sub(1)?)?;
                    cursor.provide_context(&context[..end - context_start], context_start);
                }
                Err(GraphemeIncomplete::InvalidOffset) => return None,
            }
        }
    }
}
