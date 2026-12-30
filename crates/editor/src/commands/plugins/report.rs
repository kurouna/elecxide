//! ファイルごとの、読んだ結果の一覧。

use style::Face;

use crate::commands::answer;
use crate::editor::Editor;
use crate::model::listing::Page;

const BUFFER: &str = "*Plugin Report*";

/// 1 つのファイルの結果。
#[derive(Debug)]
pub(super) struct Entry {
    pub file: String,
    /// 名乗りと、コマンドごとに足せたか。
    pub result: Result<(String, Vec<Added>), String>,
}

pub(super) type Added = (plugin::Command, Result<(), String>);

impl Entry {
    /// コマンドを 1 つでも足せた。
    pub fn is_loaded(&self) -> bool {
        self.result.as_ref().is_ok_and(|(_, commands)| commands.iter().any(|(_, added)| added.is_ok()))
    }

    pub fn problems(&self) -> Vec<String> {
        match &self.result {
            Err(reason) => vec![format!("{}: {reason}", self.file)],
            Ok((_, commands)) => {
                let failed = commands.iter().filter_map(|(c, added)| Some((c, added.as_ref().err()?)));
                failed.map(|(c, reason)| format!("{}: {}: {reason} (skipped)", self.file, c.name)).collect()
            }
        }
    }
}

impl Editor {
    pub(super) fn report_disabled(&mut self) {
        let mut page = self.head();
        page.line("Plugins are disabled. M-x enable-plugins turns them on.", [], None);
        self.show_listing(BUFFER, answer::LAYER, page);
    }

    pub(super) fn report_reading(&mut self) {
        let mut page = self.head();
        page.line("Reading…", [], None);
        self.show_listing(BUFFER, answer::LAYER, page);
    }

    /// 開いてある一覧を埋める。閉じられていれば、もう用は無い。
    pub(super) fn report_plugins(&mut self, entries: &[Entry], failure: Option<&str>) {
        let mut page = self.head();
        if let Some(reason) = failure {
            page.line(reason, [(0..reason.len(), Face::Removed)], None);
        } else if entries.is_empty() {
            page.line("No plugins here. docs/PLUGINS.md tells how to write one.", [], None);
        }
        for entry in entries {
            match &entry.result {
                Ok((title, commands)) => {
                    let title = if title.is_empty() { String::new() } else { format!("  ({title})") };
                    let mark = if entry.is_loaded() { "[loaded]" } else { "[skipped]" };
                    mark_line(&mut page, mark, Face::String, &format!("{}{title}", entry.file));
                    for (command, added) in commands {
                        let said = match added {
                            Ok(()) => command.description.clone(),
                            Err(reason) => format!("{reason} (skipped)"),
                        };
                        let (line, end) =
                            (format!("    M-x {}  {said}", command.name), 8 + command.name.len());
                        page.line(line.trim_end(), [(8..end, Face::Function)], None);
                    }
                }
                Err(reason) => {
                    mark_line(&mut page, "[error]", Face::Removed, &entry.file);
                    reason.lines().for_each(|line| page.line(&format!("    {line}"), [], None));
                }
            }
            page.line("", [], None);
        }
        if let Some(unknown) = self.keyboard.keymaps.unknown() {
            page.line(&unknown, [], None);
        }
        if self.output(BUFFER).is_some() {
            self.fill_listing(BUFFER, answer::LAYER, page);
        }
    }

    fn head(&self) -> Page {
        let mut page = Page::default();
        page.line(&format!("Plugins folder: {}", self.plugins_dir().display()), [], None);
        page.line("", [], None);
        page
    }
}

fn mark_line(page: &mut Page, mark: &str, face: Face, rest: &str) {
    page.line(&format!("{mark} {rest}"), [(0..mark.len(), face)], None);
}
