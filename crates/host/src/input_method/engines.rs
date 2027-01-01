//! 自前の変換エンジンの表。足すときは、ここに 1 行と、[`Engine`] を実装したモジュールを足す。
//!
//! 起動、切り替え、片付けは `conversion` が、どのエンジンでも同じに行う。

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use constants::input_method::{Bundle, MOZC};
use settings::{InputMethod, Settings};

use super::{Engine, Mozc, StartEngine};
use crate::session::Paths;

pub(crate) type AnyEngine = Box<dyn Engine + Send>;

pub(crate) struct Kind {
    pub method: InputMethod,
    /// 知らせに出す名前。
    name: &'static str,
    pub bundle: Bundle,
    /// 使う helper。渡すのは、同梱しているもの。
    helper: fn(&Settings, Option<&Path>) -> Option<PathBuf>,
    /// 学習と辞書を置くフォルダ。渡すのは、設定のフォルダ。ほかのエンジンと同じ所を使わせない。
    profile: fn(&Settings, &Path) -> PathBuf,
    /// helper が無いときの言葉。
    missing: &'static str,
    /// helper とフォルダを渡して起動する。時間が掛かってよく、真が返るようになればやめる。
    start: fn(&Path, &Path, &dyn Fn() -> bool) -> io::Result<AnyEngine>,
}

pub(crate) const KINDS: &[Kind] = &[Kind {
    method: InputMethod::Mozc,
    name: "Mozc",
    bundle: MOZC,
    helper: Settings::mozc_helper_or,
    profile: Settings::mozc_profile_in,
    missing: "Set mozc-helper-path to use Mozc",
    start: |helper, profile, is_stopped| Ok(Box::new(Mozc::start_typing(helper, profile, is_stopped)?)),
}];

/// 設定で選んだエンジン。OS の IME なら `None`。
fn chosen(settings: &Settings) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.method == settings.input_method)
}

/// 設定で選んだエンジンの起動のしかた。使えなければ理由。
pub fn engine_of(settings: &Settings, paths: &Paths) -> Result<Option<StartEngine>, String> {
    let Some(kind) = chosen(settings) else { return Ok(None) };
    let helper = (kind.helper)(settings, paths.helper(kind.method)).ok_or(kind.missing)?;
    let profile = (kind.profile)(settings, &paths.config);
    Ok(Some(Box::new(move |is_stopped| {
        check_place(&helper, &format!("the {} helper", kind.name))?;
        check_place(&profile, &format!("the {} profile folder", kind.name))?;
        (kind.start)(&helper, &profile, is_stopped)
    })))
}

/// 相対パスだと、たまたま今いるフォルダのものになる。ネットワークの上のものは、触るだけで、相手に認証情報が送られる。
pub(super) fn check_place(path: &Path, what: &str) -> io::Result<()> {
    let wrong = if !path.is_absolute() {
        "must be absolute"
    } else if editor::is_network(path) {
        "must be on this computer"
    } else {
        return Ok(());
    };
    Err(io::Error::new(ErrorKind::InvalidInput, format!("{what} {wrong}")))
}

/// 2 つの設定で、同じエンジンを同じように起動するか。使っていないエンジンの設定は見ない。
pub(crate) fn is_same(a: &Settings, b: &Settings, paths: &Paths) -> bool {
    let place = |s: &Settings| {
        chosen(s).map(|k| ((k.helper)(s, paths.helper(k.method)), (k.profile)(s, &paths.config)))
    };
    a.input_method == b.input_method && place(a) == place(b)
}
