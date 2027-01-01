//! 変換エンジンの起動、切り替え、入れ替え。編集器には触らず、してほしいことを `Said` で返す。

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError, channel};
use std::thread::{self, JoinHandle};

use constants::input_method::{EXIT_TIMEOUT, KEY_TIMEOUT};
use editor::{Editor, HostEvent, Input, Pick, Preedit};
use settings::{InputMethod, Settings};

use crate::input_method::{Composer, Engine, Mozc, Redone, StartEngine};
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
        /// 立てると、応えるのを待たずにやめる。
        stop: Arc<AtomicBool>,
        /// 起動の前に入れようとした。起動を終えたら、すぐに入れる。
        is_wanted: bool,
        /// 使う人が起動し直した。終わりを待っているので、知らせる。
        is_restart: bool,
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
    /// OS の IME に、変換中の文字を捨てさせる。
    pub drops_os: bool,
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
    /// 最後に始めた、エンジンの出入り。
    last: Option<JoinHandle<()>>,
    /// 手放したエンジンが消えると閉じる。
    leaving: Option<Receiver<()>>,
    choose: ChooseEngine,
    /// 今のエンジンを選んだときの設定。
    chosen_by: Settings,
    /// 起動したときから使えないわけ。まだ言っていない。
    unsaid: Option<String>,
    paths: Paths,
    wake: Wake,
}

/// 設定で選んだエンジン。
pub fn engine_of(settings: &Settings, paths: &Paths) -> Result<Option<StartEngine>, String> {
    if settings.input_method != InputMethod::Mozc {
        return Ok(None);
    }
    let helper = settings.mozc_helper_or(paths.mozc.as_deref()).ok_or("Set mozc-helper-path to use Mozc")?;
    let profile = settings.mozc_profile_in(&paths.config);
    Ok(Some(Box::new(move |is_stopped| Ok(Box::new(Mozc::start_typing(&helper, &profile, is_stopped)?)))))
}

impl Conversion {
    /// 選んだエンジンを起動し始める。使えないわけは、起動のたびには言わず、使おうとしたときに 1 度だけ言う。
    pub fn start(choose: ChooseEngine, settings: &Settings, paths: &Paths, wake: Wake) -> Self {
        let (chosen_by, paths) = (settings.clone(), paths.clone());
        let (state, last, leaving, unsaid) = (State::Off, None, None, None);
        let mut new = Self { state, last, leaving, choose, chosen_by, unsaid, paths, wake };
        new.unsaid = new.start_engine().message;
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
            State::Off => {
                return Said { message: self.unsaid.take(), toggles_os: true, ..Said::default() };
            }
            State::Starting { is_wanted, .. } => {
                *is_wanted = true;
                return Said::message("Starting the input method… (C-g to cancel)");
            }
            State::Ready(composer) => composer.toggle(),
        };
        toggled.map_or_else(|e| self.fail(&e), Said::inputs)
    }

    /// 入力をエンジンに見せる。元の入力も編集器に渡すなら、真も返す。
    /// `editor` には尋ねるだけで、変えない。
    pub fn compose(&mut self, input: &Input, editor: &Editor) -> (Said, bool) {
        let State::Ready(composer) = &mut self.state else { return (settle_os(input, editor), true) };
        // 応えなかったときに、打鍵そのものをどうするか
        let outlives = !matches!(input, Input::Key(chord) if !composer.outlives(*chord));
        let routed = match input {
            Input::Key(chord) if editor.accepts_text() => {
                composer.key(*chord, || editor.conversion_context()).map(|r| (r.inputs, r.pass))
            }
            input if settles(input) => composer.commit().map(|inputs| (inputs, true)),
            // 選んだもので答えるので、変換中の文字は使わない
            Input::Candidate(Pick::Accept(at)) if editor.can_accept(*at) => {
                composer.cancel().map(|inputs| (inputs, true))
            }
            _ => return (Said::default(), true),
        };
        match routed {
            Ok((inputs, pass)) => (Said::inputs(inputs), pass),
            Err(e) => (self.fail(&e), outlives),
        }
    }

    /// 本文の文字を変換し直す。できなければ、変換中の文字は無いと伝える。
    pub fn reconvert(&mut self, text: &str) -> Said {
        self.rewrite(|composer| composer.reconvert(text))
    }

    /// 確定したばかりの文字を、変換中に戻す。
    pub fn undo_commit(&mut self, text: &str) -> Said {
        self.rewrite(|composer| composer.undo_commit(text))
    }

    fn rewrite(&mut self, ask: impl FnOnce(&mut Composer<AnyEngine>) -> io::Result<Redone>) -> Said {
        let State::Ready(composer) = &mut self.state else {
            let inputs = vec![Input::Preedit(Preedit::default())];
            return Said { inputs, ..Said::message("Mozc is not in use (set-japanese-input-method)") };
        };
        match ask(composer) {
            Ok(Redone { inputs, refusal }) => Said { inputs, message: refusal, ..Said::default() },
            Err(e) => self.fail(&e),
        }
    }

    /// 起動を終えたエンジンを受け取る。まだなら `None`。
    pub fn receive(&mut self) -> Option<Said> {
        let State::Starting { started, is_wanted, is_restart, .. } = &mut self.state else { return None };
        let started = match started.try_recv() {
            Ok(started) => started,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(io::ErrorKind::BrokenPipe.into()),
        };
        let (is_wanted, is_restart) = (*is_wanted, *is_restart);
        let said = match started {
            Ok(engine) => {
                self.state = State::Ready(Composer::new(engine));
                Said { message: is_restart.then(|| "Input method restarted".into()), ..Said::default() }
            }
            Err(e) => self.fail(&e),
        };
        Some(if is_wanted { Said { message: said.message, ..self.toggle() } } else { said })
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
        let inputs = self.commit();
        Said { inputs, ..self.start_engine() }
    }

    /// 今の設定のまま、起動し直す。日本語を打っていたなら、起動を終えたら、また入れる。
    pub fn restart(&mut self) -> Said {
        let was_on = self.is_on() || self.is_awaited();
        let inputs = self.commit();
        let mut said = self.start_engine();
        said.inputs = inputs;
        match &mut self.state {
            State::Starting { is_wanted, is_restart, .. } => {
                (*is_wanted, *is_restart) = (was_on, true);
                said.message = Some("Restarting the input method…".into());
            }
            _ if said.message.is_none() => {
                said.message =
                    Some("Ready to look up kanji again; typing uses the system input method".into());
            }
            _ => {}
        }
        said
    }

    /// 変わったユーザー辞書を読み直させる。helper は起動するときにだけ読む。使っていなければ、何もしない。
    pub fn reload(&mut self) -> Said {
        if self.is_off() {
            return Said::default();
        }
        let said = self.restart();
        if let State::Starting { is_restart, .. } = &mut self.state {
            *is_restart = false;
            return Said::inputs(said.inputs);
        }
        said
    }

    /// 変換の途中なら、そこまでを残す。
    fn commit(&mut self) -> Vec<Input> {
        match &mut self.state {
            State::Ready(composer) => composer.commit().unwrap_or_else(|_| composer.salvage()),
            _ => Vec::new(),
        }
    }

    /// 終える前に呼ぶ。エンジンが学習を書き終えるのを待つ。上限までに終わらなければ `false` で、もう 1 度呼べば続きを待つ。
    #[must_use]
    pub fn shut_down(&mut self) -> bool {
        self.retire();
        let limit = KEY_TIMEOUT + EXIT_TIMEOUT;
        self.leaving.take_if(|leaving| leaving.recv_timeout(limit) != Err(RecvTimeoutError::Timeout));
        self.leaving.is_none()
    }

    /// OS の IME に切り替える。変換の途中の文字は、見えていたまま残す。
    fn fail(&mut self, e: &io::Error) -> Said {
        let inputs = match &mut self.state {
            State::Ready(composer) => composer.salvage(),
            _ => vec![Input::Preedit(Preedit::default())],
        };
        self.retire();
        let message = Some(format!("Input method: {e}; using the system input method (M-x mozc-restart)"));
        Said { inputs, message, ..Said::default() }
    }

    /// エンジンを手放す。応えないものは終わるまで何秒も掛かるので、ここでは待たない。
    fn retire(&mut self) {
        match std::mem::replace(&mut self.state, State::Off) {
            State::Ready(old) => self.leaving = Some(self.in_turn(move || drop(old))),
            // 起動を終えたばかりのエンジンが、口の中に居るかもしれない。口を閉じると、閉じたスレッドで消える。
            // まだ使っていないので、書き終えるのを待つ学習は無い
            State::Starting { started, stop, .. } => {
                stop.store(true, Relaxed);
                let _ = self.in_turn(move || drop(started));
            }
            State::Off => {}
        }
    }

    /// 設定で選んだエンジンを起動する。
    fn start_engine(&mut self) -> Said {
        self.retire();
        self.unsaid = None;
        match (self.choose)(&self.chosen_by, &self.paths) {
            Ok(Some(start)) => {
                let (sender, started) = channel();
                let wake = self.wake.clone();
                let stop = Arc::new(AtomicBool::new(false));
                let is_stopped = stop.clone();
                let _ = self.in_turn(move || {
                    if sender.send(start(&|| is_stopped.load(Relaxed))).is_ok() {
                        wake();
                    }
                });
                self.state = State::Starting { started, stop, is_wanted: false, is_restart: false };
                Said::default()
            }
            Ok(None) => Said::default(),
            Err(reason) => Said::message(reason),
        }
    }

    /// 前の出入りが済んでから、裏で行う。2 つのエンジンが、同じ学習のファイルを同時に使わない。返すのは、終わると閉じる口。
    fn in_turn(&mut self, work: impl FnOnce() + Send + 'static) -> Receiver<()> {
        let (running, finished) = channel::<()>();
        let before = self.last.take();
        self.last = Some(thread::spawn(move || {
            let _running = running;
            // 前のものが落ちていても、こちらは行う
            before.into_iter().for_each(|before| _ = before.join());
            work();
        }));
        finished
    }
}

/// 変換中の文字を確定してから働く入力か。
fn settles(input: &Input) -> bool {
    matches!(
        input,
        Input::Click { .. }
            | Input::Press { .. }
            | Input::Drop { .. }
            | Input::Host(HostEvent::CloseRequested | HostEvent::QuitRequested)
    )
}

/// OS の IME で変換している途中に、ほかのことをした。見えている文字で確定し、IME には捨てさせる。
/// IME に確定させると、返事が届くころには、カーソルが別の所に居る。
fn settle_os(input: &Input, editor: &Editor) -> Said {
    let shown = &editor.preedit().text;
    let drops = matches!(input, Input::Candidate(Pick::Accept(at)) if editor.can_accept(*at));
    if shown.is_empty() || !(drops || settles(input)) {
        return Said::default();
    }
    let text = (!drops).then(|| Input::Text(shown.clone()));
    let inputs = text.into_iter().chain([Input::Preedit(Preedit::default())]).collect();
    Said { inputs, drops_os: true, ..Said::default() }
}
