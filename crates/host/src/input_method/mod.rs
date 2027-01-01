//! 自前の変換エンジンで日本語を打つ。どの打鍵をエンジンに渡すかと、返事を編集器の入力に直すところ。

pub(crate) mod conversion;
pub(crate) mod engines;
pub mod lexicon;
pub mod lookup;
mod mozc;
pub mod sexp;

use std::io;

use constants::input_method::{CANCEL_STEPS, RECONVERT_STEPS};
use editor::{Chord, Input, Key, Preedit};

pub use mozc::Mozc;

/// 打鍵 1 つへの返事。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    pub consumed: bool,
    pub committed: String,
    pub preedit: Preedit,
    /// 確定を取り消したので、カーソルの前からこれだけの文字を消してほしい。
    pub taken_back: Option<usize>,
}

/// 変換エンジン。選べるものは [`engines`] の表にある。キーの名前は mozc_emacs_helper のもの (`space`、`enter`、印字できる文字は番号)。
pub trait Engine {
    /// 知らせに出す名前。
    fn name(&self) -> &'static str;

    fn send(&mut self, key: &str) -> io::Result<Reply>;

    /// `text` の読みを変換し直す。できないエンジンなら `None`。
    fn reconvert(&mut self, _text: &str) -> io::Result<Option<Reply>> {
        Ok(None)
    }

    /// 最後の確定を取り消し、変換中に戻す。できないエンジンなら `None`。
    fn undo(&mut self) -> io::Result<Option<Reply>> {
        Ok(None)
    }

    /// 次の打鍵だけに効く、前の文字を伝える。
    fn set_context(&mut self, _text: &str) -> io::Result<()> {
        Ok(())
    }
}

impl<E: Engine + ?Sized> Engine for Box<E> {
    fn name(&self) -> &'static str {
        (**self).name()
    }

    fn send(&mut self, key: &str) -> io::Result<Reply> {
        (**self).send(key)
    }

    fn reconvert(&mut self, text: &str) -> io::Result<Option<Reply>> {
        (**self).reconvert(text)
    }

    fn undo(&mut self) -> io::Result<Option<Reply>> {
        (**self).undo()
    }

    fn set_context(&mut self, text: &str) -> io::Result<()> {
        (**self).set_context(text)
    }
}

/// エンジンを起動する。時間が掛かってよく、裏のスレッドで呼ばれる。
pub type StartEngine = Box<dyn FnOnce(&dyn Fn() -> bool) -> io::Result<Box<dyn Engine + Send>> + Send>;

/// 打鍵をどう扱うか。
#[derive(Debug, Default)]
pub struct Routed {
    /// 先に編集器へ渡すもの。
    pub inputs: Vec<Input>,
    /// 打鍵そのものも編集器へ渡す。
    pub pass: bool,
}

/// 変換中に戻そうとした結果。
#[derive(Debug, Default)]
pub struct Redone {
    /// 編集器へ渡すもの。断ったときも、その前に確定した文字がある。
    pub inputs: Vec<Input>,
    /// できなかったわけ。
    pub refusal: Option<String>,
}

impl Redone {
    /// 変換中の文字は無いと伝える。
    fn refused(mut inputs: Vec<Input>, why: String) -> Self {
        inputs.push(Input::Preedit(Preedit::default()));
        Self { inputs, refusal: Some(why) }
    }
}

#[derive(Debug)]
pub struct Composer<E> {
    engine: E,
    is_on: bool,
    /// 変換中として見せている文字。エンジンが応えなくなったら、これを本文に残す。
    shown: String,
    /// 変換し直し始めてから、まだ何も打っていない。離れれば、元のままにする。
    is_untouched: bool,
    /// エンジンが最後に確定した文字。次に何かを送れば、もう取り消せない。
    committed: Option<String>,
}

impl<E: Engine> Composer<E> {
    pub fn new(engine: E) -> Self {
        Self { engine, is_on: false, shown: String::new(), is_untouched: false, committed: None }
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

    pub fn is_composing(&self) -> bool {
        !self.shown.is_empty()
    }

    /// エンジンに頼らずに終える。見えていた文字を、そのまま確定する。
    pub fn salvage(&mut self) -> Vec<Input> {
        let shown = std::mem::take(&mut self.shown);
        let text = Some(shown).filter(|shown| !shown.is_empty() && !self.is_untouched).map(Input::Text);
        text.into_iter().chain([Input::Preedit(Preedit::default())]).collect()
    }

    /// エンジンが応えなかった打鍵を、編集器に渡すか。文字は失わず、変換のためのキーは本文に効かせない。
    pub fn outlives(&self, chord: Chord) -> bool {
        let is_letter = chord.printable().is_some_and(|c| c != ' ');
        !self.is_composing() || is_letter || (key_name(chord).is_none() && !is_cancel(chord))
    }

    pub fn commit(&mut self) -> io::Result<Vec<Input>> {
        if !self.is_composing() {
            return Ok(Vec::new());
        }
        if self.is_untouched {
            return self.cancel();
        }
        let reply = self.send("enter")?;
        Ok(self.inputs(reply))
    }

    fn send(&mut self, key: &str) -> io::Result<Reply> {
        self.committed = None;
        let reply = self.engine.send(key)?;
        self.is_untouched = false;
        Ok(reply)
    }

    /// 本文の `text` を変換し直し始める。
    pub fn reconvert(&mut self, text: &str) -> io::Result<Redone> {
        let (name, mut inputs) = (self.engine.name(), self.commit()?);
        self.committed = None;
        let Some(mut reply) = self.engine.reconvert(text)? else {
            return Ok(Redone::refused(inputs, format!("This {name} cannot convert text again")));
        };
        if reply.preedit.text.is_empty() {
            return Ok(Redone::refused(inputs, format!("{name} cannot convert this text again")));
        }
        // 読みから変換し直すので、先頭の候補は元の表記と限らない。元の表記を選んでおく
        let steps = steps_to(&reply.preedit, text);
        for _ in 0..steps.unsigned_abs() {
            reply = self.engine.send(if steps > 0 { "down" } else { "up" })?;
        }
        (self.is_on, self.is_untouched) = (true, true);
        inputs.extend(self.inputs(reply));
        Ok(Redone { inputs, refusal: None })
    }

    /// 確定したばかりの `text` を、変換中に戻す。
    pub fn undo_commit(&mut self, text: &str) -> io::Result<Redone> {
        let name = self.engine.name();
        let nothing = || Redone::refused(Vec::new(), format!("{name} has nothing to take back"));
        if self.is_composing() || self.committed.take().is_none_or(|last| last != text) {
            return Ok(nothing());
        }
        let Some(reply) = self.engine.undo()? else {
            return Ok(Redone::refused(Vec::new(), format!("This {name} cannot take back a conversion")));
        };
        if reply.preedit.text.is_empty() {
            return Ok(nothing());
        }
        let is_same = reply.taken_back == Some(text.chars().count());
        let inputs = self.inputs(reply);
        if !is_same {
            self.cancel()?;
            return Ok(nothing());
        }
        (self.is_on, self.is_untouched) = (true, true);
        Ok(Redone { inputs, refusal: None })
    }

    /// 編集器が文字を受け付けるときの打鍵。
    /// `context` は、変換の手がかりになる、カーソルより前の文字。
    pub fn key(&mut self, chord: Chord, context: impl FnOnce() -> Option<String>) -> io::Result<Routed> {
        let pass = Routed { inputs: Vec::new(), pass: true };
        if !self.is_on {
            return Ok(pass);
        }
        let name = key_name(chord);
        if !self.is_composing() {
            let Some(name) = name.filter(|_| chord.printable().is_some()) else { return Ok(pass) };
            if let Some(context) = context() {
                self.engine.set_context(&context)?;
            }
            let reply = self.send(&name)?;
            let consumed = reply.consumed;
            return Ok(Routed { inputs: self.inputs(reply), pass: !consumed });
        }
        if is_cancel(chord) {
            return Ok(Routed { inputs: self.cancel()?, pass: false });
        }
        match name {
            Some(name) => {
                let reply = self.send(&name)?;
                let consumed = reply.consumed;
                Ok(Routed { inputs: self.inputs(reply), pass: !consumed })
            }
            None => Ok(Routed { inputs: self.commit()?, pass: true }),
        }
    }

    /// 変換中の文字を捨てる。
    pub fn cancel(&mut self) -> io::Result<Vec<Input>> {
        if std::mem::take(&mut self.shown).is_empty() {
            return Ok(Vec::new());
        }
        for _ in 0..CANCEL_STEPS {
            let reply = self.send("escape")?;
            if reply.preedit.text.is_empty() {
                break;
            }
        }
        Ok(vec![Input::Preedit(Preedit::default())])
    }

    fn inputs(&mut self, reply: Reply) -> Vec<Input> {
        let mut inputs = Vec::new();
        let was_composing = !std::mem::replace(&mut self.shown, reply.preedit.text.clone()).is_empty();
        if !reply.committed.is_empty() {
            self.committed = Some(reply.committed.clone());
            inputs.push(Input::Text(reply.committed));
        }
        if was_composing || self.is_composing() {
            inputs.push(Input::Preedit(reply.preedit));
        }
        inputs
    }
}

/// 注目している文節の候補をいくつ動かすと、全体が `original` になるか。正は次へ。見つからなければ動かさない。
fn steps_to(preedit: &Preedit, original: &str) -> isize {
    let (Some(target), Some(selected)) = (&preedit.target, preedit.selected) else { return 0 };
    if preedit.text == original {
        return 0;
    }
    let rest = original.strip_prefix(&preedit.text[..target.start]);
    let wanted = rest.and_then(|rest| rest.strip_suffix(&preedit.text[target.end..]));
    let found = preedit.candidates.iter().position(|c| Some(c.as_str()) == wanted);
    let steps = found.map_or(0, |found| found as isize - selected as isize);
    if steps.unsigned_abs() <= RECONVERT_STEPS { steps } else { 0 }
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
        Key::Convert => "henkan",
        Key::F(n @ 6..=10) => return Some(format!("f{n}")),
        Key::F(_) | Key::Insert | Key::ZenkakuHankaku => return None,
    };
    Some(if chord.shift { format!("{name} shift") } else { name.to_owned() })
}
