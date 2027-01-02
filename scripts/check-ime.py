"""本物の elecxide に本物の打鍵を届けて、かな漢字変換ができるかを確かめる。CI の使い捨ての計算機で走らせる。

    python scripts/check-ime.py {os,mozc} プログラム

`os` は OS の IME、`mozc` は同梱の Mozc (Windows だけ)。OS の入力の設定を変え、今の画面に打つので、使っている PC では走らせない。

変換の中身は IME の仕事なので、どの IME でも同じになる語で、elecxide との継ぎ目だけを見る。
"""

import json
import os
import platform
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "target/ime"
SYSTEM = platform.system()
LIMIT = 60
# 打つ間。人より速く打つと、IME が変換し終える前に次のキーが届く
PACE = 0.15


class Linux:
    """IBus と Anthy。X11 の打鍵として届ける。"""

    def prepare(self):
        pass

    def press(self, key):
        names = {"Space": "space", "Enter": "Return"}
        *control, key = key.split("-")
        run("xdotool", "key", "--clearmodifiers", "+".join(["ctrl"] * len(control) + [names.get(key, key)]))

    def focus(self, _):
        run("xdotool", "search", "--sync", "--onlyvisible", "--class", "elecxide", "windowactivate", "--sync")

    def shoot(self, path):
        run("import", "-window", "root", path)


class Mac:
    """macOS に付いている日本語入力。"""

    CODES = {"Space": 49, "Enter": 36, **dict(zip("asdfhgzxcv", range(10))), "b": 11, "e": 14, "i": 34, "n": 45, "o": 31, "u": 32}

    def prepare(self):
        run("swift", ROOT / "scripts/macos/select-japanese.swift")

    def press(self, key):
        *control, key = key.split("-")
        using = " using control down" if control else ""
        run("osascript", "-e", f'tell application "System Events" to key code {self.CODES[key]}{using}')

    def focus(self, process):
        script = f"set frontmost of (first process whose unix id is {process.pid}) to true"
        run("osascript", "-e", f'tell application "System Events" to {script}')

    def shoot(self, path):
        run("screencapture", "-x", path)


class Windows:
    """Microsoft IME。入れて選ぶのは CI がする。"""

    CODES = {"Space": 0x20, "Enter": 0x0D, "\\": 0xDC}
    CONTROL = 0x11
    KEY_UP = 2

    def prepare(self):
        import ctypes

        self.user = ctypes.WinDLL("user32")

    def press(self, key):
        *control, key = key.split("-")
        codes = [self.CONTROL] * len(control) + [self.CODES.get(key) or ord(key.upper())]
        for code, up in [(c, 0) for c in codes] + [(c, self.KEY_UP) for c in reversed(codes)]:
            self.user.keybd_event(code, self.user.MapVirtualKeyW(code, 0), up, 0)

    def focus(self, process):
        script = f"(New-Object -ComObject WScript.Shell).AppActivate({process.pid})"
        run("powershell", "-NoProfile", "-Command", script)

    def shoot(self, path):
        script = (
            "Add-Type -A System.Windows.Forms, System.Drawing;"
            "$s = [Windows.Forms.Screen]::PrimaryScreen.Bounds;"
            "$b = New-Object Drawing.Bitmap $s.Width, $s.Height;"
            "[Drawing.Graphics]::FromImage($b).CopyFromScreen(0, 0, 0, 0, $b.Size);"
            f"$b.Save('{path}')"
        )
        run("powershell", "-NoProfile", "-Command", script)


def run(*command):
    subprocess.run(command, check=True, timeout=LIMIT * 2)


def wait(what, is_so):
    limit = time.monotonic() + LIMIT
    while not is_so():
        assert time.monotonic() < limit, f"{what}: 起きない"
        time.sleep(0.2)


def main():
    engine, program = sys.argv[1:]
    assert engine in ("os", "mozc")
    assert os.environ.get("CI"), "使っている PC では走らせない"
    OUT.mkdir(parents=True, exist_ok=True)
    screen = {"Linux": Linux, "Darwin": Mac, "Windows": Windows}[SYSTEM]()
    screen.prepare()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as temp:
        temp = Path(temp)
        config, file = temp / "config", temp / "a.txt"
        config.mkdir()
        settings = {"japaneseInputMethod": "mozc"} if engine == "mozc" else {}
        (config / "config.json").write_text(json.dumps(settings), "utf-8")
        file.write_text("", "utf-8")

        def press(keys):
            for key in keys.split():
                screen.press(key)
                time.sleep(PACE)

        def saved():
            press("C-x C-s")
            time.sleep(2)
            return file.read_text("utf-8")

        with open(OUT / f"{engine}.log", "wb") as log:
            running = subprocess.Popen([program, "--config-dir", config, file], stdout=log, stderr=log)
            try:
                time.sleep(15)
                screen.focus(running)
                time.sleep(2)
                screen.shoot(OUT / f"{engine}-0.png")
                # Windows では、OS の IME も elecxide のキーで入る
                if SYSTEM == "Windows":
                    press("C-\\")
                press("n i h o n g o")
                time.sleep(1)
                screen.shoot(OUT / f"{engine}-1.png")
                press("Space")
                time.sleep(1)
                screen.shoot(OUT / f"{engine}-2.png")
                press("Enter")
                press("d e s u Enter")
                text = saved()
                print(ascii(text), text)
                screen.shoot(OUT / f"{engine}-3.png")
            finally:
                running.kill()
                running.wait()
                print((OUT / f"{engine}.log").read_text("utf-8", "replace"), flush=True)
        assert text == "日本語です", text


main()
