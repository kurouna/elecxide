use std::fs;
use std::path::{Path, PathBuf};

use host::bundled::{helper, notices};
use host::{Paths, engine_of};
use settings::{InputMethod, Settings};

fn helper_in(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).expect("dir");
    let path = dir.join(format!("mozc_emacs_helper{}", platform::PROGRAM_SUFFIX));
    fs::write(&path, "").expect("helper");
    path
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
    let paths = Paths { config: here.clone(), home: here.clone(), current: here, program: None, mozc: None };
    let told = engine_of(&settings, &paths).err();
    assert_eq!(told.as_deref(), Some("Set mozc-helper-path to use Mozc"));
    assert!(engine_of(&settings, &Paths { mozc: Some("own".into()), ..paths }).is_ok_and(|e| e.is_some()));
}
