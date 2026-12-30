//! 設定の一覧。行の上で値を変え、その場で見た目に出る。項目は設定の表から作る。

use constants::display::SETTING_VALUE_CHARS;
use settings::{SECTIONS, Setting};
use style::Face;

use crate::command::{ArgSpec, CommandResult, CommandSpec, Context, Source};
use crate::commands::panels::panel::{self, Body, ListSpec, PanelSpec};
use crate::commands::{INTERNAL, NONE};
use crate::editor::Editor;
use crate::input::keymap::Layer;
use crate::model::listing::{More, Page, Target, Thing};
use crate::window::windows::Edge;

pub(in crate::commands) const LAYER: Layer = Layer("settings-panel");

#[derive(Debug, Default)]
pub(crate) struct SettingsPanel {
    /// 絞り込む言葉。空なら、すべて見せる。
    filter: String,
    /// 絞り込んで最初に見つかった項目の番号。
    at: Option<usize>,
    version: u64,
}

pub(in crate::commands) const SETTINGS: PanelSpec = PanelSpec {
    name: "settings",
    title: "Settings",
    edge: Edge::Right,
    body: Body::List(ListSpec {
        layer: Some(LAYER),
        stamp: |e| vec![e.features.settings_panel.version, e.settings_version],
        build,
        follow: |e, _| e.features.settings_panel.at,
    }),
};

pub(in crate::commands) const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("open-config", "Show or hide the settings", NONE, |c| panel::toggle(c, &SETTINGS)),
    CommandSpec::new("settings-next-value", "Raise this setting, or go to its next value", INTERNAL, |c| {
        step(c, true)
    }),
    CommandSpec::new(
        "settings-previous-value",
        "Lower this setting, or go to its previous value",
        INTERNAL,
        |c| step(c, false),
    ),
    CommandSpec::new("settings-reset", "Put this setting back to its standard value", INTERNAL, |c| {
        let setting = setting_here(c.editor).ok_or(NOTHING_HERE)?;
        let value = setting.standard();
        c.echo(format!("{} reset to {}", setting.label, setting.show(&value)));
        c.editor.change_setting(setting, value);
        Ok(())
    }),
    CommandSpec::new("settings-filter", "Show only the settings that contain some words", INTERNAL, |c| {
        let words = c.arg(0).to_owned();
        c.editor.filter_settings(&words);
        Ok(())
    })
    .args(&[ArgSpec::new(Source::Text(""), |_| "Filter settings: ".into())
        .initial(|ask| ask.editor.features.settings_panel.filter.clone())
        .preview(Editor::filter_settings)])
    .aborted(|e| e.filter_settings("")),
];

const NOTHING_HERE: &str = "No setting on this line";

fn setting_here(e: &Editor) -> Option<&'static Setting> {
    Some(e.item_here()?.target.get::<SettingRow>()?.0)
}

/// 見出しの上では、開けるか閉じる。
fn step(c: &mut Context<'_>, forward: bool) -> CommandResult {
    let Some(setting) = setting_here(c.editor) else {
        let is_open = c.editor.item_here().and_then(|item| item.is_open()).ok_or(NOTHING_HERE)?;
        if is_open != forward {
            c.editor.toggle_fold();
        }
        return Ok(());
    };
    let value = setting.get(c.editor.settings());
    let next = setting.step(&value, forward).ok_or("Press Enter to type a value")?;
    c.editor.change_setting(setting, next);
    Ok(())
}

/// 設定の行。
#[derive(Debug)]
struct SettingRow(&'static Setting);

impl PartialEq for SettingRow {
    fn eq(&self, other: &Self) -> bool {
        self.0.key == other.0.key
    }
}

impl Thing for SettingRow {
    fn choose(&self, c: &mut Context<'_>, _: bool) -> CommandResult {
        change(c, self.0)
    }
}

/// 切り替えるか、尋ねて変える。
fn change(c: &mut Context<'_>, setting: &'static Setting) -> CommandResult {
    if setting.is_flag() {
        return step(c, true);
    }
    let name = format!("set-{}", setting.command);
    let spec = c.editor.catalog.get(&name).ok_or("No such command")?;
    c.editor.run(spec, None, Vec::new(), c.host);
    Ok(())
}

fn build(e: &mut Editor) -> Page {
    let filter = e.features.settings_panel.filter.to_lowercase();
    let words: Vec<_> = filter.split_whitespace().collect();
    e.features.settings_panel.at = None;
    let mut page = Page::default();
    if !words.is_empty() {
        let note = format!("Filter: {filter}");
        page.line(&note, [(0..note.len(), Face::Prompt)], None);
    }
    for section in SECTIONS {
        let is_found = |s: &Setting| {
            let text = format!("{} {} {} {}", section.title, s.label, s.key, s.doc).to_lowercase();
            words.iter().all(|word| text.contains(word))
        };
        let found: Vec<_> = section.settings.iter().filter(|s| is_found(s)).collect();
        if found.is_empty() {
            continue;
        }
        let target = Target::Section(section.title);
        // 絞り込んでいる間は、閉じた見出しの下も見せる
        let is_open = !words.is_empty() || e.features.panels.is_open(&target, true);
        let more = More { is_open: Some(is_open), ..More::default() };
        page.node(section.title, [(0..section.title.len(), Face::Heading)], target, more);
        if is_open {
            if !words.is_empty() {
                let first = page.next_index();
                e.features.settings_panel.at.get_or_insert(first);
            }
            found.into_iter().for_each(|setting| item(e, &mut page, setting));
        }
    }
    page.or_note("No setting matches. Press / to change the filter")
}

fn item(e: &Editor, page: &mut Page, setting: &'static Setting) {
    let (value, standard) = (setting.get(e.configured()), setting.standard());
    let shown = setting.show(&value);
    let mut short: String = shown.chars().take(SETTING_VALUE_CHARS).collect();
    if short.len() < shown.len() {
        short.push('…');
    }
    let is_standard = value == standard;
    let tail =
        if is_standard { (short, Face::Comment) } else { (format!("{CHANGED}{short}"), Face::Modified) };
    let mut doc = setting.doc.to_owned();
    doc.get_mut(..1).into_iter().for_each(str::make_ascii_uppercase);
    let was = if is_standard { String::new() } else { format!(". Standard: {}", setting.show(&standard)) };
    let more = More { depth: 1, is_open: None, tail: Some(tail), hint: format!("{doc}{was}") };
    page.node(setting.label, [], Target::own(SettingRow(setting)), more);
}

/// 初めの値と違う印。
const CHANGED: &str = "● ";

impl Editor {
    fn filter_settings(&mut self, words: &str) {
        self.features.settings_panel.filter = words.trim().to_owned();
        self.features.settings_panel.version += 1;
        self.features.panels.follow_again(&SETTINGS);
    }
}
