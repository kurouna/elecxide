//! protobuf の、項目の並びとしての読み書き。整数も、読まずにバイト列のまま持つ。

use std::fmt;

/// 辞書のファイルの形が、読めるものではない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Broken(&'static str);

impl fmt::Display for Broken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "The user dictionary cannot be read ({})", self.0)
    }
}

impl std::error::Error for Broken {}

/// 項目の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Value {
    /// varint のバイト列。
    Number(Vec<u8>),
    /// 文字列か、入れ子のメッセージ。
    Bytes(Vec<u8>),
    Fixed64([u8; 8]),
    Fixed32([u8; 4]),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Field {
    pub number: u64,
    pub value: Value,
}

impl Field {
    pub fn text(number: u64, text: &str) -> Self {
        Self { number, value: Value::Bytes(text.as_bytes().to_owned()) }
    }

    pub fn number(number: u64, value: u64) -> Self {
        let mut bytes = Vec::new();
        push_varint(&mut bytes, value);
        Self { number, value: Value::Number(bytes) }
    }

    pub fn message(number: u64, fields: &[Self]) -> Self {
        Self { number, value: Value::Bytes(encode(fields)) }
    }

    /// `number` 番の、入れ子のメッセージか文字列の中身。
    pub fn bytes(&self, number: u64) -> Option<&[u8]> {
        match &self.value {
            Value::Bytes(bytes) if self.number == number => Some(bytes),
            _ => None,
        }
    }
}

/// `number` 番の文字列。無ければ空。
pub(crate) fn text_of(fields: &[Field], number: u64) -> String {
    let found = fields.iter().find_map(|f| f.bytes(number));
    String::from_utf8_lossy(found.unwrap_or_default()).into_owned()
}

/// `number` 番の整数。
pub(crate) fn number_of(fields: &[Field], number: u64) -> Option<u64> {
    fields.iter().find_map(|f| match &f.value {
        Value::Number(bytes) if f.number == number => varint(&mut bytes.as_slice()).ok(),
        _ => None,
    })
}

fn take<'a>(bytes: &mut &'a [u8], len: usize) -> Result<&'a [u8], Broken> {
    let (taken, rest) = bytes.split_at_checked(len).ok_or(Broken("it ends too early"))?;
    *bytes = rest;
    Ok(taken)
}

fn varint(bytes: &mut &[u8]) -> Result<u64, Broken> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let [byte] = take(bytes, 1)? else { break };
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(Broken("a number is too long"))
}

fn push_varint(bytes: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        bytes.push(value as u8 | 0x80);
        value >>= 7;
    }
    bytes.push(value as u8);
}

pub(crate) fn decode(mut bytes: &[u8]) -> Result<Vec<Field>, Broken> {
    let mut fields = Vec::new();
    while !bytes.is_empty() {
        let tag = varint(&mut bytes)?;
        let value = match tag & 7 {
            0 => {
                let start = bytes;
                varint(&mut bytes)?;
                Value::Number(start[..start.len() - bytes.len()].to_owned())
            }
            1 => Value::Fixed64(take(&mut bytes, 8)?.try_into().map_err(|_| Broken("a number is cut"))?),
            2 => {
                let len = usize::try_from(varint(&mut bytes)?).map_err(|_| Broken("a field is too long"))?;
                Value::Bytes(take(&mut bytes, len)?.to_owned())
            }
            5 => Value::Fixed32(take(&mut bytes, 4)?.try_into().map_err(|_| Broken("a number is cut"))?),
            _ => return Err(Broken("it has a field of an unknown kind")),
        };
        match tag >> 3 {
            0 => return Err(Broken("it has a field without a number")),
            number => fields.push(Field { number, value }),
        }
    }
    Ok(fields)
}

pub(crate) fn encode(fields: &[Field]) -> Vec<u8> {
    let mut out = Vec::new();
    for Field { number, value } in fields {
        let (kind, bytes): (u64, &[u8]) = match value {
            Value::Number(bytes) => (0, bytes),
            Value::Fixed64(bytes) => (1, bytes),
            Value::Bytes(bytes) => (2, bytes),
            Value::Fixed32(bytes) => (5, bytes),
        };
        push_varint(&mut out, number << 3 | kind);
        if kind == 2 {
            push_varint(&mut out, bytes.len() as u64);
        }
        out.extend_from_slice(bytes);
    }
    out
}
