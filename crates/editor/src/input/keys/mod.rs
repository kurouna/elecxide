//! キーの表記。`C-x`、`M-<`、`C-S-Tab` のような Emacs 風の書き方を読み書きする。

pub(crate) mod argument;
pub(crate) mod keymap;
pub(crate) mod macros;

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    Char(char),
    Enter,
    Tab,
    Escape,
    Backspace,
    Delete,
    Insert,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    /// 日本語のキーボードの「変換」。
    Convert,
    /// 日本語のキーボードの「半角/全角」。
    ZenkakuHankaku,
    F(u8),
}

/// 名前のあるキー。最初の列を表示に使い、残りは別名として読む。
const NAMES: &[(Key, &[&str])] = &[
    (Key::Char(' '), &["Space", "SPC"]),
    (Key::Enter, &["Enter", "RET", "Return"]),
    (Key::Tab, &["Tab", "TAB"]),
    (Key::Escape, &["Escape", "ESC"]),
    (Key::Backspace, &["Backspace", "DEL"]),
    (Key::Delete, &["Delete"]),
    (Key::Insert, &["Insert"]),
    (Key::Left, &["ArrowLeft", "Left"]),
    (Key::Right, &["ArrowRight", "Right"]),
    (Key::Up, &["ArrowUp", "Up"]),
    (Key::Down, &["ArrowDown", "Down"]),
    (Key::Home, &["Home"]),
    (Key::End, &["End"]),
    (Key::PageUp, &["PageUp"]),
    (Key::PageDown, &["PageDown"]),
    (Key::Convert, &["Convert"]),
    (Key::ZenkakuHankaku, &["ZenkakuHankaku"]),
];

/// 修飾キーとキー。文字のキーの Shift は文字そのもの (`A`、`%`) に含め、`shift` には残さない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Chord {
    pub key: Key,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// macOS の Command、Windows / Linux の Super。
    pub command: bool,
}

impl Chord {
    pub const fn plain(key: Key) -> Self {
        Self { key, ctrl: false, alt: false, shift: false, command: false }
    }

    /// 修飾なしで打てば文字が入るキー。
    pub fn printable(self) -> Option<char> {
        match self.key {
            Key::Char(c) if !self.ctrl && !self.alt && !self.command => Some(c),
            _ => None,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        let mut chord = Self::plain(Key::Enter);
        let mut rest = s;
        while let Some((modifier, tail)) =
            rest.trim_start_matches('\\').split_once('-').filter(|(_, t)| !t.is_empty())
        {
            match modifier {
                "C" => chord.ctrl = true,
                "M" => chord.alt = true,
                "S" => chord.shift = true,
                "s" => chord.command = true,
                _ => break,
            }
            rest = tail;
        }
        let mut chars = rest.chars();
        chord.key = match (chars.next()?, chars.as_str()) {
            (c, "") if chord.shift => {
                // Shift を押した記号はキーボードの配列で変わるので、`S-1` のような書き方は受けない
                chord.shift = false;
                Key::Char(c.is_ascii_alphabetic().then(|| c.to_ascii_uppercase())?)
            }
            (c, "") => Key::Char(c),
            ('F', n) if n.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)) => Key::F(n.parse().ok()?),
            _ => NAMES.iter().find(|(_, names)| names.contains(&rest))?.0,
        };
        Some(chord)
    }

    /// 空白で区切ったキー列。
    pub fn parse_sequence(s: &str) -> Option<Vec<Self>> {
        let chords: Option<Vec<_>> = s.split_whitespace().map(Self::parse).collect();
        chords.filter(|c| !c.is_empty())
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, prefix) in [(self.command, "s-"), (self.ctrl, "C-"), (self.alt, "M-"), (self.shift, "S-")] {
            if on {
                f.write_str(prefix)?;
            }
        }
        if let Some((_, names)) = NAMES.iter().find(|(key, _)| *key == self.key) {
            return f.write_str(names[0]);
        }
        match self.key {
            Key::Char(c) => write!(f, "{c}"),
            Key::F(n) => write!(f, "F{n}"),
            other => write!(f, "{other:?}"),
        }
    }
}

pub fn describe(sequence: &[Chord]) -> String {
    sequence.iter().map(Chord::to_string).collect::<Vec<_>>().join(" ")
}
