"""紹介の絵のための、見本のエージェント。決まった返事をし、題材のファイルを本当に書き換える。外とはつながらない。

`readme` の筋書き (`crates/app/examples/demo/reels/readme.rs`) が、Agent Client Protocol で話す。
"""

import json
import sys
from pathlib import Path

WAS, NOW = ("const CONCERT_PITCH: f64 = %s;" % hertz for hertz in ("442.0", "440.0"))


def send(message):
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", **message}) + "\n")
    sys.stdout.flush()


def update(what, **body):
    body = {"sessionUpdate": what, **body}
    send({"method": "session/update", "params": {"sessionId": "demo", "update": body}})


def say(text):
    update("agent_message_chunk", content={"type": "text", "text": text})


def tool(number, kind, title, path, line, content=()):
    update(
        "tool_call",
        toolCallId=str(number),
        kind=kind,
        title=title,
        status="completed",
        locations=[{"path": str(path), "line": line}],
        content=list(content),
    )


def work(folder):
    path = folder / "src" / "scale.rs"
    source = path.read_text(encoding="utf-8")
    update("session_info_update", title="Concert pitch")
    say("It is 442 Hz now. I will fix it.\n\n")
    tool(1, "read", "the notes", path, 4)
    change = {"type": "diff", "path": str(path), "oldText": WAS, "newText": NOW}
    tool(2, "edit", "the pitch", path, 4, [change])
    path.write_text(source.replace(WAS, NOW), encoding="utf-8", newline="\n")
    say("Done: `A` is **440 Hz** again.")


def main():
    sys.stdin.reconfigure(encoding="utf-8")
    folder = Path()
    for line in sys.stdin:
        message = json.loads(line)
        method, number = message.get("method"), message.get("id")
        result = {}
        if method == "initialize":
            result = {"protocolVersion": 1, "agentCapabilities": {}}
        elif method == "session/new":
            folder, result = Path(message["params"]["cwd"]), {"sessionId": "demo"}
        elif method == "session/prompt":
            work(folder)
            result = {"stopReason": "end_turn"}
        if number is not None and method:
            send({"id": number, "result": result})


main()
