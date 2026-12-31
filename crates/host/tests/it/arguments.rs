//! 起動するときの引数。

use host::Arguments;

fn read(given: &[&str]) -> Result<Arguments, String> {
    Arguments::read(given.iter().map(Into::into))
}

#[test]
fn files_and_the_folder_of_the_settings_are_told_apart() {
    let files = |names: &[&str]| names.iter().map(Into::into).collect::<Vec<_>>();
    assert_eq!(read(&[]), Ok(Arguments::default()));
    let given = read(&["a.txt", "--config-dir", "c", "-b"]).expect("arguments");
    assert_eq!(given, Arguments { config: Some("c".into()), files: files(&["a.txt", "-b"]) });
}

/// いつもの設定で始めると、試しに変えたものが、いつもの設定に残る。
#[test]
fn a_missing_folder_is_not_guessed() {
    for given in [&["a.txt", "--config-dir"][..], &["--config-dir", ""]] {
        assert_eq!(read(given), Err("--config-dir needs a folder".into()), "{given:?}");
    }
}
