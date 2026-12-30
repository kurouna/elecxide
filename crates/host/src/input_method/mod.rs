//! 自前の変換エンジンで日本語を打つ。どの打鍵をエンジンに渡すかと、返事を編集器の入力に直すところ。

pub(crate) mod conversion;
mod mozc;
mod sexp;

use std::io;

use constants::input_method::CANCEL_STEPS;
use editor::{Chord, Input, Key, Preedit};

pub use mozc::Mozc;

/// 打鍵 1 つへの返事。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    pub consumed: bool,
    pub committed: String,
    pub preedit: Preedit,
}

/// 変換エンジン。キーの名前は mozc_emacs_helper のもの (`space`、`enter`、印字できる文字は番号)。
pub trait Engine {
    fn send(&mut self, key: &str) -> io::Result<Reply>;
}

impl<E: Engine + ?Sized> Engine for Box<E> {
    fn send(&mut self, key: &str) -> io::Result<Reply> {
        (**self).send(key)
    }
}

/// エンジンを起動する。時間が掛かってよく、裏のスレッドで呼ばれる。
pub type StartEngine = Box<dyn FnOnce() -> io::Result<Box<dyn Engine + Send>> + Send>;

/// 打鍵をどう扱うか。
#[derive(Debug, Default)]
pub struct Routed {
    /// 先に編集器へ渡すもの。
    pub inputs: Vec<Input>,
    /// 打鍵そのものも編集器へ渡す。
    pub pass: bool,
}

#[derive(Debug)]
pub struct Composer<E> {
    engine: E,
    is_on: bool,
    is_composing: bool,
}

impl<E: Engine> Composer<E> {
    pub fn new(engine: E) -> Self {
        Self { engine, is_on: false, is_composing: false }
    }

    pub fn is_on(&self) -> bool {
        self.is_on
    }

    /// 入 / 切。変換中なら確定してから切る。
    pub fn toggle(&mut self) -> io::Result<Vec<Input>> {
        let inputs = self.commit()?;
        self.is_on = !self.is_on;
        Ok(inputs)
    }

    pub fn commit(&mut self) -> io::Result<Vec<Input>> {
        if !self.is_composing {
            return Ok(Vec::new());
        }
        let reply = self.engine.send("enter")?;
        Ok(self.inputs(reply))
    }

    /// 編集器が文字を受け付けるときの打鍵。
    pub fn key(&mut self, chord: Chord) -> io::Result<Routed> {
        let pass = Routed { inputs: Vec::new(), pass: true };
        if !self.is_on {
            return Ok(pass);
        }
        let name = key_name(chord);
        if !self.is_composing {
            let Some(name) = name.filter(|_| chord.printable().is_some()) else { return Ok(pass) };
            let reply = self.engine.send(&name)?;
            let consumed = reply.consumed;
            return Ok(Routed { inputs: self.inputs(reply), pass: !consumed });
        }
        if is_cancel(chord) {
            return Ok(Routed { inputs: self.cancel()?, pass: false });
        }
        match name {
            Some(name) => {
                let reply = self.engine.send(&name)?;
                let consumed = reply.consumed;
                Ok(Routed { inputs: self.inputs(reply), pass: !consumed })
            }
            None => Ok(Routed { inputs: self.commit()?, pass: true }),
        }
    }

    fn cancel(&mut self) -> io::Result<Vec<Input>> {
        for _ in 0..CANCEL_STEPS {
            let reply = self.engine.send("escape")?;
            if reply.preedit.text.is_empty() {
                break;
            }
        }
        self.is_composing = false;
        Ok(vec![Input::Preedit(Preedit::default())])
    }

    fn inputs(&mut self, reply: Reply) -> Vec<Input> {
        let mut inputs = Vec::new();
        let was_composing = std::mem::replace(&mut self.is_composing, !reply.preedit.text.is_empty());
        if !reply.committed.is_empty() {
            inputs.push(Input::Text(reply.committed));
        }
        if was_composing || self.is_composing {
            inputs.push(Input::Preedit(reply.preedit));
        }
        inputs
    }
}

fn is_cancel(chord: Chord) -> bool {
    chord.ctrl && !chord.alt && matches!(chord.key, Key::Char('g' | '/' | '_'))
}

/// 変換中にエンジンへ渡すキー。渡さないものは `None`。
fn key_name(chord: Chord) -> Option<String> {
    if chord.ctrl || chord.alt || chord.command {
        return None;
    }
    let name = match chord.key {
        Key::Char(' ') => "space",
        Key::Char(c) => return c.is_ascii_graphic().then(|| u32::from(c).to_string()),
        Key::Enter => "enter",
        Key::Escape => "escape",
        Key::Backspace => "backspace",
        Key::Delete => "delete",
        Key::Tab => "tab",
        Key::Left => "left",
        Key::Right => "right",
        Key::Up => "up",
        Key::Down => "down",
        Key::Home => "home",
        Key::End => "end",
        Key::PageUp => "pageup",
        Key::PageDown => "pagedown",
        Key::F(n @ 6..=10) => return Some(format!("f{n}")),
        Key::F(_) | Key::Insert => return None,
    };
    Some(if chord.shift { format!("{name} shift") } else { name.to_owned() })
}
