"""`scripts/package.py` の作ったものを展開し、起こして、ウィンドウを出したまま動き続けるかを確かめる。macOS と Linux 用。

    python scripts/check-start.py

画面の写しを `target/dist/screen.png` に残す。見て確かめるためのもので、撮れなくても落とさない。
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
            time.sleep(SECONDS)
            ended = running.poll()
            shoot = ["screencapture", "-x"] if IS_MAC else ["import", "-window", "root"]
            try:
                subprocess.run([*shoot, DIST / "screen.png"], check=False, timeout=60)
            except (OSError, subprocess.TimeoutExpired) as error:
                print(f"画面は撮れなかった: {error}")
            running.kill()
            running.wait()
        print((DIST / "start.log").read_text("utf-8", "replace"))
        if ended is not None:
            sys.exit(f"{SECONDS} 秒のうちに終わった: {ended}")
        # 設定のフォルダができていれば、ウィンドウを開く所まで進んでいる
        assert (temp / "config").is_dir(), "設定のフォルダが無い"
    print("起こして、動き続ける: 良い")


main()
