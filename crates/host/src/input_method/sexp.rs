//! helper の返事の読み方。返事は S 式で、いくつかが続いて流れてくる。

/// helper の返事に使われる S 式。
#[derive(Debug, PartialEq, Eq)]
pub enum Sexp {
    Atom(String),
    List(Vec<Sexp>),
}

impl Sexp {
    /// 壊れていれば `None`。
    pub fn parse(s: &str) -> Option<Self> {
        let mut stack: Vec<Vec<Self>> = Vec::new();
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            let done = match c {
                '(' => {
                    stack.push(Vec::new());
                    continue;
                }
                ')' => Self::List(stack.pop()?),
                '"' => {
                    let mut atom = String::new();
                    loop {
                        match chars.next()? {
                            '"' => break,
                            '\\' => atom.push(match chars.next()? {
                                'n' => '\n',
                                't' => '\t',
                                other => other,
                            }),
                            other => atom.push(other),
                        }
                    }
                    Self::Atom(atom)
                }
                c if c.is_whitespace() => continue,
                c => {
                    let mut atom = String::from(c);
                    while let Some(c) = chars.next_if(|c| !c.is_whitespace() && !matches!(c, '(' | ')' | '"'))
                    {
                        atom.push(c);
                    }
                    Self::Atom(atom)
                }
            };
            match stack.last_mut() {
                Some(list) => list.push(done),
                None => return Some(done),
            }
        }
        None
    }

    pub fn atom(&self) -> &str {
        if let Self::Atom(s) = self { s } else { "" }
    }

    /// 並んでいるアトム。
    pub fn atoms(&self) -> Vec<String> {
        self.items().iter().map(|item| item.atom().to_owned()).collect()
    }

    fn items(&self) -> &[Self] {
        if let Self::List(items) = self { items } else { &[] }
    }

    /// `(key (…) (…))` の key より後。
    pub fn list(&self, key: &str) -> &[Self] {
        let found = self.items().iter().find_map(|item| match item.items() {
            [k, rest @ ..] if k.atom() == key => Some(rest),
            _ => None,
        });
        found.unwrap_or(&[])
    }

    /// `(key . value)` の value。
    pub fn get(&self, key: &str) -> Option<&Self> {
        match self.list(key) {
            [dot, value] if dot.atom() == "." => Some(value),
            _ => None,
        }
    }

    pub fn text(&self, key: &str) -> &str {
        self.get(key).map_or("", Self::atom)
    }

    pub fn number(&self, key: &str) -> Option<usize> {
        self.text(key).parse().ok()
    }
}

/// 流れてくる文字から、1 つの S 式の終わりを見つける。
#[derive(Debug, Default)]
pub struct Framer {
    depth: usize,
    in_string: bool,
    escaped: bool,
}

impl Framer {
    /// `byte` で 1 つ分が終わったか。
    pub fn ends_with(&mut self, byte: u8) -> bool {
        match (self.in_string, byte) {
            (true, _) if self.escaped => self.escaped = false,
            (true, b'\\') => self.escaped = true,
            (_, b'"') => self.in_string = !self.in_string,
            (false, b'(') => self.depth += 1,
            (false, b')') => {
                self.depth = self.depth.saturating_sub(1);
                return self.depth == 0;
            }
            _ => {}
        }
        false
    }
}
