//! 変換エンジンの起動、切り替え、入れ替え。編集器には触らず、してほしいことを `Said` で返す。

use std::io;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use editor::{HostEvent, Input, Preedit};
use settings::{InputMethod, Settings};

use crate::input_method::{Composer, Engine, Mozc, StartEngine};
use crate::session::{Paths, Wake};

type AnyEngine = Box<dyn Engine + Send>;

/// 設定で選んだエンジンの起動のしかた。使えなければ理由。OS の IME を使うなら `None`。
pub type ChooseEngine = Box<dyn FnMut(&Settings, &Paths) -> Result<Option<StartEngine>, String>>;

/// 日本語入力の状態。エンジンは裏で起動する。
enum State {
    /// エンジンは無い。OS の IME を使う。
    Off,
    Starting {
        started: Receiver<io::Result<AnyEngine>>,
        /// 起動の前に入れようとした。起動を終えたら、すぐに入れる。
        is_wanted: bool,
    },
    Ready(Composer<AnyEngine>),
}

/// 編集器と UI にしてほしいこと。
#[derive(Default)]
pub(crate) struct Said {
    /// 編集器に渡す入力。
    pub inputs: Vec<Input>,
    pub message: Option<String>,
    /// OS の IME を切り替える。
    pub toggles_os: bool,
}

impl Said {
    fn inputs(inputs: Vec<Input>) -> Self {
        Self { inputs, ..Self::default() }
    }

    fn message(message: impl Into<String>) -> Self {
        Self { message: Some(message.into()), ..Self::default() }
    }
}

pub(crate) struct Conversion {
    state: State,
    choose: ChooseEngine,
    /// 今のエンジンを選んだときの設定。
    chosen_by: Settings,
    paths: Paths,
    wake: Wake,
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

impl Conversion {
    /// 選んだエンジンを起動し始める。使えない理由は、選んだときに知らせるので、起動のたびには言わない。
    pub fn start(choose: ChooseEngine, settings: &Settings, paths: &Paths, wake: Wake) -> Self {
        let (chosen_by, paths) = (settings.clone(), paths.clone());
        let mut new = Self { state: State::Off, choose, chosen_by, paths, wake };
        let _ = new.start_engine();
        new
    }

    /// 自前のエンジンで日本語を打っているか。
    pub fn is_on(&self) -> bool {
        matches!(&self.state, State::Ready(composer) if composer.is_on())
    }

    /// 自前のエンジンを使わないか。
    pub fn is_off(&self) -> bool {
        matches!(self.state, State::Off)
    }

    /// 入れようとして、起動を待っているか。
    pub fn is_awaited(&self) -> bool {
        matches!(self.state, State::Starting { is_wanted: true, .. })
    }

    /// 起動は続け、待つのをやめる。
    pub fn give_up(&mut self) {
        if let State::Starting { is_wanted, .. } = &mut self.state {
            *is_wanted = false;
        }
    }

    pub fn toggle(&mut self) -> Said {
        let toggled = match &mut self.state {
            State::Off => return Said { toggles_os: true, ..Said::default() },
            State::Starting { is_wanted, .. } => {
                *is_wanted = true;
                return Said::message("Starting the input method… (C-g to cancel)");
            }
            State::Ready(composer) => composer.toggle(),
        };
        toggled.map_or_else(|e| self.fail(&e), Said::inputs)
    }

    /// 入力をエンジンに見せる。元の入力も編集器に渡すなら、真も返す。
    pub fn compose(&mut self, input: &Input, accepts_text: bool) -> (Said, bool) {
        let State::Ready(composer) = &mut self.state else { return (Said::default(), true) };
        let routed = match input {
            Input::Key(chord) if accepts_text => composer.key(*chord).map(|r| (r.inputs, r.pass)),
            Input::Click { .. }
            | Input::Press { .. }
            | Input::Drop { .. }
            | Input::Host(HostEvent::CloseRequested) => composer.commit().map(|inputs| (inputs, true)),
            _ => return (Said::default(), true),
        };
        match routed {
            Ok((inputs, pass)) => (Said::inputs(inputs), pass),
            Err(e) => (self.fail(&e), true),
        }
    }

    /// 起動を終えたエンジンを受け取る。まだなら `None`。
    pub fn receive(&mut self) -> Option<Said> {
        let State::Starting { started, is_wanted } = &mut self.state else { return None };
        let started = match started.try_recv() {
            Ok(started) => started,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(io::ErrorKind::BrokenPipe.into()),
        };
        let is_wanted = *is_wanted;
        let failed = match started {
            Ok(engine) => {
                self.state = State::Ready(Composer::new(engine));
                Said::default()
            }
            Err(e) => self.fail(&e),
        };
        Some(if is_wanted { Said { message: failed.message, ..self.toggle() } } else { failed })
    }

    /// エンジンの設定が変わっていれば、入れ替える。
    pub fn follow(&mut self, settings: &Settings) -> Said {
        if self.chosen_by == *settings {
            return Said::default();
        }
        let engine = |s: &Settings| (s.input_method, s.mozc_helper.clone(), s.mozc_profile.clone());
        let is_same = engine(&self.chosen_by) == engine(settings);
        self.chosen_by = settings.clone();
        if is_same {
            return Said::default();
        }
        let inputs = match &mut self.state {
            // 変換の途中なら、そこまでを残す
            State::Ready(composer) => composer.commit().unwrap_or_default(),
            _ => Vec::new(),
        };
        Said { inputs, ..self.start_engine() }
    }

    /// エンジンが学習を書き終えるのを待つ。
    pub fn shut_down(&mut self) {
        self.state = State::Off;
    }

    /// OS の IME に切り替える。変換の途中の文字は消す。
    fn fail(&mut self, e: &io::Error) -> Said {
        self.state = State::Off;
        let message = Some(format!("Input method: {e}; using the system input method"));
        Said { inputs: vec![Input::Preedit(Preedit::default())], message, toggles_os: false }
    }

    /// 設定で選んだエンジンを起動する。前のものは、学習を書き終えてから入れ替わる。
    fn start_engine(&mut self) -> Said {
        let old = std::mem::replace(&mut self.state, State::Off);
        match (self.choose)(&self.chosen_by, &self.paths) {
            Ok(Some(start)) => {
                let (sender, started) = channel();
                let wake = self.wake.clone();
                thread::spawn(move || {
                    drop(old);
                    if sender.send(start()).is_ok() {
                        wake();
                    }
                });
                self.state = State::Starting { started, is_wanted: false };
                Said::default()
            }
            Ok(None) => {
                thread::spawn(move || drop(old));
                Said::default()
            }
            Err(reason) => Said::message(reason),
        }
    }
}
