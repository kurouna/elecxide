//! 外から届いた知らせを、受け持つ所へ渡す。

use crate::editor::Editor;
use crate::event::{Effect, HostEvent};
use crate::model::marks::highlight::Highlights;
use crate::outside::host::Host;

impl Editor {
    pub(crate) fn host_event(&mut self, event: HostEvent, host: &mut dyn Host) {
        match event {
            HostEvent::Opened(request, result) => self.file_opened(request, result),
            HostEvent::Saved(request, result) => self.file_saved(request, result, host),
            HostEvent::Renamed(request, result) => self.file_renamed(request, result),
            HostEvent::Highlighted { buffer, seq, language, spans } => {
                if let Some(buffer) = self.buffers.get_mut(buffer).filter(|b| b.language.name == language) {
                    buffer.highlights = Highlights::new(seq, spans);
                }
            }
            HostEvent::Outlined { buffer, seq, symbols } => {
                // 古い版のものなら、新しいものがこの後に届く
                if self.buffers.get(buffer).is_some_and(|b| b.log().seq() == seq) {
                    self.outline_found(buffer, symbols);
                }
            }
            HostEvent::Edits(edits) => {
                let request = edits.request;
                let result = self.apply_edits(edits);
                self.effects.push(Effect::Edited(request, result));
            }
            HostEvent::Reply { request, reply, done } => self.answered(request, reply, done, host),
            HostEvent::Message(message) => self.echo(message),
            HostEvent::Fonts(fonts) => self.env.fonts = fonts,
            HostEvent::InputMethod(label) => self.notes.input_method = label,
            HostEvent::Activated(is_active) => {
                if is_active {
                    self.touched();
                } else {
                    // ほかのウィンドウに移られると、ボタンを離したことが届かない
                    self.keyboard.grab = None;
                    self.note_session();
                    self.note_registers();
                }
            }
            HostEvent::Touched => self.touched(),
            HostEvent::CloseRequested => self.run_afresh("quit", host),
            HostEvent::QuitRequested => self.run_afresh("save-buffers-kill-emacs", host),
        }
    }

    /// 途中のことをやめて、コマンドを始める。
    fn run_afresh(&mut self, command: &str, host: &mut dyn Host) {
        self.abort_minibuffer();
        self.finish_mode();
        self.keyboard.cancel();
        self.run_named(command, Vec::new(), host);
    }

    /// 外で何かが変わったかもしれない。
    pub(crate) fn touched(&mut self) {
        self.doubt_changes();
        self.projects.doubt();
        self.features.tree_moved();
        self.check_files();
    }
}
