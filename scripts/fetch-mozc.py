"""Windows 版に入れて配る Mozc を、`vendor/mozc` に置く。

    python scripts/fetch-mozc.py

版と SHA-256 は `mozc-manifest.json` が決める (elecxzy と同じ形)。同じ版があれば何もしない。
取ってきた zip から、`mozc_emacs_helper.exe` と `LICENSES/` だけを取り出す。取り出したものは動かさない。
"""

import io
import json
import re
import shutil
import sys
import zipfile
from pathlib import Path

import download

ROOT = Path(__file__).resolve().parent.parent
RELEASES = "https://github.com/kurouna/mozc-emacs-standalone/releases/download/"
EXE = "mozc_emacs_helper.exe"
# 学習の場所を渡せるのは、この版から。渡せないと、利用者の Emacs のものを使ってしまう
OLDEST = (0, 0, 5)
STAMP = ".version"


def manifest_of(root):
    about = json.loads((root / "mozc-manifest.json").read_text("utf-8"))
    version = re.fullmatch(r"v(\d+)\.(\d+)\.(\d+)", about["version"])
    good = {
        "version": version and tuple(map(int, version.groups())) >= OLDEST,
        "url": about["url"].startswith(RELEASES),
        "sha256": re.fullmatch(r"[0-9a-f]{64}", about["sha256"]),
        "size": type(about["size"]) is int and about["size"] > 0,
    }
    wrong = [name for name, is_good in good.items() if not is_good]
    if wrong:
        sys.exit(f"mozc-manifest.json の {'、'.join(wrong)} が正しくない")
    return about


def wanted(names):
    """取り出すもの。左が zip の中の名前、右が置く名前。

    置く名前は、決めた形のものだけにする。形の違うものが 1 つでもあれば、取り出さないものでも断る。
    """
    found, places = {}, []
    for name in names:
        # 中身は、版の名前の付いた 1 つのフォルダに入っている
        parts = name.removesuffix("/").split("/")
        if not all(re.fullmatch(r"\w[\w.+-]*", part) for part in parts):
            sys.exit(f"zip に、名前のおかしいものがある: {name}")
        if not name.endswith("/") and (parts[1:] == [EXE] or (parts[1:2] == ["LICENSES"] and len(parts) > 2)):
            found[name] = "/".join(parts[1:])
            places.append(found[name])
    if EXE not in places or not any(place.startswith("LICENSES/") for place in places):
        sys.exit(f"zip に、{EXE} か LICENSES が無い")
    if len({place.lower() for place in places}) < len(places):
        sys.exit("zip に、同じ所に置くものが 2 つある")
    return found


def is_placed(vendor, digest):
    stamp = vendor / STAMP
    has_all = (vendor / EXE).is_file() and any((vendor / "LICENSES").glob("*"))
    return has_all and stamp.is_file() and stamp.read_bytes().strip() == digest.encode()


def place(vendor, content, digest):
    """隣に作ってから入れ替える。途中で止まっても、半端なものを `vendor` に残さない。"""
    made, old = vendor.with_name(f"{vendor.name}.new"), vendor.with_name(f"{vendor.name}.old")
    with zipfile.ZipFile(io.BytesIO(content)) as archive:
        files = {target: archive.read(name) for name, target in wanted(archive.namelist()).items()}
    try:
        for left in (made, old):
            if left.exists():
                shutil.rmtree(left)
        for target, data in files.items():
            (made / target).parent.mkdir(parents=True, exist_ok=True)
            (made / target).write_bytes(data)
        (made / STAMP).write_text(f"{digest}\n", "utf-8")
        if vendor.exists():
            vendor.rename(old)
        try:
            made.rename(vendor)
        except OSError:
            # 書いたばかりの exe を、ウイルス対策のプログラムがつかんでいることがある
            if old.exists():
                old.rename(vendor)
            raise
    except PermissionError as error:
        sys.exit(f"{error.filename or vendor} を使っているプログラムがある。elecxide を閉じてから、やり直す")
    shutil.rmtree(old, ignore_errors=True)


def fetch(root, read=download.read):
    about = manifest_of(root)
    vendor = root / "vendor/mozc"
    if is_placed(vendor, about["sha256"]):
        print(f"Mozc {about['version']} は、もう vendor/mozc にある")
        return
    content = read(about["url"])
    if len(content) != about["size"]:
        sys.exit(f"{about['asset']} の大きさが、決めたものと違う")
    download.check(about["asset"], content, about["sha256"])
    place(vendor, content, about["sha256"])
    print(f"Mozc {about['version']} を vendor/mozc に置いた")


if __name__ == "__main__":
    fetch(ROOT)
