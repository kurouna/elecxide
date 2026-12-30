//! HTTP/1.1 のうち、この PC の中のサーバーと話すのに要る分だけ。1 つの接続で、1 度だけ尋ねる。
//!
//! バイトを受け取って読むだけで、つなぐのは外の役目。

use constants::translate::{ANSWER_BYTES, HEAD_BYTES};

use crate::Origin;

/// 尋ねること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub path: &'static str,
    /// あれば `POST` で送る JSON。
    pub body: Option<String>,
}

impl Request {
    pub fn to_bytes(&self, origin: &Origin, key: Option<&str>) -> Vec<u8> {
        let method = if self.body.is_some() { "POST" } else { "GET" };
        let mut head =
            format!("{method} {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n", self.path, origin.host);
        if let Some(key) = key {
            head += &format!("Authorization: Bearer {key}\r\n");
        }
        if let Some(body) = &self.body {
            head += &format!("Content-Type: application/json\r\nContent-Length: {}\r\n", body.len());
        }
        let mut bytes = (head + "\r\n").into_bytes();
        bytes.extend(self.body.iter().flat_map(|body| body.bytes()));
        bytes
    }
}

/// HTTP として読めないか、大きすぎる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Broken;

/// 本文の、残りの読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Body {
    /// 残りのバイト数。
    Sized(usize),
    /// 大きさの行を待っている。
    ChunkSize,
    Chunk(usize),
    /// 大きさ分の後の改行。
    ChunkEnd,
    /// 最後の塊の後の、空行まで。
    Trailer,
    /// 相手が閉じるまで。
    Open,
    Done,
}

/// 届いた順に読む。どこで切れて届いてもよい。
#[derive(Debug, Default)]
pub struct Response {
    status: Option<u16>,
    body: Option<Body>,
    /// まだ揃っていない頭か行。
    held: Vec<u8>,
    taken: usize,
}

impl Response {
    /// 頭を読み終えていれば、その番号。
    pub fn status(&self) -> Option<u16> {
        self.status
    }

    /// 本文を最後まで読んだ。
    pub fn is_done(&self) -> bool {
        self.body == Some(Body::Done)
    }

    /// 本文の、新しく読めた分を返す。
    pub fn take(&mut self, bytes: &[u8]) -> Result<Vec<u8>, Broken> {
        self.taken += bytes.len();
        if self.taken > ANSWER_BYTES {
            return Err(Broken);
        }
        let (mut out, mut rest) = (Vec::new(), bytes);
        while !rest.is_empty() && !self.is_done() {
            let Some(body) = self.body else {
                if let Some(head) = self.line_until(&mut rest, b"\r\n\r\n")? {
                    self.read_head(&head)?;
                }
                continue;
            };
            self.body = Some(match body {
                Body::Sized(left) | Body::Chunk(left) => {
                    let (now, after) = rest.split_at(left.min(rest.len()));
                    out.extend(now);
                    rest = after;
                    match (body, left - now.len()) {
                        (Body::Sized(_), 0) => Body::Done,
                        (Body::Sized(_), left) => Body::Sized(left),
                        (_, 0) => Body::ChunkEnd,
                        (_, left) => Body::Chunk(left),
                    }
                }
                Body::Open => {
                    out.extend(std::mem::take(&mut rest));
                    Body::Open
                }
                Body::ChunkSize | Body::ChunkEnd | Body::Trailer => {
                    let Some(line) = self.line_until(&mut rest, b"\r\n")? else { continue };
                    match body {
                        Body::ChunkSize => match chunk_size(&line)? {
                            0 => Body::Trailer,
                            size => Body::Chunk(size),
                        },
                        Body::ChunkEnd if line.is_empty() => Body::ChunkSize,
                        Body::ChunkEnd => return Err(Broken),
                        _ if line.is_empty() => Body::Done,
                        _ => Body::Trailer,
                    }
                }
                Body::Done => Body::Done,
            });
        }
        Ok(out)
    }

    /// 相手が閉じた。途中で切れていれば `Err`。
    pub fn close(&mut self) -> Result<(), Broken> {
        if self.body == Some(Body::Open) {
            self.body = Some(Body::Done);
        }
        if self.is_done() { Ok(()) } else { Err(Broken) }
    }

    /// `end` までを返す。まだ揃わなければ、持っておく。
    fn line_until(&mut self, rest: &mut &[u8], end: &[u8]) -> Result<Option<Vec<u8>>, Broken> {
        // 前の分から続く `end` も見つける
        let from = self.held.len().saturating_sub(end.len() - 1);
        let before = self.held.len();
        self.held.extend(*rest);
        let found = self.held[from..].windows(end.len()).position(|w| w == end).map(|at| from + at);
        if found.unwrap_or(self.held.len()) > HEAD_BYTES {
            return Err(Broken);
        }
        let Some(at) = found else {
            *rest = &[];
            return Ok(None);
        };
        *rest = &rest[at + end.len() - before..];
        let mut line = std::mem::take(&mut self.held);
        line.truncate(at);
        Ok(Some(line))
    }

    fn read_head(&mut self, head: &[u8]) -> Result<(), Broken> {
        let head = String::from_utf8_lossy(head);
        let mut lines = head.split("\r\n");
        let mut first = lines.next().unwrap_or_default().splitn(3, ' ');
        first.next().filter(|version| version.starts_with("HTTP/1.")).ok_or(Broken)?;
        let status = first.next().filter(|s| s.len() == 3).and_then(|s| s.parse().ok()).ok_or(Broken)?;
        if (100..200).contains(&status) {
            // 途中の知らせ。本物の頭は、この後に来る
            return Ok(());
        }
        let (mut size, mut is_chunked) = (None, false);
        for line in lines {
            let (name, value) = line.split_once(':').ok_or(Broken)?;
            let value = value.trim();
            if name.eq_ignore_ascii_case("content-length") {
                let digits = Some(value).filter(|v| v.bytes().all(|b| b.is_ascii_digit()));
                let given = digits.and_then(|v| v.parse::<usize>().ok()).ok_or(Broken)?;
                // 2 つが食い違えば、どこで終わるかが分からない
                if size.replace(given).is_some_and(|before| before != given) {
                    return Err(Broken);
                }
            } else if name.eq_ignore_ascii_case("transfer-encoding") {
                if !value.eq_ignore_ascii_case("chunked") {
                    return Err(Broken);
                }
                is_chunked = true;
            }
        }
        self.status = Some(status);
        self.body = Some(match size {
            _ if status == 204 || status == 304 => Body::Done,
            _ if is_chunked => Body::ChunkSize,
            Some(0) => Body::Done,
            Some(size) => Body::Sized(size),
            None => Body::Open,
        });
        Ok(())
    }
}

/// 塊の大きさ。`;` の後ろは使わない。
fn chunk_size(line: &[u8]) -> Result<usize, Broken> {
    let line = std::str::from_utf8(line).map_err(|_| Broken)?;
    let digits = line.split(';').next().unwrap_or_default().trim();
    let is_hex = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_hexdigit());
    let size = usize::from_str_radix(digits, 16).ok().filter(|size| is_hex && *size <= ANSWER_BYTES);
    size.ok_or(Broken)
}
