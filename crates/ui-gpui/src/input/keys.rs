//! gpui の打鍵を `Chord` に直す。

use constants::keys::{JAPANESE_LAYOUT, KeyNames};
use editor::{Chord, Key};
use gpui::Keystroke;

/// キーとしての打鍵。Caps Lock は見ず、文字の大小は Shift だけで決める。`p` と `P` に別の操作があるとき、
/// Caps Lock だけで、尋ねない方が動いてしまう。本文に入れる文字は `text_of`。
///
/// `names` は OS の `platform::KEYS`、`layout` はキー配列の名前。
pub fn chord(stroke: &Keystroke, names: &KeyNames, layout: &str) -> Option<Chord> {
    let m = &stroke.modifiers;
    let has_command_modifier = m.control || m.alt || m.platform;
    // 後の文字と合わさるキーなど。名前が文字でも、その文字は打たれていない
    let is_silent = !has_command_modifier && stroke.key_char.as_deref().is_none_or(str::is_empty);
    let mut shift = m.shift;
    let key = match stroke.key.as_str() {
        "space" => Key::Char(' '),
        "enter" => Key::Enter,
        "tab" => Key::Tab,
        "escape" => Key::Escape,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "insert" => Key::Insert,
        "left" => Key::Left,
        "right" => Key::Right,
        "up" => Key::Up,
        "down" => Key::Down,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        name if names.convert.contains(&name) => Key::Convert,
        name if names.width.contains(&name) => Key::ZenkakuHankaku,
        name if is_silent && names.width_if_silent.contains(&name) && layout.starts_with(JAPANESE_LAYOUT) => {
            Key::ZenkakuHankaku
        }
        name => {
            let typed = typed(stroke).filter(|_| !has_command_modifier);
            // テンキーの記号 (`decimal`) のように、名前が文字でないものもある
            match single(name).or(typed) {
                Some(_) if is_silent => return None,
                Some(c) => {
                    // 文字のキーの Shift は、文字そのものに含める
                    Key::Char(cased(typed.unwrap_or(c), std::mem::take(&mut shift)))
                }
                None => Key::F(name.strip_prefix('f')?.parse().ok()?),
            }
        }
    };
    Some(Chord { key, ctrl: m.control, alt: m.alt, shift, command: m.platform })
}

/// 使われなかったキーの続きに渡す文字。本文に入るなら、Caps Lock も効いた、打ったままの文字。キーとして読むなら、キーの文字。
pub fn text_of(stroke: &Keystroke, chord: Chord, is_text: bool) -> Option<char> {
    let key = chord.printable()?;
    Some(typed(stroke).filter(|_| is_text).unwrap_or(key))
}

fn typed(stroke: &Keystroke) -> Option<char> {
    stroke.key_char.as_deref().and_then(single)
}

fn single(s: &str) -> Option<char> {
    let mut chars = s.chars();
    chars.next().filter(|c| chars.as_str().is_empty() && !c.is_control())
}

/// 大小をそろえる。1 文字で書けなければ、そのまま。
fn cased(c: char, is_upper: bool) -> char {
    single(&if is_upper { c.to_uppercase().to_string() } else { c.to_lowercase().to_string() }).unwrap_or(c)
}
