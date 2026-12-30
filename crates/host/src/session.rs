//! 編集器と、裏の仕事と、変換エンジンをつなぐ。UI の種類によらない進行の規則はここにだけある。

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

use editor::{
    Editor, Effect, Environment, Frame, Handled, Host, HostEvent, Input, Keymaps, Store, TextMeasure,
};
use text::LineEnding;

use crate::highlighter::Highlighter;
use crate::input_method::{Composer, Mozc};
use crate::search::Stop;
use crate::settings::{InputMethod, Settings};
use crate::theme::Theme;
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

/// 変換エンジンの状態。起動は裏で行い、使い始めるときに受け取る。
enum Engine {
    Off,
    Starting(Receiver<io::Result<Mozc>>),
    Ready(Box<Composer<Mozc>>),
}

pub struct Session {
    editor: Editor,
    settings: Settings,
    theme: Theme,
    config_file: PathBuf,
    state_file: PathBuf,
    engine: Engine,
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
        let config_file = paths.config.join("config.json");
        let mut problems = Vec::new();
        let settings = match fs::read_to_string(&config_file) {
            Ok(json) => {
                let (settings, found) = Settings::parse(&json);
                problems.extend(found);
                settings
            }
            Err(_) => Settings::default(),
        };
        let (theme, problem) = Theme::named(&settings.theme);
        problems.extend(problem);

        let env = Environment {
            home: paths.home.clone(),
            current_dir: paths.current.clone(),
            line_ending: LineEnding::detect(platform::LINE_ENDING).unwrap_or(LineEnding::Lf),
            ignore_path_case: platform::IGNORE_PATH_CASE,
        };
        let keymaps = Keymaps::from_json(DEFAULT_KEYMAP).unwrap_or_else(|e| {
            problems.push(e);
            Keymaps::default()
        });
        let mut editor = Editor::new(settings.options.clone(), env, keymaps.clone());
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
        let engine = start_engine(&settings, paths);
        let mut session = Self {
            jobs: worker::start(sender.clone(), wake.clone()),
            highlighter: Highlighter::start(sender.clone(), wake.clone()),
            sender,
            wake,
            editor,
            settings,
            theme,
            config_file,
            state_file,
            engine,
            events,
            requests: Vec::new(),
            tasks: Vec::new(),
        };
        for file in files {
            session.editor.open(paths.current.join(file));
        }
        session.run_effects();
        session
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    pub fn frame(&self, measure: &dyn TextMeasure) -> Frame {
        self.editor.frame(measure)
    }

    /// 自前の変換エンジンで日本語を打っているか。
    pub fn is_composer_on(&self) -> bool {
        matches!(&self.engine, Engine::Ready(composer) if composer.is_on())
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
        self.engine = Engine::Off;
    }

    /// 入力を 1 つ処理する。`Handled::No` なら、UI は続けて `Input::Text` を渡す。
    pub fn handle(&mut self, input: Input, host: &mut dyn Host) -> Handled {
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
                self.engine = Engine::Off;
                let _ = self.editor.handle(Input::Preedit(editor::Preedit::default()), host);
                handled = self.editor.handle(input, host);
                self.tell(format!("{reason}; using the system input method"), host);
            }
        }
        self.finish(host);
        handled
    }

    /// 名前でコマンドを実行する。
    pub fn handle_command(&mut self, name: &str, host: &mut dyn Host) {
        self.editor.execute(name, None, Vec::new(), host);
        self.finish(host);
    }

    /// 裏の仕事の返事を取り込む。`wake` の後に呼ぶ。
    pub fn poll(&mut self, host: &mut dyn Host) {
        while let Ok(event) = self.events.try_recv() {
            let _ = self.editor.handle(Input::Host(event), host);
            self.run_effects();
        }
        self.finish(host);
    }

    /// 変換エンジンに見せる。先に編集器へ渡す入力と、元の入力も渡すかを返す。
    fn compose(&mut self, input: &Input) -> io::Result<(Vec<Input>, bool)> {
        let Engine::Ready(composer) = &mut self.engine else { return Ok((Vec::new(), true)) };
        match input {
            Input::Key(chord) if self.editor.accepts_text() => {
                let routed = composer.key(*chord)?;
                Ok((routed.inputs, routed.pass))
            }
            Input::Click { .. } | Input::Host(HostEvent::CloseRequested) => Ok((composer.commit()?, true)),
            _ => Ok((Vec::new(), true)),
        }
    }

    fn finish(&mut self, host: &mut dyn Host) {
        for effect in self.run_effects() {
            if matches!(effect, Effect::ToggleInputMethod) {
                self.toggle_input_method(host);
            }
        }
        self.highlighter.refresh(&self.editor, host);
    }

    /// 頼みごとを裏の仕事に渡す。その場で編集器に返すものだけを返す。
    fn run_effects(&mut self) -> Vec<Effect> {
        let mut rest = Vec::new();
        for effect in self.editor.take_effects() {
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
                    running.for_each(|(_, stop)| stop.store(true, Relaxed));
                    continue;
                }
                Effect::Timer { request, after } => {
                    self.start_timer(request, after);
                    continue;
                }
                Effect::Quit => {
                    self.requests.push(Request::Quit);
                    continue;
                }
                // 拡張を動かす仕組みは、拡張を登録する部品がここに足す
                Effect::Invoke(_) => continue,
                Effect::ToggleInputMethod => {
                    rest.push(effect);
                    continue;
                }
            };
            self.jobs.send(job);
        }
        rest
    }

    fn start_timer(&self, request: editor::Request, after: Duration) {
        let (sender, wake) = (self.sender.clone(), self.wake.clone());
        thread::spawn(move || {
            thread::sleep(after);
            if sender.send(HostEvent::Elapsed(request)).is_ok() {
                wake();
            }
        });
    }

    fn toggle_input_method(&mut self, host: &mut dyn Host) {
        if let Engine::Starting(started) = &self.engine {
            let started = started.recv().unwrap_or_else(|_| Err(io::ErrorKind::BrokenPipe.into()));
            self.engine = match started {
                Ok(mozc) => Engine::Ready(Box::new(Composer::new(mozc))),
                Err(e) => {
                    self.tell(format!("Mozc: {e}; using the system input method"), host);
                    Engine::Off
                }
            };
        }
        match &mut self.engine {
            Engine::Ready(composer) => match composer.toggle() {
                Ok(inputs) => {
                    for input in inputs {
                        let _ = self.editor.handle(input, host);
                    }
                }
                Err(e) => {
                    self.engine = Engine::Off;
                    self.tell(format!("{e}; using the system input method"), host);
                }
            },
            _ => self.requests.push(Request::ToggleOsInputMethod),
        }
    }

    fn tell(&mut self, message: String, host: &mut dyn Host) {
        let _ = self.editor.handle(Input::Host(HostEvent::Message(message)), host);
    }
}

fn start_engine(settings: &Settings, paths: &Paths) -> Engine {
    let (InputMethod::Mozc, Some(helper)) = (settings.input_method, settings.mozc_helper.clone()) else {
        return Engine::Off;
    };
    let profile = settings.mozc_profile.clone().unwrap_or_else(|| paths.config.join("mozc"));
    let (sender, started) = channel();
    thread::spawn(move || {
        let _ = sender.send(Mozc::start(&helper, &profile));
    });
    Engine::Starting(started)
}
