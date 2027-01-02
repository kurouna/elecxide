//! エージェントのサイドバーを、本物のプロセスと通しで動かす。相手は、決まった返事をする短いスクリプト。

use std::fs;

use editor::{Cells, Input};
use host::Session;
use serde_json::json;
use testkit::SIZES;

use crate::session::{Running, start_in};

/// 頼みの名前だけを見て答える。番号は、頼んだ順に付くものを使う。一覧は 0 から、会話は 1 から始まる。
const WINDOWS: &str = r#"@echo off
setlocal enabledelayedexpansion
set n=
:next
set "line="
set /p line=
if not defined line exit /b 0
set "line=!line:"=!"
if "!line:initialize=!" neq "!line!" (
    if "!line:id:0=!" neq "!line!" (set id=0) else (set id=1)
    echo {"jsonrpc":"2.0","id":!id!,"result":{"protocolVersion":1,"agentCapabilities":{"loadSession":true,"sessionCapabilities":{"list":{}}}}}
)
if "!line:session/list=!" neq "!line!" echo {"jsonrpc":"2.0","id":1,"result":{"sessions":[{"sessionId":"s1","cwd":"HERE","title":"Fix it","updatedAt":"2027-01-02T03:04:05Z"}]}}
if "!line:session/load=!" neq "!line!" (
    echo {"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"from before"}}}}
    echo {"jsonrpc":"2.0","id":2,"result":{}}
)
if "!line:session/prompt=!" neq "!line!" (
    echo {"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"and now"}}}}
    echo {"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}
)
goto next
"#;

const UNIX: &str = r#"while read -r line; do
case "$line" in
*initialize*)
    case "$line" in *'"id":0'*) id=0 ;; *) id=1 ;; esac
    echo '{"jsonrpc":"2.0","id":'$id',"result":{"protocolVersion":1,"agentCapabilities":{"loadSession":true,"sessionCapabilities":{"list":{}}}}}' ;;
*session/list*)
    echo '{"jsonrpc":"2.0","id":1,"result":{"sessions":[{"sessionId":"s1","cwd":"HERE","title":"Fix it","updatedAt":"2027-01-02T03:04:05Z"}]}}' ;;
*session/load*)
    echo '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"from before"}}}}'
    echo '{"jsonrpc":"2.0","id":2,"result":{}}' ;;
*session/prompt*)
    echo '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"and now"}}}}'
    echo '{"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}' ;;
esac
done
"#;

fn with_agent() -> Running {
    let dir = tempfile::tempdir().expect("dir");
    let root = dir.path().to_owned();
    let (name, script) = if cfg!(windows) { ("agent.cmd", WINDOWS) } else { ("agent.sh", UNIX) };
    let here = root.to_string_lossy().replace('\\', "\\\\");
    fs::write(root.join(name), script.replace("HERE", &here)).expect("script");
    let line = format!("{} \"{}\"", if cfg!(windows) { "call" } else { "sh" }, root.join(name).display());
    let config = json!({ "agent": "Fake", "agentServers": { "Fake": line }, "agentTrustedFolders": [root] });
    fs::write(root.join("config.json"), config.to_string()).expect("config");
    fs::write(root.join("a.txt"), "x").expect("write");
    let mut r = start_in(dir, &["a.txt"], Box::new(host::engine_of));
    // サイドバーの入る広さ
    let size = Input::Resize { width: 1200., height: 800., line_height: 20., sizes: SIZES };
    let _ = r.session.handle(size, &mut r.host);
    r
}

/// 出ているペインのどれかに、`text` があるか。
fn shows(session: &Session, text: &str) -> bool {
    let editor = session.editor();
    let panes = editor.frame(&Cells { tab_width: 4 }).windows.into_iter();
    panes
        .filter_map(|pane| editor.buffer_of(pane.buffer))
        .any(|buffer| buffer.text().to_string().contains(text))
}

/// 一覧を見て、選び、前の話を見て、続きを話す。
#[test]
fn a_past_conversation_goes_on() {
    let mut r = with_agent();
    r.until("読み込み", |s| s.editor().buffer().name == "a.txt");
    // フォルダを調べ終わるまでは、断られる
    crate::wait_until("問い", || {
        r.session.poll(&mut r.host);
        r.run("agent-resume-conversation");
        r.session.editor().prompt().is_some()
    });
    r.until("一覧", |s| s.editor().can_accept(0));
    r.keys("Enter");
    r.until("前の話", |s| shows(s, "from before"));
    r.keys("g o Enter");
    r.until("返事", |s| shows(s, "and now"));
    assert!(shows(&r.session, "go") && !shows(&r.session, "does not remember"));
    r.end();
}
