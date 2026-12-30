use constants::plugin::{MAX_COMMANDS, MAX_DOC, MAX_NAME};

use crate::json::{clean, fields, parse};

/// プラグインの名乗り。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    /// 書いていなければ空。
    pub name: String,
    pub version: String,
    pub commands: Vec<Command>,
}

/// `M-x` に足すコマンド。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub name: String,
    /// 書いていなければ空。
    pub description: String,
}

impl Manifest {
    pub fn from_json(json: &str) -> Result<Self, String> {
        let mut all = parse(json, "The description", &["name", "version", "commands"])?;
        let mut line = |name| all.text(name).map(|s| clean(&s.unwrap_or_default(), MAX_NAME));
        let (name, version) = (line("name")?, line("version")?);
        let listed = all.list("commands")?;
        if listed.is_empty() {
            return Err("It has no commands".into());
        }
        if listed.len() > MAX_COMMANDS {
            return Err(format!("It has over {MAX_COMMANDS} commands"));
        }
        let mut commands: Vec<Command> = Vec::new();
        for value in listed {
            let mut one = fields(value, "A command", &["name", "description"])?;
            let name = one.text("name")?.ok_or("A command has no name")?;
            if !is_command_name(&name) {
                return Err(format!(
                    "{:?} cannot be a command name: use up to {MAX_NAME} lowercase letters, digits and hyphens, \
                     starting with a letter",
                    clean(&name, MAX_NAME)
                ));
            }
            if commands.iter().any(|c| c.name == name) {
                return Err(format!("It has two commands named {name}"));
            }
            let description = clean(&one.text("description")?.unwrap_or_default(), MAX_DOC);
            commands.push(Command { name, description });
        }
        Ok(Self { name, version, commands })
    }
}

/// `M-x` と `keybinds.json` で、組み込みのコマンドと同じように書ける名前か。
fn is_command_name(name: &str) -> bool {
    name.len() <= MAX_NAME
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && !name.ends_with('-')
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
