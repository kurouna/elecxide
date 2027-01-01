//! 打ったキーと文字。キー列を引いてコマンドを選ぶか、本文に入れる。

use crate::command::{Source, Traits, repeated};
use crate::commands;
use crate::editor::Editor;
use crate::event::Handled;
use crate::input::keys::keymap::Lookup;
use crate::input::keys::{Chord, Key, describe};
use crate::input::mode::Mode;
use crate::model::layer::Layer;
use crate::model::refusal;
use crate::model::undo::EditKind;
use crate::outside::host::Host;

impl Editor {
    /// 文字の入力を受け付けるか。受け付けないとき、UI は IME を外す。
    pub fn accepts_text(&self) -> bool {
        let takes_keys = self
            .mode
            .prompt()
            .map(|mb| mb.spec())
            .is_some_and(|spec| spec.is_latin || matches!(spec.source, Source::Key | Source::Choice(_)));
        self.keyboard.pending.is_empty()
            && !matches!(self.mode, Mode::Replace(_) | Mode::Jump(_) | Mode::Playback(_))
            && self.keyboard.argument.is_none()
            && self.keyboard.quoting.is_none()
            && !takes_keys
            // 一覧のキーは文字なので、変換を通すと効かなくなる
            && !(self.mode.is_edit() && self.buffer().is_driven_by_keys())
            && !self.refuses_text()
    }

    /// 打った文字が、キーではなく文字として入るか。変換を通さない問いにも、文字は入る。
    pub fn takes_text(&self) -> bool {
        let is_written = self.mode.prompt().is_some_and(|mb| !matches!(mb.spec().source, Source::Choice(_)));
        self.keyboard.quoting.is_some()
            || self.accepts_text()
            || (is_written && self.keyboard.pending.is_empty() && self.keyboard.argument.is_none())
    }

    pub(super) fn key(&mut self, mut chord: Chord, host: &mut dyn Host) -> Handled {
        // 空白には大小が無い。変換エンジンだけが、Shift の有無を見分ける
        chord.shift &= chord.key != Key::Char(' ');
        self.notes.echo = None;
        match self.mode.prompt_mut() {
            Some(mb) => mb.notice = None,
            None => self.display.locus = None,
        }
        if self.keyboard.quoting.is_some() {
            return self.quoted_key(chord);
        }
        if self.keyboard.pending.is_empty() {
            if self.keyboard.argument.is_none() && self.mode.prompt().is_none() {
                self.keyboard.macros.begin_sequence();
            }
            if let (Some(argument), Some(c)) = (&mut self.keyboard.argument, chord.printable())
                && argument.push(c)
            {
                self.notes.echo = Some(argument.label());
                return Handled::Yes;
            }
        } else if chord == commands::QUIT_KEY {
            self.keyboard.cancel();
            self.echo("Quit");
            return Handled::Yes;
        }
        self.keyboard.pending.push(chord);
        let (found, layer) = self.keyboard.keymaps.lookup(&self.layers(), &self.keyboard.pending);
        match found {
            Lookup::Prefix => self.notes.echo = Some(describe(&self.keyboard.pending) + "-"),
            Lookup::Command(name) => {
                let name = name.to_owned();
                self.keyboard.pending.clear();
                self.run_bound(&name, layer, host);
            }
            Lookup::Unbound => return self.unbound(host),
        }
        Handled::Yes
    }

    /// キーを引く層。後のものほど優先する。
    fn layers(&self) -> Vec<Layer> {
        let own = self.mode.is_edit().then(|| self.buffer_layers());
        let mode = self.mode.layers().iter().copied();
        mode.chain(own.into_iter().flatten()).chain(self.suggestion_layer()).collect()
    }

    /// 今のバッファだけで効く層。
    fn buffer_layers(&self) -> impl Iterator<Item = Layer> {
        let own = self.buffer().layer;
        let shared = own.filter(|l| self.buffer().is_panel_list() && *l != commands::PANEL_LAYER);
        shared.map(|_| commands::PANEL_LAYER).into_iter().chain(own).chain(self.diff_layer())
    }

    /// 今のバッファで、コマンドを実行するキー。短いものから。尋ねている間も、答えは本文でのもの。
    pub(crate) fn keys_of(&self, command: &str) -> Vec<String> {
        let layers: Vec<_> = [Layer::GLOBAL].into_iter().chain(self.buffer_layers()).collect();
        self.keyboard.keymaps.keys_of(&layers, command)
    }

    fn run_bound(&mut self, name: &str, layer: Layer, host: &mut dyn Host) {
        let Some(spec) = self.catalog.get(name) else {
            self.keyboard.argument = None;
            return self.echo(format!("Unknown command: {name}"));
        };
        if layer == Layer::GLOBAL && !spec.traits.contains(Traits::ASIDE) {
            self.finish_mode();
            if self.mode.prompt().is_some() && !spec.traits.contains(Traits::FIELD) {
                self.keyboard.argument = None;
                return self.notice(format!("{name} is not available in the minibuffer"));
            }
        }
        let prefix = self.keyboard.take_prefix();
        self.run(spec, prefix, Vec::new(), host);
    }

    /// 検索や置換、再生の途中なら終えて、本文に戻る。ミニバッファには触らない。
    pub(crate) fn finish_mode(&mut self) {
        self.stop_playback();
        self.finish_search();
        self.finish_replace();
        if self.mode.prompt().is_none() {
            self.mode = Mode::Edit;
        }
    }

    fn unbound(&mut self, host: &mut dyn Host) -> Handled {
        let keys = std::mem::take(&mut self.keyboard.pending);
        // Emacs と同じく、答えでないキーで終わり、そのキーはいつもどおり働く
        self.finish_replace();
        if let [chord] = keys[..] {
            if matches!(self.mode, Mode::Jump(_)) {
                chord.printable().into_iter().for_each(|c| self.type_label(c));
                return Handled::Yes;
            }
            if chord.printable().is_some() {
                return Handled::No;
            }
            if chord.shift {
                return self.shifted(chord, host);
            }
        }
        self.keyboard.argument = None;
        self.echo(format!("{} is undefined", describe(&keys)));
        Handled::Yes
    }

    /// 割り当ての無い Shift 付きのキーは、Shift なしの動きにする。カーソルの移動なら、動いた範囲を選ぶ。
    fn shifted(&mut self, chord: Chord, host: &mut dyn Host) -> Handled {
        let plain = Chord { shift: false, ..chord };
        let moves = matches!(self.keyboard.keymaps.lookup(&self.layers(), &[plain]), (Lookup::Command(name), _)
            if self.catalog.get(name).is_some_and(|c| c.traits.contains(Traits::FIELD) && !c.traits.contains(Traits::EDITS)));
        if moves && self.doc().region().is_none() {
            let mut doc = self.doc();
            doc.set_mark(doc.cursor());
        }
        self.key(plain, host)
    }

    fn quoted_key(&mut self, chord: Chord) -> Handled {
        let c = match chord.key {
            Key::Char(_) if chord.printable().is_some() => return Handled::No,
            Key::Char(c) if chord.ctrl && c.is_ascii() => char::from(c.to_ascii_uppercase() as u8 & 0x1f),
            Key::Enter => '\n',
            Key::Tab => '\t',
            Key::Escape => '\u{1b}',
            Key::Backspace | Key::Delete => '\u{7f}',
            _ => {
                self.keyboard.quoting = None;
                return Handled::Yes;
            }
        };
        self.insert_quoted(&c.to_string());
        Handled::Yes
    }

    fn insert_quoted(&mut self, s: &str) {
        let count = self.keyboard.quoting.take().unwrap_or(1);
        let mut doc = self.doc();
        if doc.buffer.read_only {
            return self.echo(refusal::READ_ONLY);
        }
        match repeated(s, count) {
            Ok(s) => match doc.selection() {
                Some(selected) => doc.replace(selected, &s, EditKind::Paste),
                None => doc.insert(doc.cursor(), &s),
            },
            Err(message) => self.echo(message),
        }
    }

    // --- 文字 ---

    pub(super) fn text(&mut self, s: &str, host: &mut dyn Host) {
        let was_composing = !std::mem::take(&mut self.keyboard.preedit).text.is_empty();
        let rewrite = self.keyboard.rewrite.take();
        if s.is_empty() {
            return;
        }
        if let Some(rewrite) = rewrite
            && self.write_over(&rewrite, s)
        {
            return self.note_commit(s);
        }
        if self.keyboard.quoting.is_some() {
            return self.insert_quoted(s);
        }
        if self.accepts_text() {
            let before = self.buffer().log().seq();
            self.type_text(s, host);
            // 書けない本文では、確定した文字がどこにも無い
            if was_composing && self.buffer().log().seq() != before {
                self.note_commit(s);
            }
            return;
        }
        // キー列の途中や問い合わせ置換では、文字もキーとして扱う
        for c in s.chars() {
            if self.key(Chord::plain(Key::Char(c)), host) == Handled::No {
                self.type_text(c.encode_utf8(&mut [0; 4]), host);
            }
        }
    }

    fn type_text(&mut self, s: &str, host: &mut dyn Host) {
        self.notes.echo = None;
        if self.refuses_text() {
            return self.echo("Press RET to edit this pane");
        }
        let prefix = self.keyboard.take_prefix();
        if self.mode.search().is_some() {
            return self.extend_search(s);
        }
        if let Some(mb) = self.mode.prompt_mut() {
            mb.notice = None;
            let single = mb.spec().source.is_single();
            let mut doc = self.doc();
            let selected = doc.selection().unwrap_or(doc.cursor()..doc.cursor());
            let typed = selected.start..selected.start + s.len();
            doc.replace(selected, s, EditKind::Insert);
            if let Some(mb) = self.mode.prompt_mut() {
                mb.start_over(typed);
            }
            if single {
                self.accept(host);
            }
            return;
        }
        self.finish_mode();
        self.run(&commands::SELF_INSERT, prefix, vec![s.to_owned()], host);
    }
}
