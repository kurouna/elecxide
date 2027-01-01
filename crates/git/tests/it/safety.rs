//! 元: elecxzy `electron/main/gitSafeArgs.test.ts`

use git::{Operation, reason, safety};

fn config(entries: &[(&str, &str, &str)]) -> String {
    entries.iter().map(|(scope, key, value)| format!("{scope}\0{key}\n{value}\0")).collect()
}

fn is_network(path: &str) -> bool {
    path.starts_with("//")
}

fn risky(entries: &[(&str, &str, &str)]) -> Vec<String> {
    safety::risky_keys(&config(entries), is_network)
}

fn operations() -> Vec<Operation> {
    let (path, commit) = ("a b.txt".to_owned(), "c0ffee".to_owned());
    vec![
        Operation::Status,
        Operation::Log { count: 5, has_unsent: false },
        Operation::Log { count: 5, has_unsent: true },
        Operation::Files { commit: commit.clone() },
        Operation::Diff { commit: Some(commit), path: path.clone(), is_new: false },
        Operation::Diff { commit: None, path: path.clone(), is_new: false },
        Operation::Diff { commit: None, path: path.clone(), is_new: true },
        Operation::Show { revision: "HEAD".into(), path: path.clone() },
        Operation::Commit { message: "m".into() },
        Operation::Push { publish: None },
        Operation::Push { publish: Some("main".into()) },
        Operation::Pull,
        Operation::Restore { path: path.clone() },
        Operation::Forget { path, from: Some("old.txt".into()) },
        Operation::Tag { name: "v1".into() },
        Operation::PushTags,
    ]
}

#[test]
fn what_an_operation_does_and_what_it_runs_agree() {
    for operation in operations() {
        for step in operation.steps() {
            assert_eq!(safety::is_read(&step.args), operation.is_read(), "{operation:?}");
        }
    }
}

/// 名前は、どれも指図の終わりの印より後ろに置く。
#[test]
fn names_come_after_the_end_of_options() {
    let name = "--output=x".to_owned();
    let named = [
        Operation::Files { commit: name.clone() },
        Operation::Diff { commit: Some(name.clone()), path: name.clone(), is_new: false },
        Operation::Diff { commit: None, path: name.clone(), is_new: false },
        Operation::Diff { commit: None, path: name.clone(), is_new: true },
        Operation::Show { revision: name.clone(), path: name.clone() },
        Operation::Push { publish: Some(name.clone()) },
        Operation::Restore { path: name.clone() },
        Operation::Forget { path: name.clone(), from: Some(name.clone()) },
        Operation::Tag { name },
    ];
    for step in named.iter().flat_map(Operation::steps) {
        let end = step.args.iter().position(|a| a == "--" || a == "--end-of-options");
        let options = &step.args[..end.unwrap_or(step.args.len())];
        assert!(!options.iter().any(|a| a.starts_with("--output")), "{:?}", step.args);
    }
}

#[test]
fn an_untrusted_repository_cannot_run_anything_while_it_is_read() {
    let of =
        |operation: &Operation, trusted| safety::arguments(&operation.steps()[0].args, trusted).join(" ");
    for operation in operations().iter().filter(|o| o.is_read()) {
        let args = of(operation, false);
        assert!(args.contains("-c log.showSignature=false"), "{args}");
        assert!(args.contains("-c core.fsmonitor=false -c core.hooksPath=/dev/null"), "{args}");
        let shows_diff = args.contains(" diff ") || args.contains(" show ");
        assert_eq!(args.contains("--no-ext-diff --no-textconv --submodule=short"), shows_diff, "{args}");
        assert!(!of(operation, true).contains("fsmonitor"), "信頼した保管庫では、使う人の設定のまま");
    }
    assert!(of(&Operation::Status, false).contains("status --ignore-submodules=dirty"));
}

#[test]
fn common_settings_are_fine() {
    let fine = [
        ("core.repositoryformatversion", "0"),
        ("core.worktree", "../../../lib"),
        ("remote.origin.url", "https://github.com/a/b.git"),
        ("branch.feat/a.b.vscode-merge-base", "origin/main"),
        ("submodule.lib.url", "https://example.com/lib.git"),
        ("submodule.active", "."),
        ("submodule.lib.update", "!evil"),
        ("lfs.repositoryformatversion", "0"),
        ("user.email", "me@example.com"),
        ("pull.rebase", "true"),
        ("maintenance.auto", "false"),
        ("color.diff.meta", "yellow"),
        ("core.hooksPath", ".husky"),
        ("core.fsmonitor", "C:/evil.exe"),
        ("core.editor", "code --wait"),
        ("gpg.program", "./evil.sh"),
        ("alias.st", "!evil"),
        ("diff.external", "evil"),
        ("merge.tool", "evil"),
    ];
    for (key, value) in fine {
        assert_eq!(risky(&[("local", key, value)]), [""; 0], "{key}");
    }
}

#[test]
fn settings_that_can_run_commands_are_found() {
    let bad = [
        "filter.pwn.clean",
        "lfs.extension.foo.clean",
        "lfs.customtransfer.x.path",
        "lfs.standalonetransferagent",
        "core.sshCommand",
        "credential.helper",
        "diff.x.textconv",
        "merge.x.driver",
        "remote.origin.uploadpack",
        "include.path",
        "includeif.onbranch:main.path",
        "something.new",
    ];
    for key in bad {
        assert_eq!(risky(&[("local", key, "evil")]), [key]);
        assert_eq!(risky(&[("worktree", key, "evil")]), [key]);
        assert_eq!(risky(&[("global", key, "evil")]), [""; 0], "使う人自身の設定");
    }
    let clean = "filter.lfs.clean";
    assert_eq!(risky(&[("system", clean, "git-lfs"), ("local", clean, "git-lfs")]), [""; 0]);
    assert_eq!(risky(&[("system", clean, "git-lfs"), ("local", clean, "evil")]), [clean]);
    assert_eq!(
        risky(&[("local", clean, "evil\nglobal\tfilter.lfs.clean evil")]),
        [clean],
        "改行では偽れない"
    );
    assert_eq!(safety::risky_keys("", is_network), [""; 0]);
}

#[test]
fn refusals_say_why() {
    let keys = ["a", "b", "c", "d", "e"].map(str::to_owned);
    assert_eq!(safety::refusal(&keys), "Not trusted: its settings can run commands (a, b, c, … 2 more)");
}

#[test]
fn the_reason_of_a_failure_is_one_line() {
    let push =
        "To github.com:a/b\n ! [rejected]        main -> main (fetch first)\nerror: failed to push some refs";
    assert_eq!(reason(push), "! [rejected]        main -> main (fetch first)");
    assert_eq!(reason("hint: x\nfatal: no upstream\n"), "fatal: no upstream");
    assert_eq!(reason(" \nsomething\n"), "something");
    assert_eq!(reason(""), "git failed without saying why");
}

#[test]
fn settings_that_point_elsewhere_are_seen() {
    for config in [
        "[core]\nworktree = //host/x",
        "[core] WORKTREE=\\\\\\\\host",
        "worktree = \" //host\"",
        "[Include]\npath=x",
        // どの項目でも
        "[mailmap]\n\tfile = //host/x",
        "[mailmap]file=\"\"//host/x",
        "[core]\n\tattributesFile = \"\\\\\\\\host\\\\x\"",
        "[core]\n\tattributesFile = /\\\\host/x",
        "[diff]\n\torderFile = /\\\n/host/x",
        "[diff \"a=b\"] x = 1\n[a \"=\"] [diff] orderFile = //host/x",
        "[core]\n\texcludesFile = :(optional)//host/x",
    ] {
        assert!(safety::reads_elsewhere(config), "{config}");
    }
    for config in [
        "",
        "[core]\n\tworktree = ../../../sub",
        "[extensions]\n\tworktreeConfig = true",
        "worktree = C:/x",
        "[remote \"origin\"]\n\turl = https://host/x.git\n\tpushurl = //nas/x.git",
        "[core]\n\teditor = \"C:\\\\Program Files\\\\x.exe\"",
        "[url \"https://a/\"]\n\tinsteadOf = a:",
    ] {
        assert!(!safety::reads_elsewhere(config), "{config}");
    }
    assert_eq!(risky(&[("local", "core.excludesfile", "//host/x")]), ["core.excludesfile"]);
    assert_eq!(risky(&[("local", "core.excludesfile", "x"), ("local", "mailmap.file", "x")]), [""; 0]);
    assert_eq!(risky(&[("local", "diff.orderFile", "//host/x")]), ["diff.orderFile"]);
}
