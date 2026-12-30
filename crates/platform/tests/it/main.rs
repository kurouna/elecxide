#[test]
fn folders_are_absolute() {
    assert!(platform::home_dir().is_absolute());
    assert!(platform::config_dir().is_absolute() && platform::config_dir().ends_with("gpuixzy"));
}

#[test]
fn plain_files_and_folders_are_not_links() {
    let dir = tempfile::tempdir().expect("temp dir");
    let kind = std::fs::symlink_metadata(dir.path()).expect("metadata").file_type();
    assert!(!platform::is_dir_link(kind, dir.path()));
}

#[test]
fn there_is_a_font() {
    assert!(!platform::FONTS.is_empty());
}
