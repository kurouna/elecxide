//! どのエージェントと、どんな設定で話すか。

use ::agent::{Knob, Order as Wish, Role};
use serde_json::json;
use settings::Setting;

use super::intake::title_of;
use super::launch::connections;
use super::{NOT_RUNNING, PANEL, SET_OPTION};
use crate::command::{
    Accepts, ArgSpec, Ask, Candidate, CommandResult, CommandSpec, Context, NOTHING, Picker, Source,
};
use crate::commands::NONE;
use crate::commands::prompt::matching;
use crate::display::mode_line::Choice;
use crate::editor::Editor;

pub(super) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("agent-select", "Choose the coding agent of the sidebar", NONE, |c| {
        let setting = Setting::find("agent").ok_or("No such setting")?;
        c.editor.change_setting(setting, json!(c.arg(0)));
        let is_kept = c.editor.is_agent_running();
        c.echo(if is_kept {
            format!("The next conversation will be with {} (M-x agent-new-conversation)", c.arg(0))
        } else {
            format!("The agent is {} now", c.arg(0))
        });
        Ok(())
    })
    .args(&[ArgSpec::new(
        Source::Pick(&Picker {
            history: "",
            candidates: |ask, typed| {
                let all = connections(ask.editor.settings());
                matching(all.iter().map(|(name, _)| *name), typed)
            },
            accepts: Accepts::One,
            select: NOTHING,
        }),
        |ask| format!("Agent (now {}): ", ask.editor.settings().agent),
    )
    .about(|ask, name| {
        let all = connections(ask.editor.settings());
        let meant = all.iter().find(|(known, _)| *known == name);
        [meant.map(|(_, connection)| connection.about().to_owned()).unwrap_or_default(), String::new()]
    })]),
    CommandSpec::new(SET_OPTION, "Choose the model, mode or another option of the coding agent", NONE, set)
        .args(&[
            ArgSpec::new(
                Source::Pick(&Picker {
                    history: "",
                    candidates: |ask, typed| {
                        labelled(
                            knobs(ask.editor)
                                .iter()
                                .map(|k| (&*k.id, format!("{}: {}", k.name, value_shown(k)))),
                            typed,
                        )
                    },
                    accepts: Accepts::One,
                    select: NOTHING,
                }),
                |_| "Option of the agent: ".into(),
            ),
            ArgSpec::new(
                Source::Pick(&Picker {
                    history: "",
                    candidates: |ask, typed| {
                        let knob = chosen(ask);
                        labelled(
                            knob.iter().flat_map(|k| &k.choices).map(|c| (&*c.id, c.name.clone())),
                            typed,
                        )
                    },
                    accepts: Accepts::One,
                    select: |ask, _, all| {
                        all.iter().position(|c| Some(&c.value) == chosen(ask).map(|k| &k.value))
                    },
                }),
                |ask| format!("{}: ", chosen(ask).map_or("Value", |k| &k.name)),
            )
            .about(|ask, value| {
                let choice = chosen(ask).and_then(|k| k.choices.iter().find(|c| c.id == value));
                [choice.map(|c| c.about.clone()).unwrap_or_default(), String::new()]
            }),
        ])
        .requires(|e| {
            if knobs(e).is_empty() { Err("The agent has no options to choose".into()) } else { Ok(()) }
        }),
];

fn knobs(editor: &Editor) -> &[Knob] {
    editor.features.agent.current().map_or(&[], |a| &a.talk.knobs)
}

/// 今の値の名前。選べるものの中に無ければ、相手の書いた値のまま。
fn value_shown(knob: &Knob) -> String {
    title_of(knob.shown())
}

fn chosen<'a>(ask: &Ask<'a>) -> Option<&'a Knob> {
    knobs(ask.editor).iter().find(|k| ask.args.first() == Some(&k.id))
}

/// 値と、見せる名前。名前で絞り込む。
pub(super) fn labelled<'a>(all: impl Iterator<Item = (&'a str, String)>, typed: &str) -> Vec<Candidate> {
    let mut all: Vec<_> = all.collect();
    let found = matching(all.iter().map(|(_, label)| label.as_str()), typed);
    // 同じ名前のものが 2 つあっても、それぞれの値にする
    let mut take = |label: &str| all.iter().position(|(_, l)| l == label).map(|i| all.remove(i));
    let found = found.iter().filter_map(|c| take(c.label()));
    found.map(|(value, label)| Candidate::labelled(value.to_owned(), label)).collect()
}

fn set(c: &mut Context<'_>) -> CommandResult {
    if !c.editor.features.panels.is_shown(&PANEL) && !c.editor.is_agent_running() {
        return Err(NOT_RUNNING.into());
    }
    let (knob, value) = (c.arg(0).to_owned(), c.arg(1).to_owned());
    c.editor.tell_agent(Wish::Turn { knob, value })
}

impl Editor {
    /// モードラインに出す、モデルと、どこまで尋ねずに働くか。値だけでは何か分からないものは、選ぶときに名前と一緒に見せる。
    pub(crate) fn agent_choices(&self, buffer: crate::model::buffer::BufferId) -> Vec<Choice> {
        // 答えを待っている間は、答え方のほうを見せる
        let agent = self.features.agent.current();
        let agent = agent.filter(|a| a.composer == buffer && !a.talk.is_asking());
        let knobs = agent.map_or(&[][..], |a| &a.talk.knobs);
        let of = |role: Role| knobs.iter().find(move |k| k.role == role);
        let main = of(Role::Model).into_iter().chain(of(Role::Mode));
        main.map(|k| Choice { command: SET_OPTION, text: value_shown(k), is_vital: k.role == Role::Mode })
            .collect()
    }

    /// モードラインに出す、会話の名前。
    pub(crate) fn agent_title(&self, buffer: crate::model::buffer::BufferId) -> Option<String> {
        let agent = self.features.agent.current().filter(|a| a.shown == buffer)?;
        let used = agent.talk.usage.filter(|(_, size)| *size > 0);
        let used = used.map(|(used, size)| format!("  {}%", used.saturating_mul(100) / size));
        let all = self.features.agent.len();
        let place = self.features.agent.place_of(buffer).filter(|_| all > 1);
        let place = place.map(|at| format!("  {at}/{all}")).unwrap_or_default();
        let gap = if agent.title.is_empty() { "" } else { "  " };
        Some(format!("{}{place}{gap}{}{}", agent.name, agent.title, used.unwrap_or_default()))
    }
}
