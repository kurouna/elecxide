//! 届いた JSON を読む。欠けているものや、知らない種類のものは `None` にする。

use agent::{
    Answer, AnswerKind, Change, Choice, Event, Knob, Past, Place, Rest, Role, Speaker, Step, StepState,
    ToolChange, ToolContent, ToolKind, ToolState,
};
use serde_json::Value;

/// 依頼の初めに選べるコマンドの数。
const COMMANDS_MAX: usize = 500;

pub fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_owned)
}

fn list<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value.get(key).and_then(Value::as_array).into_iter().flatten()
}

/// 誤りの、人に見せる理由。
pub fn reason(error: &Value) -> String {
    // 形が違っても、読めるものは見せる
    let plain = || error.as_str().filter(|text| !text.trim().is_empty()).map(str::to_owned);
    let message = text(error, "message").or_else(plain).unwrap_or_else(|| "unknown error".into());
    let data = error.get("data");
    let more = data.and_then(|d| {
        d.as_str().map(str::to_owned).or_else(|| text(d, "details")).or_else(|| text(d, "message"))
    });
    match more.filter(|more| !message.contains(more.as_str())) {
        Some(more) => format!("{message}: {more}"),
        None => message,
    }
}

/// `session/update` の中身。
pub fn update(value: &Value) -> Option<Event> {
    let said = |who| {
        let message = text(value, "messageId");
        Some(Event::Said { who, message, text: block(value.get("content")?)? })
    };
    match value.get("sessionUpdate")?.as_str()? {
        "user_message_chunk" => said(Speaker::User),
        "agent_message_chunk" => said(Speaker::Agent),
        "agent_thought_chunk" => said(Speaker::Thought),
        "tool_call" | "tool_call_update" => tool(value).map(Event::Tool),
        "plan" => Some(Event::Plan(list(value, "entries").filter_map(step).collect())),
        "config_option_update" => Some(Event::Knobs(knobs(value))),
        // `null` なら、題は無くなった。欄が無ければ、前のまま
        "session_info_update" => {
            value.get("title").map(|title| Event::Titled(title.as_str().unwrap_or_default().into()))
        }
        "available_commands_update" => {
            let all = list(value, "availableCommands").filter_map(taught);
            Some(Event::Commands(all.take(COMMANDS_MAX).collect()))
        }
        "usage_update" => {
            Some(Event::Usage { used: value.get("used")?.as_u64()?, size: value.get("size")?.as_u64()? })
        }
        _ => None,
    }
}

/// 依頼の初めに書けるコマンド。
fn taught(value: &Value) -> Option<Choice> {
    let name = text(value, "name")?;
    Some(Choice { id: name.clone(), name, about: text(value, "description").unwrap_or_default() })
}

/// 話の 1 かたまり。文字でないものは、何が来たかだけを見せる。
fn block(value: &Value) -> Option<String> {
    match value.get("type")?.as_str()? {
        "text" => text(value, "text"),
        "resource_link" => Some(link(&text(value, "name")?, &text(value, "uri")?)),
        "resource" => text(value.get("resource")?, "text"),
        other => Some(format!("({other})")),
    }
}

/// Markdown のリンク。名前と行き先に何が書いてあっても、1 つのリンクになる。
fn link(name: &str, uri: &str) -> String {
    let words: Vec<_> = name.split_whitespace().collect();
    let name = if words.is_empty() { uri.to_owned() } else { words.join(" ") };
    let mut link = "[".to_owned();
    for c in name.chars() {
        // Markdown では、どの記号も、`\` を前に置けばただの文字になる
        link.extend(c.is_ascii_punctuation().then_some('\\').into_iter().chain([c]));
    }
    link.push_str("](<");
    for c in uri.chars() {
        match c {
            '\\' | '<' | '>' | '&' => link.extend(['\\', c]),
            // 改行は、リンクを終わらせる
            c if c.is_ascii_control() => link.push_str(&format!("%{:02X}", c as u32)),
            c => link.push(c),
        }
    }
    link + ">)"
}

pub fn tool(value: &Value) -> Option<ToolChange> {
    let kind = |kind: &str| match kind {
        "read" => ToolKind::Read,
        "edit" => ToolKind::Edit,
        "delete" => ToolKind::Delete,
        "move" => ToolKind::Move,
        "search" => ToolKind::Search,
        "execute" => ToolKind::Run,
        "think" => ToolKind::Think,
        "fetch" => ToolKind::Fetch,
        _ => ToolKind::Other,
    };
    let state = |state: &str| match state {
        "pending" => Some(ToolState::Waiting),
        "in_progress" => Some(ToolState::Running),
        "completed" => Some(ToolState::Done),
        "failed" => Some(ToolState::Failed),
        _ => None,
    };
    let has = |key: &str| value.get(key).is_some_and(Value::is_array);
    Some(ToolChange {
        id: text(value, "toolCallId")?,
        title: text(value, "title"),
        kind: text(value, "kind").map(|k| kind(&k)),
        state: text(value, "status").and_then(|s| state(&s)),
        command: value.get("rawInput").and_then(command),
        input: value.get("rawInput").and_then(|raw| input(raw, text(value, "title").as_deref())),
        places: has("locations").then(|| list(value, "locations").filter_map(place).collect()),
        content: has("content").then(|| list(value, "content").filter_map(content).collect()),
    })
}

/// 動かすコマンドの全文。題は短く直してあることがあるので、許可を求めるときはこちらも見せる。
fn command(input: &Value) -> Option<String> {
    let command = input.get("command")?;
    if let Some(words) = command.as_array() {
        return Some(words.iter().map(word).collect::<Vec<_>>().join(" "));
    }
    command.as_str().map(str::to_owned)
}

/// 引数の区切りが分かるように、空白などのあるものは囲む。
fn word(value: &Value) -> String {
    let is_plain = |text: &&str| {
        !text.is_empty()
            && !text.contains(|c: char| c.is_whitespace() || c.is_control() || "\"'\\".contains(c))
    };
    value.as_str().filter(is_plain).map_or_else(|| value.to_string(), str::to_owned)
}

/// 道具に渡す、ほかのもの。題はエージェントの付けた文なので、許可を求めるときは、渡すものそのものも見せる。
fn input(input: &Value, title: Option<&str>) -> Option<String> {
    let mut rest = input.clone();
    if let Some(rest) = rest.as_object_mut() {
        let has_command = command(input).is_some();
        // コマンドが何をするかの説明か、題と同じ文。ほかの道具では、書き込む本文そのもののこともある
        if has_command || rest.get("description").and_then(Value::as_str).is_some_and(|d| Some(d) == title) {
            rest.shift_remove("description");
        }
        if has_command {
            rest.shift_remove("command");
        }
    }
    let is_empty = rest.is_null() || rest.as_object().is_some_and(|rest| rest.is_empty());
    (!is_empty).then(|| serde_json::to_string_pretty(&rest).unwrap_or_default())
}

fn place(value: &Value) -> Option<Place> {
    // 行は 1 から数える
    let line =
        value.get("line").and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()?.checked_sub(1));
    Some(Place { path: text(value, "path")?.into(), line })
}

fn content(value: &Value) -> Option<ToolContent> {
    match value.get("type")?.as_str()? {
        "content" => block(value.get("content")?).map(ToolContent::Text),
        "diff" => {
            let old = value.get("oldText").and_then(Value::as_str);
            let new = value.get("newText")?.as_str()?;
            Some(ToolContent::Change(Change::new(text(value, "path")?, old, new)))
        }
        _ => None,
    }
}

fn step(value: &Value) -> Option<Step> {
    let state = match value.get("status").and_then(Value::as_str) {
        Some("completed") => StepState::Done,
        Some("in_progress") => StepState::Running,
        _ => StepState::Waiting,
    };
    Some(Step { text: text(value, "content")?, state })
}

pub fn answer(value: &Value) -> Option<Answer> {
    let kind = match value.get("kind").and_then(Value::as_str) {
        Some("allow_once") => AnswerKind::AllowOnce,
        Some("allow_always") => AnswerKind::AllowAlways,
        Some("reject_once") => AnswerKind::RejectOnce,
        Some("reject_always") => AnswerKind::RejectAlways,
        _ => AnswerKind::Other,
    };
    Some(Answer { id: text(value, "optionId")?, name: text(value, "name")?, kind })
}

pub fn answers(value: &Value) -> Vec<Answer> {
    list(value, "options").filter_map(answer).collect()
}

/// サインインの方法。端末の要るものは、こちらでは行えないので出さない。
pub fn methods(value: &Value) -> Vec<Choice> {
    let usable = list(value, "authMethods").filter(|m| m.get("type").is_none_or(|t| t == "agent"));
    usable.filter_map(|m| choice(m, "id")).collect()
}

fn choice(value: &Value, id: &str) -> Option<Choice> {
    let id = text(value, id)?;
    let name = text(value, "name").unwrap_or_else(|| id.clone());
    Some(Choice { id, name, about: text(value, "description").unwrap_or_default() })
}

/// `configOptions`。1 つを選ぶもののほかは、まだ無い。
pub fn knobs(value: &Value) -> Vec<Knob> {
    let knob = |value: &Value| {
        if value.get("type")?.as_str()? != "select" {
            return None;
        }
        let choices = list(value, "options").flat_map(|option| {
            let group = option.get("group").is_some();
            let inside = list(option, "options").filter(move |_| group);
            inside.chain((!group).then_some(option)).filter_map(|o| choice(o, "value"))
        });
        let id = text(value, "id")?;
        let name = text(value, "name").unwrap_or_else(|| id.clone());
        let role = match value.get("category").and_then(Value::as_str) {
            Some("model") => Role::Model,
            Some("mode") => Role::Mode,
            _ => Role::Other,
        };
        Some(Knob { id, name, role, value: text(value, "currentValue")?, choices: choices.collect() })
    };
    list(value, "configOptions").filter_map(knob).collect()
}

/// 会話を開いた返事にある、選べる設定のすべて。
pub fn offered(value: &Value, modes_id: &str) -> Vec<Knob> {
    let knobs = knobs(value);
    if knobs.is_empty() { modes(value, modes_id).into_iter().collect() } else { knobs }
}

/// 過去の会話。
pub fn past(value: &Value) -> Vec<Past> {
    let past = |value: &Value| {
        Some(Past {
            id: text(value, "sessionId")?,
            dir: text(value, "cwd")?.into(),
            title: text(value, "title").unwrap_or_default(),
            updated: text(value, "updatedAt"),
        })
    };
    list(value, "sessions").filter_map(past).collect()
}

/// 前からある `modes`。`configOptions` の無い相手だけが使う。
fn modes(value: &Value, id: &str) -> Option<Knob> {
    let modes = value.get("modes")?;
    let choices = list(modes, "availableModes").filter_map(|m| choice(m, "id")).collect();
    Some(Knob {
        id: id.into(),
        name: "Mode".into(),
        role: Role::Mode,
        value: text(modes, "currentModeId")?,
        choices,
    })
}

pub fn rest(value: &Value) -> Rest {
    match value.get("stopReason").and_then(Value::as_str) {
        Some("cancelled") => Rest::Stopped,
        Some("max_tokens") => Rest::CutShort("Stopped: the answer reached the token limit".into()),
        Some("max_turn_requests") => Rest::CutShort("Stopped: too many steps in one turn".into()),
        Some("refusal") => Rest::CutShort("The agent refused to go on".into()),
        _ => Rest::Finished,
    }
}
