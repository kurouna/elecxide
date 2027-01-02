//! キー列からコマンドの名前へ。

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::input::keys::{Chord, Key, describe};
use crate::model::layer::Layer;

/// 1 つの層のキー割り当て。あるキー列に割り当てがあれば、それより長いキー列には割り当てられない。
#[derive(Clone, Debug, Default)]
pub struct Keymap {
    bindings: BTreeMap<Vec<Chord>, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookup<'a> {
    Command(&'a str),
    /// もっと長いキー列の途中。
    Prefix,
    Unbound,
}

impl Keymap {
    pub fn bind(&mut self, keys: Vec<Chord>, command: impl Into<String>) {
        if keys.is_empty() {
            return;
        }
        self.unbind(&keys);
        for n in 1..keys.len() {
            self.bindings.remove(&keys[..n]);
        }
        self.bindings.insert(keys, command.into());
    }

    /// キー列と、それで始まる長いキー列の割り当てを消す。
    pub fn unbind(&mut self, keys: &[Chord]) {
        self.bindings.retain(|k, _| !k.starts_with(keys));
    }

    pub fn lookup(&self, keys: &[Chord]) -> Lookup<'_> {
        match self.bindings.range(keys.to_vec()..).next() {
            Some((k, command)) if k == keys => Lookup::Command(command),
            Some((k, _)) if k.starts_with(keys) => Lookup::Prefix,
            _ => Lookup::Unbound,
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&[Chord], &str)> {
        self.bindings.iter().map(|(k, c)| (k.as_slice(), c.as_str()))
    }

    /// コマンドに割り当てたキー。短いものから。
    pub fn keys_of(&self, command: &str) -> Vec<String> {
        let mut keys: Vec<_> = self.iter().filter(|(_, c)| *c == command).map(|(k, _)| k).collect();
        keys.sort_by_key(|k| k.len());
        keys.into_iter().map(describe).collect()
    }
}

/// 端末と同じで、`Enter` と同じキー。層ごとに書かせると、書き忘れた所で、下の層の改行が効いてしまう。
const CONTROL_M: Chord = Chord { ctrl: true, ..Chord::plain(Key::Char('m')) };

#[derive(Clone, Debug, Default)]
pub struct Keymaps {
    layers: BTreeMap<String, Keymap>,
    /// 使う人が、まだ無いコマンドに割り当てたもの。プラグインが足せば効く。
    waiting: Vec<Waiting>,
    /// `waiting` を重ねる前の `global`。コマンドが外れたら、ここへ戻る。
    before: Option<Keymap>,
}

#[derive(Clone, Debug)]
struct Waiting {
    keys: Vec<Chord>,
    command: String,
    is_bound: bool,
}

impl Keymaps {
    /// `{ "global": { "C-f": "forward-char", … }, "minibuffer": { … } }`
    pub fn from_json(json: &str) -> Result<Self, String> {
        let value: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut keymaps = Self::default();
        for (name, bindings) in value.as_object().ok_or("top-level must be an object")? {
            let map = keymaps.layers.entry(name.clone()).or_default();
            for (keys, command) in bindings.as_object().ok_or(format!("{name} must be an object"))? {
                let keys = Chord::parse_sequence(keys).ok_or(format!("invalid key {keys:?}"))?;
                map.bind(keys, command.as_str().ok_or(format!("{name}: a command must be a string"))?);
            }
        }
        Ok(keymaps)
    }

    /// 利用者の `keybinds.json` を重ねる。空文字は割り当てを消す。誤りは読み飛ばし、まとめて返す。
    ///
    /// 無いコマンドは、後から足されるかもしれないので覚えておき、誤りに数えない。`unknown` で聞ける。
    pub fn apply_user(&mut self, json: &str, is_command: impl Fn(&str) -> bool) -> Vec<String> {
        let value: Value = match serde_json::from_str(json) {
            Ok(v) => v,
            Err(e) => return vec![format!("keybinds.json: invalid JSON ({e})")],
        };
        let Some(entries) = value.as_object() else {
            return vec!["keybinds.json: top-level must be an object".into()];
        };
        let (mut invalid, mut not_string) = (Vec::new(), Vec::new());
        let map = self.layers.entry(Layer::GLOBAL.0.into()).or_default();
        for (spec, command) in entries {
            let Some(keys) = Chord::parse_sequence(spec) else {
                invalid.push(format!("{spec:?}"));
                continue;
            };
            match command.as_str().map(str::trim) {
                None => not_string.push(format!("{spec:?}")),
                Some("") => map.unbind(&keys),
                Some(command) if is_command(command) => map.bind(keys, command),
                Some(command) => {
                    self.waiting.push(Waiting { keys, command: command.to_owned(), is_bound: false });
                }
            }
        }
        [("invalid key sequence(s)", invalid), ("value must be a string for key(s)", not_string)]
            .into_iter()
            .filter(|(_, items)| !items.is_empty())
            .map(|(what, items)| format!("keybinds.json: {what}: {}", items.join(", ")))
            .collect()
    }

    /// 無いコマンドに割り当てた誤り。
    pub fn unknown(&self) -> Option<String> {
        let names: BTreeSet<_> =
            self.waiting.iter().filter(|w| !w.is_bound).map(|w| w.command.as_str()).collect();
        let names: Vec<_> = names.into_iter().collect();
        (!names.is_empty()).then(|| format!("keybinds.json: unknown command(s): {}", names.join(", ")))
    }

    /// コマンドが増えたか減った後に呼ぶ。今あるものだけに割り当て、残りは元の割り当てのままにする。
    pub(crate) fn bind_waiting(&mut self, is_command: impl Fn(&str) -> bool) {
        if self.waiting.is_empty() {
            return;
        }
        let global = self.layers.entry(Layer::GLOBAL.0.into()).or_default();
        global.clone_from(self.before.get_or_insert_with(|| global.clone()));
        for w in &mut self.waiting {
            w.is_bound = is_command(&w.command);
            if w.is_bound {
                global.bind(w.keys.clone(), w.command.as_str());
            }
        }
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.layers.keys().map(String::as_str)
    }

    pub fn layer(&self, layer: Layer) -> &Keymap {
        static EMPTY: Keymap = Keymap { bindings: BTreeMap::new() };
        self.layers.get(layer.0).unwrap_or(&EMPTY)
    }

    /// 重ねた層で、コマンドを実行するキー。上の層が別のことに使うキーは入らない。短いものから。
    pub(crate) fn keys_of(&self, stack: &[Layer], command: &str) -> Vec<String> {
        let all = stack.iter().rev().flat_map(|layer| self.layer(*layer).iter());
        let mut keys: Vec<_> = all.filter(|(_, c)| *c == command).map(|(keys, _)| keys).collect();
        keys.retain(|keys| self.lookup(stack, keys).0 == Lookup::Command(command));
        keys.sort_by_key(|keys| keys.len());
        keys.dedup();
        keys.into_iter().map(describe).collect()
    }

    /// 上の層から順に引く。返す層は、割り当てが見つかった層。
    pub fn lookup(&self, stack: &[Layer], keys: &[Chord]) -> (Lookup<'_>, Layer) {
        for &layer in stack.iter().rev() {
            let map = self.layer(layer);
            let found = match map.lookup(keys) {
                // 消したものを戻さないよう、いちばん下の層は、書いてあるとおりに読む
                Lookup::Unbound if keys == [CONTROL_M] && layer != Layer::GLOBAL => {
                    map.lookup(&[Chord::plain(Key::Enter)])
                }
                found => found,
            };
            if found != Lookup::Unbound {
                return (found, layer);
            }
        }
        (Lookup::Unbound, Layer::GLOBAL)
    }
}
