"""`scripts/package.py` の作ったインストーラーを、仮のフォルダに入れて確かめる。もう入れてあれば、触らずに終わる。

    python scripts/windows/check-installer.py
"""

import os
import subprocess
import sys
import tempfile
import time
import winreg
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
KEYS = [r"Software\Microsoft\Windows\CurrentVersion\Uninstall\elecxide", r"Software\elecxide"]
MENU = Path(os.environ["APPDATA"]) / r"Microsoft\Windows\Start Menu\Programs\elecxide.lnk"
CREATE_SUSPENDED = 4
BUSY = 2


def exists(key):
    try:
        winreg.CloseKey(winreg.OpenKey(winreg.HKEY_CURRENT_USER, key))
        return True
    except OSError:
        return False


def files(folder):
    return {path.relative_to(folder).as_posix() for path in folder.rglob("*") if path.is_file()}


def main():
    [setup] = (ROOT / "target/dist").glob("*-setup.exe")
    [staged] = (path for path in (ROOT / "target/dist").iterdir() if path.is_dir())
    if MENU.exists() or any(map(exists, KEYS)):
        sys.exit("elecxide が入っているので、確かめない")
    with tempfile.TemporaryDirectory() as temp:
        folder = Path(temp) / "elecxide"
        program, uninstall = folder / "elecxide.exe", folder / "uninstall.exe"
        # `/D` は、空白があっても引用符を付けない
        install = f'"{setup}" /S /D={folder}'
        try:
            assert subprocess.run(install).returncode == 0
            assert files(folder) == files(staged) | {"uninstall.exe"}
            assert MENU.exists() and all(map(exists, KEYS))

            mine = folder / "mine.txt"
            mine.write_text("mine", "utf-8")
            assert subprocess.run(install).returncode == 0, "入れ直し"

            # 動いている間は、断って何も変えない。止めたまま起こすので、ウィンドウは出ず、学習にも触らない
            helper = [folder / "mozc/mozc_emacs_helper.exe", f"--profile_dir={Path(temp) / 'profile'}"]
            for command in ([program], helper):
                running = subprocess.Popen(command, creationflags=CREATE_SUSPENDED)
                try:
                    assert subprocess.run(install).returncode == BUSY, command
                    assert subprocess.run(f'"{uninstall}" /S _?={folder}').returncode == BUSY, command
                    assert files(folder) == files(staged) | {"uninstall.exe", "mine.txt"}
                finally:
                    running.kill()
                    running.wait()

            subprocess.run([uninstall, "/S"], check=True)
            # 自分を消すために、写しを起こしてすぐ返ってくる
            for _ in range(100):
                if files(folder) == {"mine.txt"} and not MENU.exists() and not any(map(exists, KEYS)):
                    break
                time.sleep(0.2)
            assert files(folder) == {"mine.txt"}, files(folder)
            assert not MENU.exists() and not any(map(exists, KEYS))
        finally:
            # 途中で落ちても、メニューと登録を、確かめた PC に残さない
            if uninstall.exists():
                subprocess.run(f'"{uninstall}" /S _?={folder}')
    print("入れる、入れ直す、動作中は断る、消す: 良い")


main()
