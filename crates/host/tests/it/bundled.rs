use std::fs;
use std::path::{Path, PathBuf};

use host::bundled::{helpers, notices};
use host::{Paths, engine_of};
use settings::{InputMethod, Setting, Settings};

fn helper_in(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).expect("dir");
    let path = dir.join(format!("mozc_emacs_helper{}", platform::PROGRAM_SUFFIX));
    fs::write(&path, "").expect("helper");
    path
}

/// 見つかった Mozc の helper。
fn helper(program: &Path) -> Option<PathBuf> {
    let found = helpers(program);
    assert!(found.iter().all(|(method, _)| *method == InputMethod::Mozc));
    found.into_iter().next().map(|(_, path)| path)
}

#[test]
fn the_helper_beside_the_program_comes_first() {
    let dir = tempfile::tempdir().expect("dir");
    let release = dir.path().join("target").join("release");
    let program = release.join("elecxide");
    assert_eq!(helper(&program), None);
    let in_source = helper_in(&dir.path().join("vendor").join("mozc"));
    assert_eq!(helper(&program), Some(in_source), "取ってきて組み立てただけで使える");
    let beside = helper_in(&release.join("mozc"));
    assert_eq!(helper(&program), Some(beside));
}

/// 入れたフォルダの上には、だれでも書けることがある。
#[test]
fn folders_above_an_installed_program_are_not_searched() {
    let dir = tempfile::tempdir().expect("dir");
    helper_in(&dir.path().join("vendor").join("mozc"));
    for installed in ["elecxide", "apps/elecxide/elecxide", "apps/release/elecxide", "target/elecxide"] {
        assert_eq!(helper(&dir.path().join(installed)), None, "{installed}");
    }
}

#[test]
fn the_notices_are_found_too() {
    let dir = tempfile::tempdir().expect("dir");
    let release = dir.path().join("target").join("debug");
    fs::create_dir_all(&release).expect("dir");
    let program = release.join("elecxide");
    assert_eq!(notices(&program), None);
    for folder in [dir.path(), &release] {
        let path = folder.join("LICENSES-THIRD-PARTY.txt");
        fs::write(&path, "").expect("notices");
        assert_eq!(notices(&program), Some(path));
    }
}

/// 署名のため、`.app` の中では、プログラムの隣に文書を置けない。
#[test]
fn the_notices_are_found_in_an_application_of_macos() {
    let dir = tempfile::tempdir().expect("dir");
    let inside = |folder: &str| dir.path().join("elecxide.app/Contents").join(folder);
    for folder in ["MacOS", "Resources"] {
        fs::create_dir_all(inside(folder)).expect("dir");
    }
    fs::write(inside("Resources").join("LICENSES-THIRD-PARTY.txt"), "").expect("notices");
    assert_eq!(
        notices(&inside("MacOS").join("elecxide")),
        Some(inside("Resources/LICENSES-THIRD-PARTY.txt"))
    );
}

#[test]
fn the_setting_wins_over_the_bundled_helper() {
    let mut settings = Settings { input_method: InputMethod::Mozc, ..Settings::default() };
    assert_eq!(settings.mozc_helper_or(Some(Path::new("own"))), Some("own".into()));
    settings.mozc_helper = Some("mine".into());
    assert_eq!(settings.mozc_helper_or(Some(Path::new("own"))), Some("mine".into()));
}

#[test]
fn without_any_helper_the_way_out_is_told() {
    let settings = Settings { input_method: InputMethod::Mozc, ..Settings::default() };
    let here = PathBuf::from("here");
    let paths =
        Paths { config: here.clone(), home: here.clone(), current: here, program: None, helpers: Vec::new() };
    let told = engine_of(&settings, &paths).err();
    assert_eq!(told.as_deref(), Some("Set mozc-helper-path to use Mozc"));
    assert!(
        engine_of(&settings, &Paths { helpers: vec![(InputMethod::Mozc, "own".into())], ..paths })
            .is_ok_and(|e| e.is_some())
    );
}

/// 設定で選べるのに表に無いと、選んでも黙って OS の IME のままになる。
#[test]
fn every_engine_offered_can_be_started() {
    let setting = Setting::find("japaneseInputMethod").expect("setting");
    for name in setting.choices() {
        let mut settings = Settings::default();
        setting.set(&mut settings, &name.into()).expect("choice");
        let here = PathBuf::from("here");
        let helpers = vec![(settings.input_method, "own".into())];
        let paths = Paths { config: here.clone(), home: here.clone(), current: here, program: None, helpers };
        let found = engine_of(&settings, &paths);
        assert_eq!(found.is_ok_and(|engine| engine.is_some()), name != "os", "{name}");
    }
}

/// 相対パスは、書かなかったときのフォルダと名前が同じでも、別の設定。ネットワークの上のものには、触りもしない。
#[test]
fn engines_are_not_started_from_unsafe_places() {
    let here = std::env::temp_dir();
    let of = |helper: &str, profile: &str| {
        let settings = Settings {
            input_method: InputMethod::Mozc,
            mozc_helper: Some(helper.into()),
            mozc_profile: Some(profile.into()),
            ..Settings::default()
        };
        let (config, home, current) = (here.clone(), here.clone(), here.clone());
        let paths = Paths { config, home, current, program: None, helpers: Vec::new() };
        let start = engine_of(&settings, &paths).expect("engine").expect("start");
        start(&|| false).err().map(|e| e.to_string())
    };
    let own = here.join("none").display().to_string();
    assert_eq!(of("helper", &own).as_deref(), Some("the Mozc helper must be absolute"));
    assert_eq!(of(&own, "mozc").as_deref(), Some("the Mozc profile folder must be absolute"));
    if cfg!(windows) {
        let away = r"\\localhost\none\mozc";
        assert_eq!(of(away, &own).as_deref(), Some("the Mozc helper must be on this computer"));
        assert_eq!(of(&own, away).as_deref(), Some("the Mozc profile folder must be on this computer"));
    }
}
