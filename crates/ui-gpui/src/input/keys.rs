//! gpui の打鍵を `Chord` に直す。

use constants::keys::{JAPANESE_LAYOUT, KeyNames};
use editor::{Chord, Key};
use gpui::Keystroke;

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
            let single = |s: &str| {
                let mut chars = s.chars();
                chars.next().filter(|c| chars.as_str().is_empty() && !c.is_control())
            };
            let typed = stroke.key_char.as_deref().and_then(single).filter(|_| !has_command_modifier);
            // テンキーの記号 (`decimal`) のように、名前が文字でないものもある
            match single(name).or(typed) {
                Some(_) if is_silent => return None,
                Some(c) => {
                    // 文字のキーの Shift は、文字そのものに含める
                    let shifted = if shift { c.to_ascii_uppercase() } else { c };
                    shift = false;
                    Key::Char(typed.unwrap_or(shifted))
                }
                None => Key::F(name.strip_prefix('f')?.parse().ok()?),
            }
        }
    };
    // Shift + Space は空白を打つのと同じ
    let shift = shift && key != Key::Char(' ');
    Some(Chord { key, ctrl: m.control, alt: m.alt, shift, command: m.platform })
}
