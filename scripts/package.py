"""Windows の配布物を `target/dist` に作る: zip と、インストーラー。

    python scripts/package.py [makensis.exe]

インストーラーを作る NSIS は、引数、PATH、いつもの置き場所、electron-builder が置いたものの順に探す。無ければ zip だけを作る。
"""

import hashlib
import os
import re
import shlex
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DIST = ROOT / "target/dist"
NAME = "elecxide"
# 手元の組み立てとは分ける。渡すものが違うので、混ぜると行き来のたびにすべて組み立て直すことになる
BUILD = "target/package"
# 配るもの。左がリポジトリの中、右が配布物の中
FILES = {
    f"{BUILD}/release/{NAME}.exe": f"{NAME}.exe",
    "LICENSE": "LICENSE",
    "LICENSES-THIRD-PARTY.txt": "LICENSES-THIRD-PARTY.txt",
    "vendor/mozc": "mozc",
}


def build():
    """コンパイラは、落ちたときに見せるためにソースの場所を書き込む。そこにある利用者の名前を、配るものに残さない。"""
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    # 後のものが勝つ
    places = [(Path.home(), "home"), (cargo, "cargo"), (ROOT, NAME)]
    flags = [f"--remap-path-prefix={place}=/{name}" for place, name in places]
    # C の `assert` も場所を書き込む。`assert` は残し、場所だけを縮める
    trimmed = shlex.quote(f"/d1trimfile:{cargo}{os.sep}")
    environment = os.environ | {
        "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags),
        "CFLAGS": trimmed,
        "CXXFLAGS": trimmed,
        "CC_SHELL_ESCAPED_FLAGS": "1",
    }
    command = ["cargo", "build", "--release", "-p", "app", "--target-dir", BUILD]
    subprocess.run(command, cwd=ROOT, env=environment, check=True)

    program = (ROOT / BUILD / f"release/{NAME}.exe").read_bytes().lower()
    for home in {str(Path.home()), Path.home().as_posix()}:
        if any(home.lower().encode(code) in program for code in ("utf-8", "utf-16-le")):
            sys.exit(f"実行ファイルに {home} が残っている")


def makensis():
    usual = Path(os.environ.get("ProgramFiles(x86)", "")) / "NSIS/makensis.exe"
    asked = sys.argv[1] if len(sys.argv) > 1 else shutil.which("makensis") or (usual.is_file() and usual)
    cache = Path(os.environ.get("LOCALAPPDATA", "")) / "electron-builder/Cache/nsis"
    found = [Path(asked)] if asked else sorted(cache.glob("nsis-3*/Bin/makensis.exe"))
    return found[-1] if found else None


def staged(folder):
    """配るものを 1 つのフォルダに並べ、その中のファイルを返す。"""
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    for source, target in FILES.items():
        source = ROOT / source
        if source.is_dir():
            # 更新の手順のメモは、使う人には要らない
            shutil.copytree(source, folder / target, ignore=shutil.ignore_patterns("README.md"))
        else:
            shutil.copy2(source, folder / target)
    return sorted(path for path in folder.rglob("*") if path.is_file())


def removal(folder, files):
    """入れたものだけを消す、NSIS の行。"""
    parents = {parent for path in files for parent in path.relative_to(folder).parents if parent.name}
    lines = [f'Delete "$INSTDIR\\{path.relative_to(folder)}"' for path in files]
    lines += [f'RMDir "$INSTDIR\\{parent}"' for parent in sorted(parents, key=lambda p: -len(p.parts))]
    return "\n".join(lines) + "\n"


def main():
    # 途中で止まったときに、前のものを新しいものと取り違えない
    shutil.rmtree(DIST, ignore_errors=True)
    build()
    version = re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text("utf-8"), re.M)[1]
    title = f"{NAME}-{version}-windows-x64"
    folder = DIST / title
    files = staged(folder)

    archive = DIST / f"{title}.zip"
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as out:
        for path in files:
            out.write(path, Path(title) / path.relative_to(folder))
    made = [archive]

    nsis = makensis()
    if nsis:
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
        made.append(setup)
    else:
        print("NSIS が無いので、インストーラーは作らない")

    sums = [f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n" for path in made]
    (DIST / "SHA256SUMS.txt").write_text("".join(sums), "utf-8", newline="\n")
    for path in made:
        print(f"{path.relative_to(ROOT)}  {path.stat().st_size / 1e6:.1f} MB")


main()
