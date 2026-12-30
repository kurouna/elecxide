//! 届いたバイトを、行として読む。文字の途中で切れて届いても、行が揃うまで待つので、欠けない。

use std::ops::ControlFlow;

use super::decoder::Decoder;

/// 行が長すぎた。
#[derive(Debug, PartialEq, Eq)]
pub struct TooLong;

/// 揃った行を 1 つずつ渡す。
pub struct Lines {
    /// まだ終わりの届いていない行。
    begun: Vec<u8>,
    limit: usize,
}

impl Lines {
    /// 1 行は `limit` バイトまで。
    pub fn new(limit: usize) -> Self {
        Self { begun: Vec::new(), limit }
    }

    /// `line` が `Break` を返したら、残りは読まない。
    pub fn take(
        &mut self,
        bytes: &[u8],
        mut line: impl FnMut(&str) -> ControlFlow<()>,
    ) -> Result<(), TooLong> {
        for part in bytes.split_inclusive(|b| *b == b'\n') {
            let ended = part.strip_suffix(b"\n");
            if self.begun.len() + ended.unwrap_or(part).len() > self.limit {
                return Err(TooLong);
            }
            self.begun.extend(ended.unwrap_or(part));
            // 手放すので、長い行が 1 つ来ても、その後まで場所を取らない
            if ended.is_some()
                && let whole = std::mem::take(&mut self.begun)
                && line(String::from_utf8_lossy(&whole).trim_end_matches('\r')).is_break()
            {
                break;
            }
        }
        Ok(())
    }
}

/// 終わりの方だけを覚えておく。
pub struct Latest {
    kept: Vec<u8>,
    limit: usize,
    is_cut: bool,
}

impl Latest {
    pub fn new(limit: usize) -> Self {
        Self { kept: Vec::new(), limit, is_cut: false }
    }

    pub fn take(&mut self, bytes: &[u8]) {
        self.kept.extend(bytes);
        let extra = self.kept.len().saturating_sub(self.limit);
        self.is_cut |= extra > 0;
        self.kept.drain(..extra);
    }

    /// `legacy` は、UTF-8 でない行の文字コードの名前。頭の切れた行は、ほかに行があれば見せない。
    pub fn text(&self, legacy: &str) -> String {
        let kept = &self.kept[..];
        let is_inside = |b: &u8| b & 0xC0 == 0x80;
        let start = match kept.iter().position(|b| *b == b'\n') {
            _ if !self.is_cut => 0,
            Some(end) if !kept[end..].trim_ascii().is_empty() => end + 1,
            _ => kept.iter().position(|b| !is_inside(b)).unwrap_or(kept.len()),
        };
        let mut decoder = Decoder::new(legacy);
        let text = decoder.take(&kept[start..]) + &decoder.finish();
        text.trim().to_owned()
    }
}
