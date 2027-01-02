"""`scripts/package.py` の作ったものを起こして、ウィンドウを出したまま動き続けるかを確かめる。macOS と Linux 用。

    python scripts/check-start.py [プログラム]

言わなければ、macOS は dmg の中のもの、Linux は AppImage。deb は、入れてから `elecxide` と言う。

画面の写しを `target/dist/screen.png` に残す。Linux では、何かを描いたことも確かめる。macOS は、写す許可が無いことがある。
"""

import platform
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DIST = ROOT / "target/dist"
IS_MAC = platform.system() == "Darwin"
SECONDS = 20
# Intel 用のものを Apple の CPU で初めて起こすと、すべて訳し終えるまで始まらない
SLOWEST = 300


def unpacked(temp):
    """dmg を開き、中の `.app` を、使う人と同じように写す。"""
    [image] = DIST.glob("*.dmg")
    disk = temp / "disk"
    subprocess.run(["hdiutil", "attach", image, "-nobrowse", "-readonly", "-mountpoint", disk], check=True)
    try:
        assert (disk / "Applications").is_symlink(), "入れる先が無い"
        subprocess.run(["ditto", disk / "elecxide.app", temp / "elecxide.app"], check=True)
    finally:
        # 調べているものがあると、すぐには外せない。外せなくても、中の失敗を隠さない
        for wait in (1, 3, 10):
            if subprocess.run(["hdiutil", "detach", disk, "-force"]).returncode == 0:
                break
            time.sleep(wait)
    return temp / "elecxide.app/Contents/MacOS/elecxide"


def shoot():
    """画面を写す。macOS は、写す許可を待ったまま返らないこともあるので、撮れなくてもよい。"""
    command = ["screencapture", "-x"] if IS_MAC else ["import", "-window", "root"]
    try:
        subprocess.run([*command, DIST / "screen.png"], check=True, timeout=60)
    except subprocess.SubprocessError as error:
        if not IS_MAC:
            raise
        print(f"画面を写せない: {error}", file=sys.stderr)


def main():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as temp:
        temp = Path(temp)
        if len(sys.argv) > 1:
            program = sys.argv[1]
        elif IS_MAC:
            program = unpacked(temp)
        else:
            [program] = DIST.glob("*.AppImage")
            # 落としたものには、実行できる印が無い
            program.chmod(0o755)
        file = temp / "hello.rs"
        file.write_text('fn main() {\n    println!("hello");\n}\n', "utf-8")
        with open(DIST / "start.log", "wb") as log:
            running = subprocess.Popen(
                [program, "--config-dir", temp / "config", file], stdout=log, stderr=log, cwd=temp
            )
            try:
                # 設定のフォルダができれば、始まっている
                limit = time.monotonic() + SLOWEST
                while not (temp / "config").is_dir() and running.poll() is None and time.monotonic() < limit:
                    time.sleep(1)
                try:
                    ended = running.wait(SECONDS)
                except subprocess.TimeoutExpired:
                    ended = None
                if ended is None:
                    shoot()
            finally:
                # 途中で落ちても、動かしたままにしない。展開した所も消せなくなる
                running.kill()
                running.wait()
                print((DIST / "start.log").read_text("utf-8", "replace"), flush=True)
        if ended is not None:
            sys.exit(f"ひとりでに終わった: {ended}")
        if not IS_MAC:
            count = ["identify", "-format", "%k", DIST / "screen.png"]
            colors = int(subprocess.run(count, check=True, capture_output=True, text=True).stdout)
            # 動いていても、何も描けないことがある。文字をなめらかに描けば、色はもっと多い
            assert colors > 10, f"画面が空のまま: {colors} 色"
        assert (temp / "config").is_dir(), f"{SLOWEST} 秒待っても始まらない"
    print("起こして、動き続ける: 良い")


main()
