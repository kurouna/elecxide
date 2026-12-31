use proptest::prelude::*;
use workspace::{Folder, merge, read, write};

fn folder(path: &str) -> Folder {
    Folder { path: path.into(), name: None }
}

fn folders(paths: &[&str]) -> Vec<Folder> {
    paths.iter().map(|path| folder(path)).collect()
}

fn same(a: &str, b: &str) -> bool {
    a.trim_start_matches("./") == b.trim_start_matches("./")
}

fn put(old: &str, paths: &[&str]) -> String {
    write(Some(old), &folders(paths), same).expect("written")
}

/// VS Code の書く形。コメント、余分なコンマ、ほかの設定がある。
const VSCODE: &str = r#"{
	// 仕事のもの "folders": []
	"folders": [
		{
			"name": "本体 // app",
			"path": "./app",
		}, /* 次 */
		{ "uri": "vscode-remote://ssh-remote+box/src" },
		{ "path": "../lib" },
	],
	"settings": { "editor.tabSize": 2, "a": [1, 2,], },
}
"#;

#[test]
fn the_folders_are_read() {
    let app = Folder { path: "./app".into(), name: Some("本体 // app".into()) };
    assert_eq!(read(VSCODE), Ok(vec![app, folder("../lib")]), "別の計算機のものは、開けない");
    assert_eq!(read(r#"{"folders":[]}"#), Ok(Vec::new()));
    assert_eq!(read(" \n"), Ok(Vec::new()), "作ったばかりのもの");
    assert_eq!(
        read(r#"{"folders":[{"path":""},{"path":3},"a",{"path":"\\\\host\\a"}]}"#),
        Ok(folders(&["\\\\host\\a"]))
    );
}

#[test]
fn what_is_not_a_workspace_is_told() {
    assert_eq!(read(r#"{"settings":{}}"#), Err("it has no \"folders\" list".into()));
    assert_eq!(read(r#"{"folders":{}}"#), Err("its \"folders\" is not a list".into()));
    for text in ["[]", "{", r#"{"folders":[}"#, "{\"folders\": [] /* ", "\"", "\"\\"] {
        assert!(read(text).is_err(), "{text}");
        assert!(write(Some(text), &folders(&["a"]), same).is_err(), "{text}: 壊さない");
    }
}

#[test]
fn a_new_file_looks_like_the_ones_of_vs_code() {
    let named = Folder { path: "../b".into(), name: Some("B \"b\"".into()) };
    let text = write(None, &[folder("."), named.clone()], same).expect("written");
    assert_eq!(
        text,
        "{\n\t\"folders\": [\n\t\t{ \"path\": \".\" },\n\t\t{ \"name\": \"B \\\"b\\\"\", \"path\": \"../b\" }\n\t]\n}\n"
    );
    assert_eq!(read(&text), Ok(vec![folder("."), named]));
    assert_eq!(write(Some(" \n"), &[], same).as_deref(), Ok("{\n\t\"folders\": []\n}\n"));
}

#[test]
fn only_the_list_is_rewritten() {
    assert_eq!(put(VSCODE, &["app", "../lib"]), VSCODE, "変わっていなければ、コメントも残る");
    let new = put(VSCODE, &["../lib", "docs"]);
    let expected = r#"{
	// 仕事のもの "folders": []
	"folders": [
		 /* 次 */
		{ "uri": "vscode-remote://ssh-remote+box/src" },
		{ "path": "../lib" },
		{ "path": "docs" },
	],
	"settings": { "editor.tabSize": 2, "a": [1, 2,], },
}
"#;
    assert_eq!(new, expected, "余分なコンマの書き方も残る");
    let new = put(VSCODE, &["app"]);
    assert!(new.contains("\t\t\t\"name\": \"本体 // app\",\n\t\t\t\"path\": \"./app\",\n\t\t}"), "{new}");
}

/// 変わらないものの間のコメントは残る。
#[test]
fn comments_between_the_folders_stay() {
    let old = "{\n  \"folders\": [\n    // 1\n    {\"path\": \"a\"}, // a\n    // 2\n    {\"path\": \"b\"} // b\n    /* 3 */\n  ]\n}\n";
    let list = |new: &str| new[new.find('[').expect("[") + 1..new.rfind(']').expect("]")].to_owned();
    assert_eq!(
        list(&put(old, &["a", "b", "c"])),
        "\n    // 1\n    {\"path\": \"a\"}, // a\n    // 2\n    {\"path\": \"b\"}, // b\n    { \"path\": \"c\" }\n    /* 3 */\n  "
    );
    assert_eq!(
        list(&put(old, &["a"])),
        "\n    // 1\n    {\"path\": \"a\"} // a\n    // 2\n     // b\n    /* 3 */\n  ",
        "終わりに余分なコンマを残すと、ふつうの JSON として読めなくなる"
    );
    let one = r#"{"folders": [{"path":"a"},{"path":"b"}]}"#;
    assert_eq!(put(one, &["b"]), r#"{"folders": [{"path":"b"}]}"#);
    assert_eq!(put(one, &["a"]), r#"{"folders": [{"path":"a"}]}"#);
    // 行の終わりが、コメントの中
    let tricky = "{\"folders\": [{\"path\":\"a\"} /* x\n y */]}";
    assert_eq!(read(&put(tricky, &["a", "b"])), Ok(folders(&["a", "b"])));
}

/// 開いている間に、VS Code などが並びを変えていても、両方の分が残る。
#[test]
fn both_sides_of_a_change_are_kept() {
    let merged = |ours: &str, base: &str, theirs: &str| {
        let all = |s: &str| s.chars().collect::<Vec<_>>();
        merge(&all(ours), &all(base), &all(theirs), |a, b| a == b).into_iter().collect::<String>()
    };
    assert_eq!(merged("abx", "ab", "aby"), "abyx");
    assert_eq!(merged("b", "ab", "aby"), "by", "こちらで外したもの");
    assert_eq!(merged("abx", "ab", "b"), "bx", "あちらで外したもの");
    assert_eq!(merged("xb", "ab", "ab"), "xb", "あちらが変えていなければ、こちらの並びのまま");
    assert_eq!(merged("abx", "ab", "axb"), "axb", "同じものを足した");
    assert_eq!(merged("", "ab", "ab"), "");
}

#[test]
fn the_order_is_the_one_asked_for() {
    let old = r#"{"folders": [{"path":"a"}, {"uri":"x"}, {"path":"b"}, {"uri":"y"}]}"#;
    let order = |paths: &[&str]| {
        let new = put(old, paths);
        let marks = new.split('"').filter(|word| ["a", "b", "c", "x", "y"].contains(word));
        marks.map(str::to_owned).collect::<String>()
    };
    assert_eq!(order(&["a", "b"]), "axby");
    assert_eq!(order(&["b", "a"]), "byax", "開けないものは、前にあるものに付いて行く");
    assert_eq!(order(&["c", "b"]), "xcby");
    assert_eq!(order(&[]), "xy");
}

#[test]
fn the_list_is_added_where_there_is_none() {
    assert_eq!(put("{}", &["a"]), "{\n\t\"folders\": [\n\t\t{ \"path\": \"a\" }\n\t]\n}");
    let new = put("// 設定\n{\n  \"settings\": {}\n}\n", &["a"]);
    assert_eq!(new, "// 設定\n{\n  \"folders\": [\n    { \"path\": \"a\" }\n  ],\n  \"settings\": {}\n}\n");
}

proptest! {
    /// どんな文字を渡しても落ちず、書いたものは、頼んだとおりに読める。
    #[test]
    fn whatever_is_written_is_read_back(
        text in r#"[\{\}\[\],:"\\/\* \nあa]{0,40}"#,
        keep in 0..3usize,
        names in prop::collection::vec(r#"[a-zあ"\\/ ]{1,6}"#, 0..5),
    ) {
        let _ = read(&text);
        if let Ok(new) = write(Some(&text), &folders(&["a"]), same) {
            prop_assert_eq!(read(&new), Ok(folders(&["a"])), "{}", new);
        }
        let commented = |middle: &str| format!("{{\"folders\": [{{\"path\":\"a\"}}{middle}{{\"uri\":\"x\"}}{middle}{{\"path\":\"b\"}}{}]}}", middle.replace(',', " "));
        let text = text.replace('*', "").replace('\n', " ");
        for middle in [format!(", /*{text}\n*/"), format!(" //{text}\n , //{text}\n")] {
            for wanted in [["a", "b", "c"].as_slice(), &["a", "c"], &["b"], &["c"]] {
                let new = write(Some(&commented(&middle)), &folders(wanted), same).expect("written");
                prop_assert_eq!(read(&new), Ok(folders(wanted)), "{}", new);
            }
        }
        let mut names: Vec<_> = names.iter().map(String::as_str).collect();
        names.sort_unstable();
        names.dedup();
        let exact = |a: &str, b: &str| a == b;
        let first = write(None, &folders(&names), exact).expect("written");
        prop_assert_eq!(read(&first), Ok(folders(&names)));
        let fewer = &names[keep.min(names.len())..];
        let second = write(Some(&first), &folders(fewer), exact).expect("written");
        prop_assert_eq!(read(&second), Ok(folders(fewer)));
    }
}
