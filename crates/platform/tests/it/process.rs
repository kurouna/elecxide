//! 子プロセスと、それが起こしたもの。

use std::io::{Read, Write, sink};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use platform::Tree;

/// 固まったことを見つけるためだけの待ち時間と、それより長く動くもの。
const LIMIT: Duration = Duration::from_secs(120);
const ENDLESS: u32 = 300;

/// 孫が `seconds` 秒動く。
fn long(seconds: u32, spawn: fn(&mut Command) -> std::io::Result<(Child, Tree)>) -> (Child, Tree) {
    let count = seconds + 1;
    let line =
        if cfg!(windows) { format!("ping -n {count} 127.0.0.1") } else { format!("sleep {seconds}; true") };
    let mut command = platform::command_line(&line);
    command.stdin(Stdio::null()).stdout(Stdio::piped());
    platform::hide_console(&mut command);
    spawn(&mut command).expect("spawn")
}

/// 孫が残っていれば、出力は閉じない。
fn is_soon_over(mut child: Child) -> bool {
    let started = Instant::now();
    let mut output = child.stdout.take().expect("pipe");
    std::io::copy(&mut output, &mut sink()).expect("read");
    child.wait().expect("wait");
    started.elapsed() < LIMIT
}

#[test]
fn a_whole_tree_is_ended() {
    let (child, tree) = long(ENDLESS, Tree::spawn);
    tree.kill();
    assert!(is_soon_over(child));
}

#[cfg(windows)]
#[test]
fn a_tied_tree_ends_with_its_owner() {
    let (child, tree) = long(ENDLESS, Tree::spawn_tied);
    drop(tree);
    assert!(is_soon_over(child));
}

#[cfg(windows)]
#[test]
fn a_released_tree_goes_on() {
    let (mut child, tree) = long(1, Tree::spawn_tied);
    tree.release();
    drop(tree);
    assert!(child.wait().expect("wait").success(), "自分で終わるまで動く");
}

/// 囲みや記号を、シェルが読むとおりに渡す。元: elecxzy `shellExecUtils.test.ts` の `buildShellExecPlan`
#[test]
fn a_line_reaches_the_shell_as_it_was_typed() {
    let run = |line: &str| {
        let mut command = platform::command_line(line);
        platform::hide_console(&mut command);
        let done = command.output().expect("run");
        String::from_utf8_lossy(&done.stdout).replace("\r\n", "\n")
    };
    assert_eq!(run("echo one&& echo two"), "one\ntwo\n");
    if cfg!(windows) {
        assert_eq!(run(r#"echo "a b" c"#), "\"a b\" c\n");
        assert_eq!(run(r#""%COMSPEC%" /c "echo x""#), "x\n");
    }
}

#[test]
fn a_shell_reads_lines_until_its_input_ends() {
    let mut command = platform::shell();
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    platform::hide_console(&mut command);
    let (mut child, _tree) = Tree::spawn_tied(&mut command).expect("spawn");
    let mut input = child.stdin.take().expect("pipe");
    input.write_all(b"echo a1b\n").expect("write");
    drop(input);
    let mut said = String::new();
    let mut output = child.stdout.take().expect("pipe");
    output.read_to_string(&mut said).expect("read");
    child.wait().expect("wait");
    assert!(said.contains("a1b"), "{said}");
}

#[test]
fn the_old_encoding_is_a_known_name() {
    assert!(platform::legacy_encoding().is_ascii());
}

#[test]
fn programs_are_looked_for_on_the_path() {
    let shell = if cfg!(windows) { "cmd" } else { "sh" };
    assert!(platform::is_on_path(shell) && platform::is_on_path(&format!("  \"{shell}\" -c x")));
    for line in ["no-such-program-here -p", "", "./no-such-program-here"] {
        assert!(!platform::is_on_path(line), "{line}");
    }
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("a b.cmd"), "").expect("write");
    let full = format!("\"{}\" x", dir.path().join("a b.cmd").display());
    assert!(platform::is_on_path(&full), "{full}");
}

/// 設定の場所を環境で決める OS では、子に別の場所を使わせられる。使わせられないなら、そう言う。
#[test]
fn a_child_can_be_given_another_place_for_settings() {
    let mut command = Command::new("none");
    let root = std::path::Path::new("/elecxide/settings");
    let is_moved = platform::move_settings(&mut command, root);
    assert_eq!(is_moved, cfg!(target_os = "linux"));
    let given =
        |name: &str| command.get_envs().any(|(n, value)| n == name && value == Some(root.as_os_str()));
    assert_eq!((given("XDG_CONFIG_HOME"), given("HOME")), (is_moved, is_moved));
}
