"""配布物を `target/dist` に作る。動かした OS のものができる。

    python scripts/package.py [--target x86_64-apple-darwin] [--nsis makensis.exe]

- Windows: zip と、インストーラー。NSIS は、引数、PATH、いつもの置き場所、electron-builder が置いたものの順に探し、無ければ zip だけを作る。
- macOS: `elecxide.app` を入れた dmg。`--target` で、もう一方の CPU のものも作れる。
- Linux: deb と AppImage。動くのは、作った所と同じか、それより新しい glibc の上だけ。
  AppImage を作る道具は、決めた版を GitHub から取ってきて、中身が変わっていないことを確かめてから使う。
"""

import argparse
import hashlib
import http.client
import os
import platform
import plistlib
import re
import shlex
import shutil
import struct
import subprocess
import sys
import time
import urllib.error
import urllib.request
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
# AppImage を作る道具と、できたものの頭に付いて中身を動かすもの。版を上げるときは、`LICENSES-APPIMAGE.txt` も合わせる
APPIMAGE = "https://github.com/AppImage"
MAKER = {
    "x86_64": "ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0",
    "aarch64": "f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158",
}
RUNTIME = {
    "x86_64": "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d",
    "aarch64": "00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444",
}
# 入っていない Linux があるので、AppImage に入れて配るもの。左がライブラリ、右が Ubuntu のパッケージ
CARRIED = {
    "libxkbcommon.so.0": "libxkbcommon0",
    "libxkbcommon-x11.so.0": "libxkbcommon-x11-0",
    "libxcb-xkb.so.1": "libxcb-xkb1",
}
# どの Linux にもあり、入れて配ると GPU のドライバーなどと食い違うもの (AppImage の除外の一覧にある)
ON_SYSTEM = re.compile(r"ld-linux.*|lib(c|m|dl|rt|pthread|gcc_s|stdc\+\+|xcb|X11|X11-xcb|fontconfig|freetype|wayland-client)\.so\.\d+")
LICENSES = {"LICENSE": "LICENSE", "LICENSES-THIRD-PARTY.txt": "LICENSES-THIRD-PARTY.txt"}


def build(target):
    """組み立てた実行ファイルを返す。

    コンパイラは、落ちたときに見せるためにソースの場所を書き込む。そこにある利用者の名前を、配るものに残さない。
    """
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    # 後のものが勝つ
    places = [(Path.home(), "home"), (cargo, "cargo"), (ROOT, NAME)]
    flags = [f"--remap-path-prefix={place}=/{name}" for place, name in places]
    if SYSTEM == "linux":
        # AppImage では、持ってきたライブラリを隣の `lib` から読む。環境変数で教えると、中で動かすシェルにも伝わってしまう。
        # 古い形で書くのは、ライブラリが読むライブラリも、そこから探させるため
        flags.append("-Clink-arg=-Wl,--disable-new-dtags,-rpath,$ORIGIN/lib")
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
    """`files` (左が元、右が配布物の中) を 1 つのフォルダに並べ、その中のファイルを返す。

    だれが書いてよいかは、作る人の設定 (`umask`) によらず、いつも同じにする。
    """
    shutil.rmtree(folder, ignore_errors=True)
    for source, target in files.items():
        source, target = ROOT / source, folder / target
        target.parent.mkdir(parents=True, exist_ok=True)
        if source.is_dir():
            # 更新の手順のメモは、使う人には要らない
            shutil.copytree(source, target, ignore=shutil.ignore_patterns("README.md"))
        else:
            shutil.copy2(source, target)
    files = sorted(path for path in folder.rglob("*") if path.is_file())
    if SYSTEM != "windows":
        for path in files:
            path.chmod(0o755 if path.name == NAME else 0o644)
    return files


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
    # 開いた所で、隣に引いて入れられる
    (DIST / title / "Applications").symlink_to("/Applications")
    image = DIST / f"{title}.dmg"
    make = ["hdiutil", "create", "-volname", NAME, "-srcfolder", DIST / title, "-format", "UDZO", "-ov", image]
    # ほかのものが見ている間は、`Resource busy` で断られることがある
    for wait in (5, 15, 30):
        if subprocess.run(make).returncode == 0:
            return [image]
        time.sleep(wait)
    subprocess.run(make, check=True)
    return [image]


def linux_files(program):
    """deb でも AppImage でも同じ所に置くもの。

    プログラムは権利の表記の隣に置き、`usr/bin` からつなぐ。プログラムは、つないだ先を自分の場所だと知る。
    """
    home = f"usr/lib/{NAME}"
    return {
        program: f"{home}/{NAME}",
        **{source: f"{home}/{name}" for source, name in LICENSES.items()},
        f"scripts/linux/{NAME}.desktop": f"usr/share/applications/{NAME}.desktop",
        f"assets/icons/{NAME}.svg": f"usr/share/icons/hicolor/scalable/apps/{NAME}.svg",
    }


def deb(program, title, version, cpu):
    folder = DIST / "deb" / title
    files = staged(folder, linux_files(program) | {"LICENSE": f"usr/share/doc/{NAME}/copyright"})
    (folder / "usr/bin").mkdir(parents=True)
    (folder / "usr/bin" / NAME).symlink_to(f"../lib/{NAME}/{NAME}")
    # つなぐライブラリと版は、プログラムから調べさせる。調べる道具は、`debian/control` のある所でしか動かない
    asked = DIST / "deb/asked/debian"
    asked.mkdir(parents=True)
    (asked / "control").write_text(f"Source: {NAME}\n\nPackage: {NAME}\nArchitecture: any\n")
    command = ["dpkg-shlibdeps", "-O", f"-e{folder / 'usr/lib' / NAME / NAME}"]
    found = subprocess.run(command, cwd=asked.parent, check=True, stdout=subprocess.PIPE, text=True).stdout
    needs = re.search(r"^shlibs:Depends=(.+)$", found, re.M)[1]
    size = sum(path.stat().st_size for path in files) // 1024
    about = {
        "Package": NAME,
        "Version": version,
        "Architecture": {"x64": "amd64", "arm64": "arm64"}[cpu],
        "Maintainer": "elecxzy project <kurouna@users.noreply.github.com>",
        "Installed-Size": size,
        # この 2 つは、動いてから読み込むので、調べても出てこない
        "Depends": f"{needs}, libvulkan1, libwayland-client0",
        "Recommends": "mesa-vulkan-drivers | vulkan-icd, xdg-utils, xdg-desktop-portal, libglib2.0-bin",
        "Section": "editors",
        "Priority": "optional",
        "Homepage": f"https://github.com/kurouna/{NAME}",
        "Description": "Emacs-like text editor\n A native text editor with Emacs key bindings, drawn with the GPU.",
    }
    (folder / "DEBIAN").mkdir()
    for path in folder.rglob("*"):
        # 親のフォルダの設定を受け継いだものがあると、`dpkg-deb` が断る
        if path.is_dir() and not path.is_symlink():
            path.chmod(0o755)
    (folder / "DEBIAN/control").write_text("".join(f"{key}: {value}\n" for key, value in about.items()))
    package = DIST / f"{title}.deb"
    subprocess.run(["dpkg-deb", "--root-owner-group", "--build", folder, package], check=True)
    return package


def fetched(address, digest):
    """取ってきたファイル。中身が、決めたものと 1 バイトでも違えば止まる。"""
    path = DIST / "appimage" / address.rsplit("/", 1)[1]
    path.parent.mkdir(parents=True, exist_ok=True)
    for wait in (5, 15, 30, None):
        try:
            with urllib.request.urlopen(f"{APPIMAGE}/{address}", timeout=120) as answer:
                content = answer.read()
            break
        except (OSError, http.client.HTTPException) as error:
            # 相手が一時的に断ることがある。無いと言われたのなら、待っても変わらない
            is_refused = isinstance(error, urllib.error.HTTPError) and error.code in (403, 404, 410)
            if wait is None or is_refused:
                raise
            print(f"{address}: {error}。{wait} 秒待ってやり直す", file=sys.stderr)
            time.sleep(wait)
    found = hashlib.sha256(content).hexdigest()
    if found != digest:
        sys.exit(f"{address} の中身が、決めたものと違う: {found}")
    path.write_bytes(content)
    path.chmod(0o755)
    return path


def appimage(program, title, cpu):
    folder = DIST / "appimage" / f"{NAME}.AppDir"
    home = f"usr/lib/{NAME}"
    shown = subprocess.run(["readelf", "-d", program], check=True, capture_output=True, text=True).stdout
    unknown = [name for name in re.findall(r"\(NEEDED\).*\[(.+)\]", shown)
               if name not in CARRIED and not ON_SYSTEM.fullmatch(name)]
    if unknown:
        sys.exit(f"AppImage に入れるかを決めていないライブラリがある: {unknown}")
    shown = subprocess.run(["ldd", program], check=True, capture_output=True, text=True).stdout
    places = dict(re.findall(r"^\s*(\S+) => (/\S+)", shown, re.M))
    carried = {places[name]: f"{home}/lib/{name}" for name in CARRIED}
    notices = {f"/usr/share/doc/{package}/copyright": f"{home}/licenses/{package}.txt"
               for package in CARRIED.values()}
    notices["scripts/linux/LICENSES-APPIMAGE.txt"] = f"{home}/licenses/LICENSES-APPIMAGE.txt"
    staged(folder, linux_files(program) | carried | notices)
    for name, target in {
        "AppRun": f"{home}/{NAME}",
        f"{NAME}.desktop": f"usr/share/applications/{NAME}.desktop",
        f"{NAME}.svg": f"usr/share/icons/hicolor/scalable/apps/{NAME}.svg",
        ".DirIcon": f"{NAME}.svg",
    }.items():
        (folder / name).symlink_to(target)
    arch = {"x64": "x86_64", "arm64": "aarch64"}[cpu]
    maker = fetched(f"appimagetool/releases/download/1.9.1/appimagetool-{arch}.AppImage", MAKER[arch])
    runtime = fetched(f"type2-runtime/releases/download/20251108/runtime-{arch}", RUNTIME[arch])
    package = DIST / f"{title}.AppImage"
    # 展開して動かす。CI の計算機には、AppImage を開くもの (FUSE) が無いことがある
    command = [maker, "--appimage-extract-and-run", "--no-appstream", "--runtime-file", runtime, folder, package]
    subprocess.run(command, env=os.environ | {"ARCH": arch}, check=True)
    return package


def for_linux(program, title, version, options):
    cpu = title.rsplit("-", 1)[1]
    return [deb(program, title, version, cpu), appimage(program, title, cpu)]


def main():
    words = argparse.ArgumentParser()
    words.add_argument("--target", help="組み立てる先。言わなければ、この PC のもの")
    words.add_argument("--nsis", help="makensis.exe の場所")
    options = words.parse_args()
    # 作るフォルダとファイルを、だれでも読めて、作った人だけが書けるものにする
    os.umask(0o022)
    about = subprocess.run(["rustc", "-vV"], cwd=ROOT, check=True, capture_output=True, text=True).stdout
    target = options.target or re.search(r"^host: (.+)$", about, re.M)[1]
    cpu = {"x86_64": "x64", "aarch64": "arm64"}[target.split("-")[0]]
    version = re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text("utf-8"), re.M)[1]
    # 途中で止まったときに、前のものを新しいものと取り違えない
    if DIST.exists():
        shutil.rmtree(DIST)
    program = build(target)
    make = {"windows": for_windows, "macos": for_macos, "linux": for_linux}[SYSTEM]
    for path in make(program, f"{NAME}-{version}-{SYSTEM}-{cpu}", version, options):
        print(f"{path.relative_to(ROOT)}  {path.stat().st_size / 1e6:.1f} MB")


main()
