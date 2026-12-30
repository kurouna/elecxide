//! キー列からコマンドの名前へ。

use std::collections::BTreeMap;

use serde_json::Value;

use crate::input::key::{Chord, describe};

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

/// キーを受け取る層の名前。後から積んだものが先に受け取る。使う部品がそれぞれ定義する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layer(pub &'static str);

impl Layer {
    pub const GLOBAL: Self = Self("global");
    pub(crate) const MINIBUFFER: Self = Self("minibuffer");
    pub(crate) const SEARCH: Self = Self("isearch");
    pub(crate) const REPLACE: Self = Self("query-replace");
    pub(crate) const JUMP: Self = Self("jump");
}

#[derive(Clone, Debug, Default)]
pub struct Keymaps {
    layers: BTreeMap<String, Keymap>,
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
    pub fn apply_user(&mut self, json: &str, is_command: impl Fn(&str) -> bool) -> Vec<String> {
        let value: Value = match serde_json::from_str(json) {
            Ok(v) => v,
            Err(e) => return vec![format!("keybinds.json: invalid JSON ({e})")],
        };
        let Some(entries) = value.as_object() else {
            return vec!["keybinds.json: top-level must be an object".into()];
        };
        let (mut unknown, mut invalid, mut not_string) = (Vec::new(), Vec::new(), Vec::new());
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
                Some(command) if unknown.iter().any(|u| u == command) => {}
                Some(command) => unknown.push(command.to_owned()),
            }
        }
        [
            ("unknown command(s)", unknown),
            ("invalid key sequence(s)", invalid),
            ("value must be a string for key(s)", not_string),
        ]
        .into_iter()
        .filter(|(_, items)| !items.is_empty())
        .map(|(what, items)| format!("keybinds.json: {what}: {}", items.join(", ")))
        .collect()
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
            let found = self.layer(layer).lookup(keys);
            if found != Lookup::Unbound {
                return (found, layer);
            }
        }
        (Lookup::Unbound, Layer::GLOBAL)
    }
}
