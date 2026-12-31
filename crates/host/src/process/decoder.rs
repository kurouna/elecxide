//! プログラムの出力を文字にする。
//!
//! 今のプログラムは UTF-8 で書き、古いものは OS の文字コードで書く。1 つのシェルの出力に両方が混じるので、行ごとに決める。
//! UTF-8 は決まりが厳しく、ほかの文字コードの文がたまたま UTF-8 として読めることは、ほとんど無い。

use encoding_rs::{Encoding, UTF_8};

/// 1 つの流れの復号。文字の途中で切れて届いても、続きを待って 1 文字にする。
pub struct Decoder {
    legacy: &'static Encoding,
    /// 文字の途中で切れた残り。
    rest: Vec<u8>,
}

impl Decoder {
    /// `legacy` は、UTF-8 でない行の文字コードの名前。
    pub fn new(legacy: &str) -> Self {
        Self { legacy: Encoding::for_label(legacy.as_bytes()).unwrap_or(UTF_8), rest: Vec::new() }
    }

    pub fn take(&mut self, bytes: &[u8]) -> String {
        let mut whole = std::mem::take(&mut self.rest);
        whole.extend(bytes);
        let mut out = String::with_capacity(whole.len());
        for line in whole.split_inclusive(|b| *b == b'\n') {
            let kept = if line.ends_with(b"\n") { line.len() } else { line.len() - self.unfinished(line) };
            self.decode(&line[..kept], &mut out);
            self.rest = line[kept..].to_vec();
        }
        out
    }

    /// 続きは、もう来ない。
    pub fn finish(&mut self) -> String {
        let mut out = String::new();
        let rest = std::mem::take(&mut self.rest);
        self.decode(&rest, &mut out);
        out
    }

    fn decode(&self, line: &[u8], out: &mut String) {
        match str::from_utf8(line) {
            Ok(line) => out.push_str(line),
            Err(_) => out.push_str(&self.legacy.decode_without_bom_handling(line).0),
        }
    }

    /// 終わりにある、文字の途中までのバイト数。
    fn unfinished(&self, line: &[u8]) -> usize {
        match str::from_utf8(line) {
            Ok(_) => 0,
            // 終わりが切れているだけの UTF-8
            Err(e) if e.error_len().is_none() => line.len() - e.valid_up_to(),
            Err(_) => {
                // 前に読めない文字があっても、終わりが文字の途中かどうかだけを見る
                let is_unfinished = |line: &[u8]| {
                    let mut decoder = self.legacy.new_decoder_without_bom_handling();
                    let room = decoder.max_utf8_buffer_length(line.len()).unwrap_or(line.len());
                    let mut out = String::with_capacity(room);
                    let _ = decoder.decode_to_string(line, &mut out, false);
                    decoder.decode_to_string(b"", &mut out, true).2
                };
                (0..line.len()).find(|cut| !is_unfinished(&line[..line.len() - cut])).unwrap_or(line.len())
            }
        }
    }
}
