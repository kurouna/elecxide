//! 編集器と、裏の仕事と、変換エンジンをつなぐ。UI の種類によらない進行の規則はここにだけある。

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;
use std::time::Duration;

use editor::{
    Chord, Editor, Effect, Environment, Frame, Handled, Host, HostEvent, Input, Key, Keymaps, QUIT_KEY,
    Reply, Store, TextMeasure,
};
use settings::{InputMethod, Settings};
use text::LineEnding;

use crate::highlighter::Highlighter;
use crate::input_method::{Composer, Engine, Mozc, StartEngine};
use crate::search::Stop;
use crate::store;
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
}

/// UI にしかできないこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    ToggleOsInputMethod,
    Quit,
}

type AnyEngine = Box<dyn Engine + Send>;

/// 設定で選んだエンジンの起動のしかた。使えなければ理由。OS の IME を使うなら `None`。
pub type ChooseEngine = Box<dyn FnMut(&Settings, &Paths) -> Result<Option<StartEngine>, String>>;

/// 日本語入力の状態。エンジンは裏で起動する。
enum Conversion {
    /// エンジンは無い。OS の IME を使う。
    Off,
    Starting {
        started: Receiver<io::Result<AnyEngine>>,
        /// 起動の前に使い始めたなら、それから後に頼まれたこと。
        held: Option<Vec<Held>>,
    },
    Ready(Composer<AnyEngine>),
}

/// エンジンの起動を待たせているもの。
enum Held {
    Input(Input),
    Command(String),
}

pub struct Session {
    editor: Editor,
    paths: Paths,
    config_file: PathBuf,
    state_file: PathBuf,
    conversion: Conversion,
    choose_engine: ChooseEngine,
    /// 今のエンジンを選んだときの設定。
    chosen_by: Settings,
    jobs: Worker,
    highlighter: Highlighter,
    events: Receiver<HostEvent>,
    sender: Sender<HostEvent>,
    wake: Wake,
    requests: Vec<Request>,
    /// 走っている仕事と、それを止める印。
    tasks: Vec<(editor::Request, Arc<Stop>)>,
}

impl Session {
    pub fn start(paths: &Paths, files: Vec<PathBuf>, wake: Wake) -> Self {
        Self::with_engine(paths, files, wake, Box::new(Self::engine_of))
    }

    /// 設定で選んだエンジン。
    pub fn engine_of(settings: &Settings, paths: &Paths) -> Result<Option<StartEngine>, String> {
        if settings.input_method != InputMethod::Mozc {
            return Ok(None);
        }
        let helper = settings.mozc_helper.clone().ok_or("Set mozc-helper-path to use Mozc")?;
        let profile = settings.mozc_profile.clone().unwrap_or_else(|| paths.config.join("mozc"));
        Ok(Some(Box::new(move || Ok(Box::new(Mozc::start(&helper, &profile)?)))))
    }

    /// 変換エンジンの選び方を差し替えて始める。
    pub fn with_engine(paths: &Paths, files: Vec<PathBuf>, wake: Wake, choose_engine: ChooseEngine) -> Self {
        let config_file = paths.config.join("config.json");
        let (settings, mut problems) = store::settings(&config_file, &paths.config.join("color-config.json"));

        let env = Environment {
            home: paths.home.clone(),
            current_dir: paths.current.clone(),
            line_ending: LineEnding::detect(platform::LINE_ENDING).unwrap_or(LineEnding::Lf),
            ignore_path_case: platform::IGNORE_PATH_CASE,
            fonts: Vec::new(),
        };
        let keymaps = Keymaps::from_json(DEFAULT_KEYMAP).unwrap_or_else(|e| {
            problems.push(e);
            Keymaps::default()
        });
        let mut editor = Editor::new(settings.clone(), env, keymaps.clone());
        if let Ok(json) = fs::read_to_string(paths.config.join("keybinds.json")) {
            let mut keymaps = keymaps;
            problems.extend(keymaps.apply_user(&json, |name| editor.commands().get(name).is_some()));
            editor.set_keymaps(keymaps);
        }

        let state_file = paths.config.join("state.json");
        let state = fs::read_to_string(&state_file).ok().and_then(|json| serde_json::from_str(&json).ok());
        editor.restore(&state.unwrap_or_default());

        let (sender, events) = channel();
        if !problems.is_empty() {
            let _ = sender.send(HostEvent::Message(problems.join("; ")));
        }
        let mut session = Self {
            jobs: worker::start(sender.clone(), wake.clone()),
            highlighter: Highlighter::start(sender.clone(), wake.clone()),
            sender,
            wake,
            editor,
            paths: paths.clone(),
            config_file,
            state_file,
            conversion: Conversion::Off,
            choose_engine,
            chosen_by: settings,
            events,
            requests: Vec::new(),
            tasks: Vec::new(),
        };
        session.start_engine();
        for file in files {
            session.editor.open(paths.current.join(file));
        }
        for effect in session.editor.take_effects() {
            session.run_effect(effect);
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
        matches!(&self.conversion, Conversion::Ready(composer) if composer.is_on())
    }

    /// OS の IME を使ってよいか。
    pub fn accepts_os_input_method(&self) -> bool {
        self.editor.accepts_text() && !self.is_composer_on()
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// 終える前に呼ぶ。頼んだ書き込みと、変換エンジンの学習が終わるのを待つ。
    pub fn shut_down(&mut self) {
        self.tasks.iter().for_each(|(_, stop)| stop.store(true, Relaxed));
        self.jobs.finish();
        self.conversion = Conversion::Off;
    }

    /// 入力を 1 つ処理する。`Handled::No` なら、UI は続けて `Input::Text` を渡す。
    pub fn handle(&mut self, input: Input, host: &mut dyn Host) -> Handled {
        if let Conversion::Starting { held: Some(held), .. } = &mut self.conversion {
            match input {
                Input::Key(chord) if chord == QUIT_KEY => {
                    self.hold(false);
                    self.tell("Quit", host);
                    return Handled::Yes;
                }
                // 見え方だけを変えるものと、裏の仕事の返事は追い越してよい。残りは、足したときに漏れないよう、すべて待たせる
                Input::Resize { .. } | Input::Scroll { .. } | Input::ScrollTo { .. } => {}
                Input::Host(ref event) if !matches!(event, HostEvent::CloseRequested) => {}
                input => {
                    held.push(Held::Input(input));
                    return Handled::Yes;
                }
            }
        }
        let mut handled = Handled::Yes;
        match self.compose(&input) {
            Ok((inputs, pass)) => {
                for input in inputs {
                    let _ = self.editor.handle(input, host);
                }
                if pass {
                    handled = self.editor.handle(input, host);
                }
            }
            Err(reason) => {
                self.conversion = Conversion::Off;
                let _ = self.editor.handle(Input::Preedit(editor::Preedit::default()), host);
                handled = self.editor.handle(input, host);
                self.tell(format!("{reason}; using the system input method"), host);
            }
        }
        // 使わなかったキーの後には文字が続く。後始末は、その 1 度で済ませる
        if handled == Handled::Yes {
            self.finish(host);
        }
        handled
    }

    /// 名前でコマンドを実行する。
    pub fn handle_command(&mut self, name: &str, host: &mut dyn Host) {
        if let Conversion::Starting { held: Some(held), .. } = &mut self.conversion {
            return held.push(Held::Command(name.to_owned()));
        }
        self.editor.execute(name, None, Vec::new(), host);
        self.finish(host);
    }

    /// 裏の仕事の返事を取り込む。`wake` の後に呼ぶ。
    pub fn poll(&mut self, host: &mut dyn Host) {
        self.receive_engine(host);
        while let Ok(event) = self.events.try_recv() {
            let _ = self.editor.handle(Input::Host(event), host);
            self.run_effects(host);
        }
        self.finish(host);
    }

    /// 変換エンジンに見せる。先に編集器へ渡す入力と、元の入力も渡すかを返す。
    fn compose(&mut self, input: &Input) -> io::Result<(Vec<Input>, bool)> {
        let Conversion::Ready(composer) = &mut self.conversion else { return Ok((Vec::new(), true)) };
        match input {
            Input::Key(chord) if self.editor.accepts_text() => {
                let routed = composer.key(*chord)?;
                Ok((routed.inputs, routed.pass))
            }
            Input::Click { .. }
            | Input::Press { .. }
            | Input::Drop { .. }
            | Input::Host(HostEvent::CloseRequested) => Ok((composer.commit()?, true)),
            _ => Ok((Vec::new(), true)),
        }
    }

    fn finish(&mut self, host: &mut dyn Host) {
        self.run_effects(host);
        self.follow_settings(host);
        self.highlighter.refresh(&self.editor, host);
    }

    /// 変換エンジンの設定が変わっていれば、入れ替える。
    fn follow_settings(&mut self, host: &mut dyn Host) {
        let (old, new) = (&self.chosen_by, self.editor.configured());
        if old == new {
            return;
        }
        let engine = |s: &Settings| (s.input_method, s.mozc_helper.clone(), s.mozc_profile.clone());
        let is_same = engine(old) == engine(new);
        self.chosen_by = new.clone();
        if is_same {
            return;
        }
        if let Conversion::Ready(composer) = &mut self.conversion {
            // 変換の途中なら、そこまでを残す
            for input in composer.commit().unwrap_or_default() {
                let _ = self.editor.handle(input, host);
            }
        }
        self.start_engine();
    }

    /// 設定で選んだエンジンを起動する。前のものは、学習を書き終えてから入れ替わる。
    fn start_engine(&mut self) {
        let old = std::mem::replace(&mut self.conversion, Conversion::Off);
        match (self.choose_engine)(&self.chosen_by, &self.paths) {
            Ok(Some(start)) => self.conversion = begin(start, old, self.wake.clone()),
            Ok(None) => _ = thread::spawn(move || drop(old)),
            Err(reason) => {
                let _ = self.sender.send(HostEvent::Message(reason));
                (self.wake)();
            }
        }
    }

    /// 頼みごとを、頼まれた順に行う。
    fn run_effects(&mut self, host: &mut dyn Host) {
        for effect in self.editor.take_effects() {
            match effect {
                Effect::ToggleInputMethod { typed } => {
                    self.toggle_input_method(host);
                    typed.into_iter().for_each(|input| self.feed(input, host));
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
            Effect::List { request, dir } => Job::List(request, dir),
            Effect::Remember { store, key, value } => {
                let path = match store {
                    Store::Settings => &self.config_file,
                    Store::State => &self.state_file,
                };
                Job::Remember { path: path.clone(), key, value }
            }
            Effect::Start(request, task) => {
                let stop = Arc::new(Stop::new(false));
                // 終わった仕事は、もう誰も止めるのを見ていない
                self.tasks.retain(|(_, stop)| Arc::strong_count(stop) > 1);
                self.tasks.push((request, stop.clone()));
                Job::Start { request, task, stop }
            }
            Effect::Cancel(request) => {
                let running = self.tasks.iter().filter(|(r, _)| *r == request);
                return running.for_each(|(_, stop)| stop.store(true, Relaxed));
            }
            Effect::Timer { request, after } => {
                return self.start_timer(request, after);
            }
            Effect::Quit => {
                return self.requests.push(Request::Quit);
            }
            // 拡張を動かす仕組みは、拡張を登録する部品がここに足す
            Effect::Invoke(_) => return,
            // `run_effects` が受ける
            Effect::ToggleInputMethod { .. } => return,
        };
        self.jobs.send(job);
    }

    fn start_timer(&self, request: editor::Request, after: Duration) {
        let (sender, wake) = (self.sender.clone(), self.wake.clone());
        thread::spawn(move || {
            thread::sleep(after);
            if sender.send(HostEvent::Reply { request, reply: Reply::Elapsed, done: true }).is_ok() {
                wake();
            }
        });
    }

    fn toggle_input_method(&mut self, host: &mut dyn Host) {
        let toggled = match &mut self.conversion {
            Conversion::Off => return self.requests.push(Request::ToggleOsInputMethod),
            Conversion::Starting { .. } => {
                self.hold(true);
                return self.tell("Starting the input method… (C-g to cancel)", host);
            }
            Conversion::Ready(composer) => composer.toggle(),
        };
        match toggled {
            Ok(inputs) => {
                for input in inputs {
                    let _ = self.editor.handle(input, host);
                }
            }
            Err(e) => {
                self.conversion = Conversion::Off;
                self.tell(format!("{e}; using the system input method"), host);
            }
        }
    }

    /// エンジンの起動を待つ間、入力を溜めるか。やめれば、溜めた分も捨てる。
    fn hold(&mut self, on: bool) {
        if let Conversion::Starting { held, .. } = &mut self.conversion {
            *held = on.then(Vec::new);
        }
    }

    /// 起動を終えたエンジンを受け取り、待たせていた入力を流す。
    fn receive_engine(&mut self, host: &mut dyn Host) {
        let Conversion::Starting { started, held } = &mut self.conversion else { return };
        let started = match started.try_recv() {
            Ok(started) => started,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(io::ErrorKind::BrokenPipe.into()),
        };
        let held = held.take();
        self.conversion = match started {
            Ok(engine) => Conversion::Ready(Composer::new(engine)),
            Err(e) => {
                self.tell(format!("Input method: {e}; using the system input method"), host);
                Conversion::Off
            }
        };
        let Some(held) = held else { return };
        self.toggle_input_method(host);
        for held in held {
            match held {
                Held::Input(input) => self.feed(input, host),
                Held::Command(name) => self.handle_command(&name, host),
            }
        }
    }

    /// 待たせていた入力を流す。文字は、打った時と同じにキーとして変換エンジンに見せる。
    fn feed(&mut self, input: Input, host: &mut dyn Host) {
        let key = match &input {
            Input::Key(chord) => Some(*chord),
            Input::Text(s) => s.parse().ok().filter(char::is_ascii).map(|c| Chord::plain(Key::Char(c))),
            _ => None,
        };
        let Some(chord) = key else {
            let _ = self.handle(input, host);
            return;
        };
        if self.handle(Input::Key(chord), host) == Handled::No
            && let Some(c) = chord.printable()
        {
            let _ = self.handle(Input::Text(c.into()), host);
        }
    }

    fn tell(&mut self, message: impl Into<String>, host: &mut dyn Host) {
        let _ = self.editor.handle(Input::Host(HostEvent::Message(message.into())), host);
    }
}

fn begin(start: StartEngine, old: Conversion, wake: Wake) -> Conversion {
    let (sender, started) = channel();
    thread::spawn(move || {
        drop(old);
        if sender.send(start()).is_ok() {
            wake();
        }
    });
    Conversion::Starting { started, held: None }
}
