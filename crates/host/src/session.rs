//! 編集器と、裏の仕事と、変換エンジンをつなぐ。UI の種類によらない進行の規則はここにだけある。

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

use constants::files::{COLOR_CONFIG, CONFIG, EXIT_TIMEOUT, KEYBINDS};
use constants::input_method::{JAPANESE, LATIN, OS_KEEPS};
use editor::{
    Chord, Editor, Effect, Environment, FileDialog, Frame, Handled, Host, HostEvent, Input, Key, Keymaps,
    QUIT_KEY, Reply, Store, TextMeasure,
};
use settings::InputMethod;
use text::LineEnding;

use crate::analyst::Analyst;
use crate::bundled::Helpers;
use crate::disk::store;
use crate::input_method::conversion::{ChooseEngine, Conversion, Said};
use crate::input_method::engines::engine_of;
use crate::placement::Placement;
use crate::process::control::Control;
use crate::timers::Timers;
use crate::watcher::Watcher;
use crate::worker::running::Running;
use crate::worker::{self, Job, Worker};

/// 裏の仕事が終わったことを UI に知らせる。どのスレッドからも呼ばれる。
pub type Wake = Arc<dyn Fn() + Send + Sync>;

const DEFAULT_KEYMAP: &str = include_str!("../../../assets/keymaps/default.json");

/// 使うフォルダ。試験では一時フォルダを渡す。
#[derive(Clone, Debug)]
pub struct Paths {
    pub config: PathBuf,
    pub home: PathBuf,
    pub current: PathBuf,
    /// `platform::INTERRUPT` の約束を守る、自分の実行ファイル。無ければ、`Ctrl+C` の代わりに終わらせる。
    pub program: Option<PathBuf>,
    /// 同梱している、変換エンジンの helper。
    pub helpers: Helpers,
}

impl Paths {
    pub fn helper(&self, method: InputMethod) -> Option<&Path> {
        self.helpers.iter().find(|(of, _)| *of == method).map(|(_, path)| path.as_path())
    }
}

/// UI にしかできないこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    ToggleOsInputMethod,
    /// 変換中の文字は、もう本文に入れた。OS の IME に捨てさせる。
    DropOsComposition,
    /// OS の標準のもので開く。
    Browse(String),
    /// ファイルを選ぶ画面を出す。閉じたら `HostEvent::Reply` で返す。
    Choose(editor::Request, FileDialog),
    /// 動いたまま、ウィンドウを隠す。
    Hide,
    /// 別のアプリを使っている人に、気付いてもらう。
    Notify(String),
    Quit,
}

/// `state.json` の中の、ウィンドウの場所の名前。
const WINDOW: &str = "window";
/// `state.json` の中の、隠しても動いていると知らせたかの名前。
const TOLD_HIDDEN: &str = "toldHidden";

pub struct Session {
    editor: Editor,
    config_file: PathBuf,
    /// 始まるときに読めなければ `None` で、何も書かない。
    state_file: Option<PathBuf>,
    conversion: Conversion,
    /// ファイルを開き終わるか、変換エンジンが起動するまで待たせているもの。待つ理由が何でも、この 1 列に順に並ぶ。
    /// キーには、打ったままの文字 (Caps Lock も効いたもの) を添える。
    held: VecDeque<(Input, Option<char>)>,
    /// OS に任せたキー。文字になって後から届く。
    awaited: Option<Awaited>,
    /// 続いて届く文字の後に出す知らせ。
    late: Option<String>,
    jobs: Worker,
    timers: Timers,
    watcher: Watcher,
    analyst: Analyst,
    events: Receiver<HostEvent>,
    requests: Vec<Request>,
    /// OS の IME で日本語が打てる状態か。IME が無ければ `None`。
    os_input_method: Option<bool>,
    /// 前に覚えた、ウィンドウの場所。
    placement: Option<Placement>,
    /// 隠しても動いていることを、もう知らせたか。
    told_hidden: bool,
    /// 編集器に知らせた、日本語入力の状態。
    input_method: Option<&'static str>,
    tasks: Running,
    /// 始まるときに見つかった、まだ伝えていないこと。
    problems: Option<String>,
}

impl Session {
    pub fn start(paths: &Paths, files: Vec<PathBuf>, wake: Wake) -> Self {
        Self::with_engine(paths, files, wake, Box::new(engine_of))
    }

    /// 変換エンジンの選び方を差し替えて始める。
    pub fn with_engine(paths: &Paths, files: Vec<PathBuf>, wake: Wake, choose_engine: ChooseEngine) -> Self {
        let _ = crate::uptime();
        let config_file = paths.config.join(CONFIG);
        let (settings, mut problems) = store::settings(&config_file, &paths.config.join(COLOR_CONFIG));

        let env = Environment {
            home: paths.home.clone(),
            current_dir: paths.current.clone(),
            config_dir: paths.config.clone(),
            mozc: paths.helper(InputMethod::Mozc).map(Path::to_owned),
            notices: paths.program.as_deref().and_then(crate::bundled::notices),
            has_tray: platform::HAS_TRAY,
            line_ending: LineEnding::detect(platform::LINE_ENDING).unwrap_or(LineEnding::Lf),
            ignore_path_case: platform::IGNORE_PATH_CASE,
            fonts: Vec::new(),
        };
        let keymaps = Keymaps::from_json(DEFAULT_KEYMAP).unwrap_or_else(|e| {
            problems.push(e);
            Keymaps::default()
        });
        let mut editor = Editor::new(settings.clone(), env, keymaps.clone());
        match store::written_by_user(&paths.config.join(KEYBINDS)) {
            Ok(None) => {}
            Ok(Some(json)) => {
                let mut keymaps = keymaps;
                problems.extend(keymaps.apply_user(&json, |name| editor.commands().get(name).is_some()));
                // プラグインを読むなら、足すコマンドが分かってから編集器が知らせる
                if !settings.enable_plugins {
                    problems.extend(keymaps.unknown());
                }
                editor.set_keymaps(keymaps);
            }
            Err(problem) => problems.push(problem),
        }

        let state_file = paths.config.join("state.json");
        let (state, problem) = store::state(&state_file);
        problems.extend(problem);
        let state_file = state.is_some().then_some(state_file);
        let state = state.unwrap_or_default();
        editor.restore(&state);
        if files.is_empty() {
            editor.restore_session(&state);
            editor.show_startup();
        }

        let conversion = Conversion::start(choose_engine, &settings, paths, wake.clone());
        let (sender, events) = channel();
        let (rung, wake_up) = (sender.clone(), wake.clone());
        let timers = Timers::start(move |request| {
            let event = HostEvent::Reply { request, reply: Reply::Elapsed, done: true };
            let is_heard = rung.send(event).is_ok();
            wake_up();
            is_heard
        });
        let (touched, wake_up) = (sender.clone(), wake.clone());
        let watcher = Watcher::start(move || {
            let is_heard = touched.send(HostEvent::Touched).is_ok();
            wake_up();
            is_heard
        });
        let mut session = Self {
            timers,
            watcher,
            jobs: worker::start(sender.clone(), wake.clone(), paths.program.clone()),
            analyst: Analyst::start(sender.clone(), wake.clone()),
            editor,
            config_file,
            state_file,
            conversion,
            placement: state.get(WINDOW).and_then(Placement::read),
            told_hidden: state.contains_key(TOLD_HIDDEN),
            held: VecDeque::new(),
            awaited: None,
            late: None,
            events,
            requests: Vec::new(),
            os_input_method: None,
            input_method: None,
            tasks: Running::default(),
            problems: Some(problems.join("; ")).filter(|all| !all.is_empty()),
        };
        for file in files {
            session.editor.open(editor::join(&paths.current, &file));
        }
        for effect in session.editor.take_effects() {
            session.run_effect(effect);
        }
        if session.problems.is_some() {
            // 伝えるのは `poll`。ほかに起こすものがあるとは限らない
            wake();
        }
        session
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    pub fn frame(&self, measure: &dyn TextMeasure) -> Frame {
        self.editor.frame(measure)
    }

    /// 自前の変換エンジンで日本語を打っているか。
    pub fn is_composer_on(&self) -> bool {
        self.conversion.is_on()
    }

    /// OS の IME を使ってよいか。自前のエンジンを選んでいれば、入れていない間も使わない。
    pub fn accepts_os_input_method(&self) -> bool {
        self.editor.accepts_text() && self.conversion.is_off()
    }

    /// OS の IME が切り替わった。
    pub fn os_input_method_changed(&mut self, state: Option<bool>, host: &mut dyn Host) {
        self.os_input_method = state;
        self.report_input_method(host);
    }

    /// OS の IME を、こちらからは切り替えられなかった。ほかの知らせがあれば、そちらを残す。
    pub fn os_input_method_stays(&mut self, host: &mut dyn Host) {
        if self.editor.message().is_none() {
            let _ = self.editor.handle(Input::Host(HostEvent::Message(OS_KEEPS.into())), host);
        }
    }

    fn report_input_method(&mut self, host: &mut dyn Host) {
        let is_japanese =
            if self.conversion.is_off() { self.os_input_method } else { Some(self.is_composer_on()) };
        let label = is_japanese.map(|on| if on { JAPANESE } else { LATIN });
        if label != self.input_method {
            self.input_method = label;
            let event = HostEvent::InputMethod(label.map(str::to_owned));
            let _ = self.editor.handle(Input::Host(event), host);
        }
    }

    pub fn placement(&self) -> Option<&Placement> {
        self.placement.as_ref()
    }

    /// ウィンドウの場所を、変わっていれば覚える。
    pub fn remember_placement(&mut self, placement: Placement) {
        if self.placement.as_ref() != Some(&placement) {
            self.run_effect(Effect::Remember { store: Store::State, key: WINDOW, value: placement.write() });
            self.placement = Some(placement);
        }
    }

    /// 隠しても動いていることを、これから知らせるべきか。真を返すのは 1 度だけで、次に起動しても覚えている。
    pub fn should_tell_hidden(&mut self) -> bool {
        let is_first = !std::mem::replace(&mut self.told_hidden, true);
        if is_first {
            self.run_effect(Effect::Remember { store: Store::State, key: TOLD_HIDDEN, value: true.into() });
        }
        is_first
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// 終える前に呼ぶ。頼んだ書き込み、動かしている子の後始末、変換エンジンの学習が終わるのを待つ。
    ///
    /// 上限までに終わらなかったものがあれば `false`。もう 1 度呼べば、続きを待つ。
    #[must_use]
    pub fn shut_down(&mut self) -> bool {
        self.tasks.stop();
        let is_written = self.jobs.finish();
        // 待たずに終わると、子の起こしたものが残る OS がある
        let limit = Instant::now() + EXIT_TIMEOUT;
        let is_clear = self.tasks.wait(limit);
        let is_learned = self.conversion.shut_down();
        is_written && is_clear && is_learned
    }

    /// 入力を 1 つ処理する。`Handled::No` なら、UI は続けて `Input::Text` を渡す。
    pub fn handle(&mut self, input: Input, host: &mut dyn Host) -> Handled {
        self.take(input, None, host)
    }

    /// キーを 1 つ処理する。`typed` は、本文に入るならこれ、という文字。
    pub fn key(&mut self, chord: Chord, typed: Option<char>, host: &mut dyn Host) -> Handled {
        self.take(Input::Key(chord), typed, host)
    }

    fn take(&mut self, input: Input, typed: Option<char>, host: &mut dyn Host) -> Handled {
        let awaited = match &input {
            Input::Text(s) => self.awaited.take().filter(|awaited| is_typed_by(awaited.chord, s)),
            // 次のキーか変換が始まったら、前のキーの文字はもう来ない。ほかのものは、間に挟まっただけ
            Input::Key(_) => {
                self.awaited = None;
                None
            }
            Input::Preedit(preedit) if !preedit.text.is_empty() => {
                self.awaited = None;
                None
            }
            _ => None,
        };
        if let (Input::Text(s), Some(awaited)) = (&input, awaited) {
            // 答えにすると、見ていない問いに答えることになる
            if awaited.is_late && self.editor.question().is_some() {
                return Handled::Yes;
            }
            if !awaited.is_read {
                let typed = s.chars().next();
                self.take_awaited(awaited, typed, host);
                return Handled::Yes;
            }
        }
        let key = match input {
            Input::Key(chord) if chord.printable().is_some() => Some(chord),
            _ => None,
        };
        if !self.is_waiting() || self.may_overtake(&input) {
            let handled = self.process(input, host);
            if let Some(chord) = key.filter(|_| handled == Handled::No) {
                self.awaited = Some(Awaited { chord, is_read: true, is_late: false, followers: 0 });
            }
            self.release(host);
            return handled;
        }
        match input {
            Input::Key(QUIT_KEY) => self.give_up(host),
            // OS の IME を通った文字が、後から届く
            Input::Key(chord) if self.conversion.is_off() && key.is_some() => {
                self.awaited = Some(Awaited { chord, is_read: false, is_late: false, followers: 0 });
                return Handled::No;
            }
            input => self.hold(input, typed),
        }
        Handled::Yes
    }

    /// 変換されずに文字が届いたキーを、打った時の順で処理する。キーとして読むときは、Caps Lock の効いていない方。
    fn take_awaited(&mut self, awaited: Awaited, typed: Option<char>, host: &mut dyn Host) {
        let key = Input::Key(awaited.chord);
        if !self.is_waiting() || self.is_answering() {
            self.type_again(key, typed, host);
            self.release(host);
        } else {
            let at = self.held.len().saturating_sub(awaited.followers);
            self.held.insert(at, (key, typed));
            self.editor.note_held(true);
        }
    }

    /// 裏の仕事の返事を取り込む。`wake` の後に呼ぶ。何も届いていなければ偽を返すので、描き直さなくてよい。
    pub fn poll(&mut self, host: &mut dyn Host) -> bool {
        let received = self.conversion.receive();
        let mut has_news = received.is_some();
        self.apply(received.unwrap_or_default(), host);
        while let Ok(event) = self.events.try_recv() {
            has_news = true;
            let _ = self.hear(Input::Host(event), host);
            self.run_effects(host);
        }
        has_news |= self.tell_problems(host);
        if has_news {
            self.finish(host);
            self.release(host);
        }
        has_news
    }

    /// 起動したときに見つかったことを伝える。開き終わる前に伝えると、ファイルを開いた知らせに埋もれる。
    fn tell_problems(&mut self, host: &mut dyn Host) -> bool {
        let Some(problems) = self.problems.take_if(|_| !self.editor.is_opening()) else { return false };
        let _ = self.hear(Input::Host(HostEvent::Message(problems)), host);
        true
    }

    // --- 待たせる ---

    /// 今の入力が、まだ起きていないことの後に来るはずのものか。
    fn is_waiting(&self) -> bool {
        self.editor.is_waiting() || self.conversion.is_awaited()
    }

    /// 待たせずに処理してよいもの。残りは、入力の種類を足したときに漏れないよう、すべて待たせる。
    fn may_overtake(&self, input: &Input) -> bool {
        match input {
            // 打った文字があれば、それを入れてから未保存かを確かめる
            Input::Host(HostEvent::CloseRequested | HostEvent::QuitRequested) => self.held.is_empty(),
            Input::Host(_) | Input::Resize { .. } | Input::Scroll { .. } | Input::ScrollTo { .. } => true,
            _ => self.is_answering(),
        }
    }

    /// 開き終わるのを待つ間に出た問いに、答えているところか。問いを見て打ったものなので、開き終わるのとは関係が無い。
    /// 先に打って待っているものは、その問いを見ずに打ったものなので、答えにしない。
    fn is_answering(&self) -> bool {
        self.held.is_empty() && self.editor.prompt().is_some() && !self.conversion.is_awaited()
    }

    fn hold(&mut self, held: Input, typed: Option<char>) {
        self.held.push_back((held, typed));
        if let Some(awaited) = &mut self.awaited {
            awaited.followers += 1;
        }
        self.editor.note_held(true);
    }

    /// 待つのをやめ、待たせていた分を捨てる。
    fn give_up(&mut self, host: &mut dyn Host) {
        self.held.clear();
        self.editor.note_held(false);
        self.conversion.give_up();
        self.editor.stop_waiting();
        self.tell_problems(host);
        self.finish(host);
    }

    /// 待つ理由が無くなったら、待たせていた分を順に流す。
    fn release(&mut self, host: &mut dyn Host) {
        while !self.is_waiting()
            && let Some((held, typed)) = self.held.pop_front()
        {
            self.editor.note_held(!self.held.is_empty());
            self.type_again(held, typed, host);
        }
    }

    /// 文字は、打った時と同じにキーとして扱う。待つ間に OS が文字にしていても、割り当てのあるキーかもしれない。
    fn type_again(&mut self, input: Input, typed: Option<char>, host: &mut dyn Host) {
        let key = match &input {
            Input::Key(chord) => Some(*chord),
            Input::Text(s) => s.parse().ok().map(|c| Chord::plain(Key::Char(c))),
            _ => None,
        };
        let Some(chord) = key else {
            let _ = self.process(input, host);
            return;
        };
        if self.process(Input::Key(chord), host) == Handled::No
            && let Some(c) = chord.printable()
        {
            let c = typed.filter(|_| self.editor.takes_text()).unwrap_or(c);
            let _ = self.process(Input::Text(c.into()), host);
        }
    }

    // --- 処理する ---

    fn process(&mut self, input: Input, host: &mut dyn Host) -> Handled {
        let (mut said, pass) = self.conversion.compose(&input, &self.editor);
        // 知らせは、元の入力と、それに続く文字に消されないよう、後で出す
        let message = said.message.take().or(self.late.take());
        self.apply(said, host);
        let handled = match input {
            _ if !pass => Handled::Yes,
            input if is_typed(&input) => self.editor.handle(input, host),
            input => self.hear(input, host),
        };
        // 使わなかったキーの後には文字が続く。後始末は、その 1 度で済ませる
        if handled == Handled::Yes {
            self.apply(Said { message, ..Said::default() }, host);
            self.finish(host);
        } else {
            self.late = message;
        }
        handled
    }

    /// 打鍵のほかのものを渡す。それで問いが出たら、その前に打ったものは、問いを見ずに打ったものなので、捨てる。
    fn hear(&mut self, input: Input, host: &mut dyn Host) -> Handled {
        let before = self.editor.question().map(str::to_owned);
        let handled = self.editor.handle(input, host);
        if self.editor.question().is_some_and(|now| before.as_deref() != Some(now)) {
            if let Some(awaited) = &mut self.awaited {
                awaited.is_late = true;
            }
            self.held.retain(|(held, _)| !is_typed(held));
            self.editor.note_held(!self.held.is_empty());
        }
        handled
    }

    fn apply(&mut self, said: Said, host: &mut dyn Host) {
        let message = said.message.map(|m| Input::Host(HostEvent::Message(m)));
        for input in said.inputs.into_iter().chain(message) {
            let _ = self.editor.handle(input, host);
        }
        if said.toggles_os {
            self.requests.push(Request::ToggleOsInputMethod);
        }
        if said.drops_os {
            self.requests.push(Request::DropOsComposition);
        }
    }

    fn finish(&mut self, host: &mut dyn Host) {
        self.run_effects(host);
        let said = self.conversion.follow(self.editor.configured());
        self.apply(said, host);
        self.report_input_method(host);
        self.analyst.refresh(&self.editor, host);
    }

    /// 頼みごとを、頼まれた順に行う。
    fn run_effects(&mut self, host: &mut dyn Host) {
        for effect in self.editor.take_effects() {
            match effect {
                Effect::ToggleInputMethod => {
                    let said = self.conversion.toggle();
                    self.apply(said, host);
                }
                Effect::RestartInputMethod => {
                    let said = self.conversion.restart();
                    self.apply(said, host);
                }
                Effect::ReloadInputMethod => {
                    let said = self.conversion.reload();
                    self.apply(said, host);
                }
                Effect::Reconvert(text) => {
                    let said = self.conversion.reconvert(&text);
                    self.apply(said, host);
                }
                Effect::UndoCommit(text) => {
                    let said = self.conversion.undo_commit(&text);
                    self.apply(said, host);
                }
                effect => self.run_effect(effect),
            }
        }
    }

    /// 裏の仕事と UI に渡す。
    fn run_effect(&mut self, effect: Effect) {
        let job = match effect {
            Effect::Open { request, path } => Job::Open(request, path),
            Effect::Save(request, save) => Job::Save(request, save),
            Effect::Rename { request, from, to } => Job::Rename { request, from, to },
            Effect::Remember { store, key, value } => {
                let path = match store {
                    Store::Settings => Some(&self.config_file),
                    Store::State => self.state_file.as_ref(),
                };
                let Some(path) = path.cloned() else { return };
                Job::Remember { path, store, key, value }
            }
            Effect::Include { key, item } => Job::Include { path: self.config_file.clone(), key, item },
            Effect::Start(request, task) => {
                let (control, after) = self.tasks.add(request, &task);
                Job::Start { request, task, control, after }
            }
            Effect::Cancel(request) => {
                self.timers.cancel(request);
                return self.tasks.of(request).for_each(Control::stop);
            }
            Effect::Tell(request, order) => {
                return self.tasks.of(request).for_each(|control| control.tell(order.clone()));
            }
            Effect::Timer { request, after } => {
                return self.timers.set(request, after);
            }
            Effect::Choose(request, choice) => return self.requests.push(Request::Choose(request, choice)),
            Effect::Browse(address) => return self.requests.push(Request::Browse(address)),
            Effect::Watch(dirs) => {
                return self.watcher.watch(dirs);
            }
            Effect::Notify { who, what } => {
                return self.requests.push(Request::Notify(format!("{who} {what}")));
            }
            Effect::Hide => return self.requests.push(Request::Hide),
            Effect::Quit => {
                return self.requests.push(Request::Quit);
            }
            // 編集を頼んだ部品が、できたら自分で聞く
            Effect::Edited(..) => return,
            // `run_effects` が受ける
            Effect::ToggleInputMethod
            | Effect::RestartInputMethod
            | Effect::ReloadInputMethod
            | Effect::Reconvert(_)
            | Effect::UndoCommit(_) => return,
        };
        self.jobs.send(job);
    }
}

/// OS に任せ、文字になって届くのを待っているキー。
#[derive(Clone, Copy)]
struct Awaited {
    chord: Chord,
    /// キーとしては、もう読んだ。後は、文字を入れるだけ。
    is_read: bool,
    /// 打った後に、打鍵のほかのもので問いが出た。
    is_late: bool,
    /// 打った後に、待つ列に入ったものの数。
    followers: usize,
}

/// キーボードから来たものか。
fn is_typed(input: &Input) -> bool {
    matches!(input, Input::Key(_) | Input::Text(_) | Input::Preedit(_))
}

/// `text` は、`chord` を打っただけの文字か。大小は Caps Lock で変わる。
fn is_typed_by(chord: Chord, text: &str) -> bool {
    chord.printable().is_some_and(|c| c.to_lowercase().eq(text.chars().flat_map(char::to_lowercase)))
}
