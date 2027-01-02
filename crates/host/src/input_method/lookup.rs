//! 検索のために、変換の候補を引く。
//!
//! 日本語入力とは別の変換エンジンを、写しの辞書で動かす。何も確定させないので、使う人の学習は変わらない。
//! 頼まれるまで何も起こさず、しばらく使わなければ、エンジンを止めて仕事ごと終わる。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, SystemTime};

use constants::input_method::CANCEL_STEPS;
use constants::migemo::{MAX_CANDIDATES, MAX_SEGMENTS, STALE};
use editor::{Order, Reply};
use migemo::{Segment, is_japanese};

use crate::input_method::Mozc;
use crate::input_method::mozc::{check_profile, is_used};
use crate::process::control::{Control, Notice};

/// 写しを置くフォルダの名前の頭。後ろに、プロセスと順の番号が付く。
const FOLDER: &str = "mozc-lookup-";
/// 候補に効くファイル。学習は写さない。
const COPIED: [&str; 2] = ["user_dictionary.db", "config1.db"];

/// 変換の途中の様子。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Converted {
    /// 変換の途中の文字が無い。
    pub is_empty: bool,
    /// 文節ごとの読み。
    pub readings: Vec<String>,
    /// 候補を選べる文節。
    pub target: Option<usize>,
    /// その文節の候補。
    pub candidates: Vec<String>,
}

/// 候補を引ける変換エンジン。
pub trait Lookup {
    fn press(&mut self, key: &str) -> io::Result<Converted>;
    /// ひらがなを変換する。できないエンジンなら `None`。
    fn convert_kana(&mut self, kana: &str) -> io::Result<Option<Converted>>;
    /// 変換の途中の文字を、確定させずに捨てる。
    fn renew(&mut self) -> io::Result<()>;
}

/// `key` を変換し、文節ごとの候補を集める。`is_stale` になったら、次のキーを送らずにやめて `None`。
pub fn look_up(
    engine: &mut dyn Lookup,
    key: &str,
    is_stale: &mut dyn FnMut() -> bool,
) -> io::Result<Option<Vec<Segment>>> {
    // ひらがなは、キーでは打てない
    let is_kana = key.contains(is_japanese);
    let found = segments(engine, key, is_kana, is_stale)?;
    if is_kana {
        // 再変換を取り消すと、元の文字が確定したことになる
        engine.renew()?;
        return Ok(found);
    }
    for _ in 0..CANCEL_STEPS {
        if engine.press("escape")?.is_empty {
            return Ok(found);
        }
    }
    engine.renew()?;
    Ok(found)
}

fn segments(
    engine: &mut dyn Lookup,
    key: &str,
    is_kana: bool,
    is_stale: &mut dyn FnMut() -> bool,
) -> io::Result<Option<Vec<Segment>>> {
    let mut now = if is_kana {
        match engine.convert_kana(key)? {
            Some(converted) => converted,
            None => return Ok(Some(Vec::new())),
        }
    } else {
        for c in key.chars() {
            if is_stale() {
                return Ok(None);
            }
            engine.press(&u32::from(c).to_string())?;
        }
        engine.press("space")?
    };
    let mut found = Vec::new();
    // 動かなければ、もう最後の文節
    while now.target == Some(found.len()) {
        let Some(reading) = now.readings.get(found.len()).filter(|reading| !reading.is_empty()) else {
            break;
        };
        let candidates = now.candidates.iter().take(MAX_CANDIDATES).cloned().collect();
        found.push(Segment { reading: reading.clone(), candidates });
        if found.len() == now.readings.len().min(MAX_SEGMENTS) {
            break;
        }
        if is_stale() {
            return Ok(None);
        }
        now = engine.press("right")?;
    }
    Ok(Some(found))
}

/// 使う変換エンジンと、フォルダ。
pub struct Place<'a> {
    pub helper: &'a Path,
    /// 辞書のあるフォルダ。書き込まない。
    pub profile: &'a Path,
    /// 辞書の写しを置くフォルダ。
    pub home: &'a Path,
}

/// 止められるか、`idle` の間使わなくなるまで、頼まれた読みを引く。
pub fn run(place: &Place<'_>, idle: Duration, control: &Control, send: impl Fn(Reply, bool)) {
    let (sender, orders) = channel();
    control.listen(move |notice| {
        // もう終わった仕事なら、することが無い
        let _ = sender.send(match notice {
            Notice::Order(Order::Candidates(key)) => Some(key),
            // ほかの仕事への頼みは、ここには来ない
            Notice::Order(_) => return,
            Notice::Stop => None,
        });
    });
    // エンジンと写しの後始末が済むまで、編集器は終わるのを待つ
    let ended = match control.permit() {
        Some(_permit) => answer(place, idle, &orders, control, &send).map_err(|e| match e.kind() {
            io::ErrorKind::Unsupported => e.to_string(),
            _ => format!("{e} (M-x mozc-restart)"),
        }),
        None => Ok(()),
    };
    send(Reply::Ended(ended), true);
}

fn answer(
    place: &Place<'_>,
    idle: Duration,
    orders: &Receiver<Option<String>>,
    control: &Control,
    send: &impl Fn(Reply, bool),
) -> io::Result<()> {
    // 写すだけでも、ネットワークの上のものには触ることになる
    check_profile(place.profile)?;
    let copy = Copy::of(place)?;
    let mut engine = match Mozc::start(place.helper, &copy.0, &|| control.is_stopped()) {
        Err(_) if control.is_stopped() => return Ok(()),
        started => started?,
    };
    // mozc_server を使う helper は、まだ何も作っていないので、ここで断る。使うと、終わらない mozc_server が写しの数だけ残る
    if !is_used(&copy.0) {
        return Err(io::Error::new(io::ErrorKind::Unsupported, "this Mozc helper is only for typing"));
    }
    let mut next = None;
    loop {
        let wanted = match next.take() {
            Some(key) => key,
            None => match orders.recv_timeout(idle) {
                Ok(Some(key)) => key,
                Ok(None) | Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return Ok(()),
            },
        };
        // 新しい頼みが来たら、前のものはもう要らない
        let mut is_stale = || {
            next = orders.try_iter().flatten().last().or(next.take());
            next.is_some() || control.is_stopped()
        };
        if is_stale() {
            if control.is_stopped() {
                return Ok(());
            }
            continue;
        }
        if let Some(segments) = look_up(&mut engine, &wanted, &mut is_stale)? {
            send(Reply::Candidates(wanted, segments), false);
        }
        if control.is_stopped() {
            return Ok(());
        }
    }
}

/// 使う人の辞書の写し。要らなくなれば消える。
///
/// 辞書には、人に見せない言葉もある。だれでも読めるかもしれない一時フォルダには置かない。
struct Copy(PathBuf);

impl Copy {
    fn of(Place { profile, home, .. }: &Place<'_>) -> io::Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        fs::create_dir_all(home)?;
        sweep(home);
        let n = NEXT.fetch_add(1, Relaxed);
        let copy = Self(home.join(format!("{FOLDER}{}-{n}", std::process::id())));
        fs::create_dir_all(&copy.0)?;
        for name in COPIED {
            match fs::copy(profile.join(name), copy.0.join(name)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(copy)
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        // 消せなければ、次に使うときに消す
        let _ = platform::patiently(|| fs::remove_dir_all(&self.0));
    }
}

/// 前に落ちて残ったものを消す。
fn sweep(home: &Path) {
    let is_old = |entry: &fs::DirEntry| {
        let made = entry.metadata().and_then(|meta| meta.modified());
        made.is_ok_and(|made| SystemTime::now().duration_since(made).is_ok_and(|age| age > STALE))
    };
    for entry in fs::read_dir(home).into_iter().flatten().flatten() {
        let is_ours = entry.file_name().to_string_lossy().starts_with(FOLDER);
        if is_ours && entry.file_type().is_ok_and(|kind| kind.is_dir()) && is_old(&entry) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}
