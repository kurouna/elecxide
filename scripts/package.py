"""配布物を `target/dist` に作る。動かした OS のものができる。

    python scripts/package.py [--target x86_64-apple-darwin] [--nsis makensis.exe]

- Windows: zip と、インストーラー。NSIS は、引数、PATH、いつもの置き場所、electron-builder が置いたものの順に探し、無ければ zip だけを作る。
- macOS: `elecxide.app` を入れた zip。`--target` で、もう一方の CPU のものも作れる。
- Linux: tar.gz。動くのは、作った所と同じか、それより新しい glibc の上だけ。
"""

import argparse
import os
import platform
import plistlib
import re
import shlex
import shutil
import struct
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DIST = ROOT / "target/dist"
NAME = "elecxide"
# 手元の組み立てとは分ける。渡すものが違うので、混ぜると行き来のたびにすべて組み立て直すことになる
BUILD = "target/package"
SYSTEM = {"Windows": "windows", "Darwin": "macos", "Linux": "linux"}[platform.system()]
if SYSTEM == "macos":
    # 画面を描くもの (Metal のシェーダー) には、組み立てた場所が必ず書き込まれ、消す方法が無い。ホームの外で組み立てる
    BUILD = "/tmp/elecxide-package"
# これより古い macOS では動かない。GPUI のシェーダーが 12 から
OLDEST_MACOS = "12.0"
LICENSES = {"LICENSE": "LICENSE", "LICENSES-THIRD-PARTY.txt": "LICENSES-THIRD-PARTY.txt"}


def build(target):
    """組み立てた実行ファイルを返す。

    コンパイラは、落ちたときに見せるためにソースの場所を書き込む。そこにある利用者の名前を、配るものに残さない。
    """
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    # 後のものが勝つ
    places = [(Path.home(), "home"), (cargo, "cargo"), (ROOT, NAME)]
    flags = [f"--remap-path-prefix={place}=/{name}" for place, name in places]
    # C の `assert` も場所を書き込む。`assert` は残し、場所だけを縮める
    if SYSTEM == "windows":
        trimmed = [f"/d1trimfile:{cargo}{os.sep}"]
    else:
        trimmed = [f"-ffile-prefix-map={place}=/{name}" for place, name in places]
    environment = os.environ | {
        "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags),
        "CFLAGS": shlex.join(trimmed),
        "CXXFLAGS": shlex.join(trimmed),
        "CC_SHELL_ESCAPED_FLAGS": "1",
        "MACOSX_DEPLOYMENT_TARGET": OLDEST_MACOS,
    }
    command = ["cargo", "build", "--release", "-p", "app", "--target-dir", BUILD, "--target", target]
    subprocess.run(command, cwd=ROOT, env=environment, check=True)

    program = ROOT / BUILD / target / "release" / (NAME + (".exe" if SYSTEM == "windows" else ""))
    if SYSTEM != "windows":
        # 関数の名前の表。動くのには要らない
        subprocess.run(["strip", program], check=True)
    content = program.read_bytes()
    for home in {str(Path.home()), Path.home().as_posix()}:
        for name in (home.encode(code) for code in ("utf-8", "utf-16-le")):
            found = re.search(re.escape(name) + rb"[\x00\x20-\x7e]{0,200}", content, re.I)
            if found:
                sys.exit(f"実行ファイルに {home} が残っている: {found[0]}")
    return program


def staged(folder, files):
    """`files` (左が元、右が配布物の中) を 1 つのフォルダに並べ、その中のファイルを返す。"""
    shutil.rmtree(folder, ignore_errors=True)
    for source, target in files.items():
        source, target = ROOT / source, folder / target
        target.parent.mkdir(parents=True, exist_ok=True)
        if source.is_dir():
            # 更新の手順のメモは、使う人には要らない
            shutil.copytree(source, target, ignore=shutil.ignore_patterns("README.md"))
        else:
            shutil.copy2(source, target)
    return sorted(path for path in folder.rglob("*") if path.is_file())


def makensis(asked):
    usual = Path(os.environ.get("ProgramFiles(x86)", "")) / "NSIS/makensis.exe"
    asked = asked or shutil.which("makensis") or (usual.is_file() and usual)
    cache = Path(os.environ.get("LOCALAPPDATA", "")) / "electron-builder/Cache/nsis"
    found = [Path(asked)] if asked else sorted(cache.glob("nsis-3*/Bin/makensis.exe"))
    return found[-1] if found else None


def removal(folder, files):
    """入れたものだけを消す、NSIS の行。"""
    parents = {parent for path in files for parent in path.relative_to(folder).parents if parent.name}
    lines = [f'Delete "$INSTDIR\\{path.relative_to(folder)}"' for path in files]
    lines += [f'RMDir "$INSTDIR\\{parent}"' for parent in sorted(parents, key=lambda p: -len(p.parts))]
    return "\n".join(lines) + "\n"


def for_windows(program, title, version, options):
    folder = DIST / title
    files = staged(folder, {program: f"{NAME}.exe", **LICENSES, "vendor/mozc": "mozc"})
    archive = DIST / f"{title}.zip"
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as out:
        for path in files:
            out.write(path, Path(title) / path.relative_to(folder))

    nsis = makensis(options.nsis)
    if not nsis:
        print("NSIS が無いので、インストーラーは作らない")
        return [archive]
    remove = DIST / "remove.nsh"
    remove.write_text(removal(folder, files), "utf-8-sig")
    setup = DIST / f"{title}-setup.exe"
    values = {
        "VERSION": version,
        "SOURCE": folder,
        "OUTPUT": setup,
        "REMOVE": remove,
        "ICON": ROOT / "assets/icons/elecxide.ico",
        "SIZE": sum(path.stat().st_size for path in files) // 1024,
    }
    script = ROOT / "scripts/windows/installer.nsi"
    defines = [f"/D{name}={value}" for name, value in values.items()]
    subprocess.run([nsis, "/V2", "/WX", "/INPUTCHARSET", "UTF8", *defines, script], check=True)
    return [archive, setup]


def picture():
    """`elecxide.ico` の中の、いちばん大きい絵。それだけが PNG で入っている。"""
    ico = (ROOT / "assets/icons/elecxide.ico").read_bytes()
    places = (struct.unpack_from("<2I", ico, 6 + 16 * i + 8) for i in range(ico[4]))
    return next(ico[at : at + size] for size, at in places if ico[at:].startswith(b"\x89PNG"))


def for_macos(program, title, version, options):
    app = DIST / title / f"{NAME}.app"
    inside = f"{NAME}.app/Contents"
    licenses = {source: f"{inside}/Resources/{name}" for source, name in LICENSES.items()}
    staged(DIST / title, {program: f"{inside}/MacOS/{NAME}", **licenses})
    drawn = DIST / "icon.png"
    drawn.write_bytes(picture())
    icon = app / f"Contents/Resources/{NAME}.icns"
    subprocess.run(["sips", "-s", "format", "icns", drawn, "--out", icon], check=True, capture_output=True)
    about = {
        "CFBundleName": NAME,
        "CFBundleDisplayName": NAME,
        "CFBundleIdentifier": f"io.github.kurouna.{NAME}",
        "CFBundleExecutable": NAME,
        "CFBundleIconFile": NAME,
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": version,
        "LSMinimumSystemVersion": OLDEST_MACOS,
        "NSHighResolutionCapable": True,
    }
    (app / "Contents/Info.plist").write_bytes(plistlib.dumps(about))
    # 開発者の証明書は無い。署名がまったく無いと、Apple の CPU では動かない
    subprocess.run(["codesign", "--force", "--sign", "-", app], check=True)
    subprocess.run(["codesign", "--verify", "--strict", app], check=True)
    archive = DIST / f"{title}.zip"
    # 実行できる印を残す
    subprocess.run(["ditto", "-c", "-k", "--keepParent", app, archive], check=True)
    return [archive]


def for_linux(program, title, version, options):
    folder = DIST / title
    desktop = {f"scripts/linux/{NAME}.desktop": f"{NAME}.desktop", f"assets/icons/{NAME}.svg": f"{NAME}.svg"}
    staged(folder, {program: NAME, **LICENSES, **desktop})
    archive = DIST / f"{title}.tar.gz"

    def unnamed(entry):
        """作った人の名前を残さない。"""
        entry.uid = entry.gid = 0
        entry.uname = entry.gname = "root"
        return entry

    with tarfile.open(archive, "w:gz") as out:
        out.add(folder, title, filter=unnamed)
    return [archive]


def main():
    words = argparse.ArgumentParser()
    words.add_argument("--target", help="組み立てる先。言わなければ、この PC のもの")
    words.add_argument("--nsis", help="makensis.exe の場所")
    options = words.parse_args()
    about = subprocess.run(["rustc", "-vV"], cwd=ROOT, check=True, capture_output=True, text=True).stdout
    target = options.target or re.search(r"^host: (.+)$", about, re.M)[1]
    cpu = {"x86_64": "x64", "aarch64": "arm64"}[target.split("-")[0]]
    version = re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text("utf-8"), re.M)[1]
    # 途中で止まったときに、前のものを新しいものと取り違えない
    shutil.rmtree(DIST, ignore_errors=True)
    program = build(target)
    make = {"windows": for_windows, "macos": for_macos, "linux": for_linux}[SYSTEM]
    for path in make(program, f"{NAME}-{version}-{SYSTEM}-{cpu}", version, options):
        print(f"{path.relative_to(ROOT)}  {path.stat().st_size / 1e6:.1f} MB")


main()
