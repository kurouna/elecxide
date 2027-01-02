"""`scripts/package.py` の作ったものを展開し、起こして、ウィンドウを出したまま動き続けるかを確かめる。macOS と Linux 用。

    python scripts/check-start.py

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


def main():
    [archive] = DIST.glob("*.zip" if IS_MAC else "*.tar.gz")
    with tempfile.TemporaryDirectory() as temp:
        temp = Path(temp)
        unpack = ["ditto", "-x", "-k", archive, temp] if IS_MAC else ["tar", "-xzf", archive, "-C", temp]
        subprocess.run(unpack, check=True)
        inside = "elecxide.app/Contents/MacOS/elecxide" if IS_MAC else "*/elecxide"
        [program] = temp.glob(inside)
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
                shoot = ["screencapture", "-x"] if IS_MAC else ["import", "-window", "root"]
                # 終わっていたら、写しが撮れなくても、そちらのわけを伝える
                subprocess.run([*shoot, DIST / "screen.png"], check=ended is None and not IS_MAC, timeout=60)
            finally:
                # 途中で落ちても、動かしたままにしない。展開した所も消せなくなる
                running.kill()
                running.wait()
        print((DIST / "start.log").read_text("utf-8", "replace"))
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
