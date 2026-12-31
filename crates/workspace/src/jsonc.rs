//! コメントと、最後の余分なコンマを許す JSON。VS Code の設定のファイルはこの形。

/// コメントと余分なコンマを空白に替えて、ふつうの JSON にする。長さは変わらないので、どの文字も同じ所にある。
pub fn blank(text: &str) -> String {
    blanked(text, true)
}

/// コメントだけを空白に替える。
pub fn uncommented(text: &str) -> String {
    blanked(text, false)
}

fn blanked(text: &str, drops_commas: bool) -> String {
    let bytes = text.as_bytes();
    let mut out = bytes.to_vec();
    let mut comma = None;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let rest = &bytes[at..];
        let end = at
            + match byte {
                b'"' => string(rest),
                b'/' if rest.starts_with(b"//") => {
                    rest.iter().position(|b| *b == b'\n').unwrap_or(rest.len())
                }
                b'/' if rest.starts_with(b"/*") => {
                    rest[2..].windows(2).position(|w| w == b"*/").map_or(rest.len(), |n| n + 4)
                }
                _ => 1,
            };
        match byte {
            b'/' if end > at + 1 => out[at..end].iter_mut().filter(|b| **b != b'\n').for_each(|b| *b = b' '),
            b',' => comma = Some(at),
            b']' | b'}' => {
                if let Some(comma) = comma.take().filter(|_| drops_commas) {
                    out[comma] = b' ';
                }
            }
            _ if byte.is_ascii_whitespace() => {}
            _ => comma = None,
        }
        at = end;
    }
    // 文字の途中では切らず、丸ごと空白に替えているので、いつも読める
    String::from_utf8(out).unwrap_or_default()
}

/// 先頭の文字列の長さ。閉じていなければ、終わりまで。
fn string(rest: &[u8]) -> usize {
    let mut at = 1;
    while let Some(byte) = rest.get(at) {
        match byte {
            b'"' => return at + 1,
            b'\\' => at += 2,
            _ => at += 1,
        }
    }
    rest.len()
}
