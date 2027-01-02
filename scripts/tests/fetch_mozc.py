"""`scripts/fetch-mozc.py` の試験。通信はしない。

    python scripts/tests/fetch_mozc.py

元: elecxzy の scripts/fetch-mozc.test.mjs
"""

import contextlib
import hashlib
import http.server
import importlib.util
import io
import json
import shutil
import sys
import tempfile
import threading
import unittest
import zipfile
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
import download  # noqa: E402

spec = importlib.util.spec_from_file_location("fetch_mozc", ROOT / "scripts/fetch-mozc.py")
fetch_mozc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fetch_mozc)

EXE = "mozc_emacs_helper.exe"
GOOD = {f"top/{EXE}": b"helper", "top/LICENSES/mozc.LICENSE": b"bsd", "top/LICENSES/abc/COPYING": b"abc", "top/README.md": b"memo"}

PLACED = {f"mozc/{EXE}", "mozc/LICENSES/mozc.LICENSE", "mozc/LICENSES/abc/COPYING", "mozc/.version"}


def zipped(entries):
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w") as made:
        for name, content in entries.items():
            # `ZipInfo` は、名前をそのまま書く
            made.writestr(zipfile.ZipInfo(name), content)
    return out.getvalue()


def manifest(content, **changes):
    version = "v0.2.6354"
    asset = f"mozc-emacs-standalone-{version}-win-x64.zip"
    return {
        "version": version,
        "asset": asset,
        "url": f"https://github.com/kurouna/mozc-emacs-standalone/releases/download/{version}/{asset}",
        "sha256": hashlib.sha256(content).hexdigest(),
        "size": len(content),
    } | changes


class Fetch(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.asked = []

    def fetch(self, content, **changes):
        (self.root / "mozc-manifest.json").write_text(json.dumps(manifest(content, **changes)), "utf-8")

        def read(url):
            self.asked.append(url)
            return content

        return fetch_mozc.fetch(self.root, read)

    def placed(self):
        vendor = self.root / "vendor"
        return {path.relative_to(vendor).as_posix() for path in vendor.rglob("*") if path.is_file()}

    def test_it_places_the_helper_and_the_licenses_only(self):
        content = zipped(GOOD)
        self.fetch(content)
        self.assertEqual(self.placed(), PLACED)
        self.assertEqual((self.root / "vendor/mozc" / EXE).read_bytes(), b"helper")
        stamp = (self.root / "vendor/mozc/.version").read_text("utf-8").strip()
        self.assertEqual(stamp, hashlib.sha256(content).hexdigest())

    def test_the_same_version_is_not_downloaded_again(self):
        self.fetch(zipped(GOOD))
        self.fetch(zipped(GOOD))
        self.assertEqual(len(self.asked), 1)

    def test_a_new_version_replaces_everything(self):
        self.fetch(zipped(GOOD | {"top/LICENSES/old.LICENSE": b"old"}))
        self.fetch(zipped(GOOD | {f"top/{EXE}": b"new"}))
        self.assertEqual(self.placed(), PLACED)
        self.assertEqual((self.root / "vendor/mozc" / EXE).read_bytes(), b"new")

    def test_a_missing_part_is_fetched_again(self):
        for part in (EXE, "LICENSES", ".version"):
            with self.subTest(part):
                self.fetch(zipped(GOOD))
                before = len(self.asked)
                gone = self.root / "vendor/mozc" / part
                shutil.rmtree(gone) if gone.is_dir() else gone.unlink()
                self.fetch(zipped(GOOD))
                self.assertEqual(len(self.asked), before + 1)
                self.assertEqual(self.placed(), PLACED)

    def test_what_stopped_halfway_is_cleared(self):
        for name in ("mozc.new", "mozc.old"):
            (self.root / "vendor" / name).mkdir(parents=True)
            (self.root / "vendor" / name / "left").write_text("x", "utf-8")
        self.fetch(zipped(GOOD))
        self.assertEqual(self.placed(), PLACED)

    def test_a_file_in_use_is_told(self):
        self.fetch(zipped(GOOD))
        for name in ("rename", "rmtree"):
            (self.root / "vendor/mozc.old").mkdir(exist_ok=True)
            place = (Path, name) if name == "rename" else (fetch_mozc.shutil, name)
            with self.subTest(name), mock.patch.object(*place, side_effect=PermissionError):
                with self.assertRaisesRegex(SystemExit, "閉じて"):
                    self.fetch(zipped(GOOD | {f"top/{EXE}": b"new"}))
            self.assertEqual((self.root / "vendor/mozc" / EXE).read_bytes(), b"helper")

    def test_the_old_one_comes_back_when_the_new_one_cannot_be_placed(self):
        self.fetch(zipped(GOOD))
        rename = Path.rename

        def refuse_the_new(path, target):
            # ウイルス対策のプログラムが、書いたばかりの exe をつかんでいる
            if path.name == "mozc.new":
                raise PermissionError
            return rename(path, target)

        with mock.patch.object(Path, "rename", refuse_the_new), self.assertRaises(SystemExit):
            self.fetch(zipped(GOOD | {f"top/{EXE}": b"new"}))
        self.assertEqual((self.root / "vendor/mozc" / EXE).read_bytes(), b"helper")
        self.assertFalse((self.root / "vendor/mozc.old").exists())

    def test_a_broken_stamp_is_fetched_again(self):
        self.fetch(zipped(GOOD))
        (self.root / "vendor/mozc/.version").write_bytes(b"\xff\xfe")
        self.fetch(zipped(GOOD))
        self.assertEqual((len(self.asked), self.placed()), (2, PLACED))

    def test_a_different_content_changes_nothing(self):
        self.fetch(zipped(GOOD))
        before = self.placed()
        content = zipped(GOOD | {f"top/{EXE}": b"other"})
        for wrong in ({"sha256": "0" * 64}, {"size": len(content) + 1}):
            with self.subTest(wrong), self.assertRaises(SystemExit):
                self.fetch(content, **wrong)
            self.assertEqual(self.placed(), before)
            self.assertEqual((self.root / "vendor/mozc" / EXE).read_bytes(), b"helper")

    def test_a_zip_without_the_parts_or_with_unsafe_names_is_refused(self):
        unsafe = ["../evil", "top/../../evil", "/evil", "C:/evil", "top/LICENSES/../../evil", "top/LICENSES/a:b"]
        cases = [{name: b"x"} | GOOD for name in unsafe]
        cases += [{k: v for k, v in GOOD.items() if part not in k} for part in (EXE, "LICENSES")]
        # 同じ所に置くものが 2 つあると、どちらが残るか分からない
        cases += [GOOD | {f"other/{EXE}": b"x"}, {f"a/{EXE}": b"x", f"b/{EXE}": b"y"}]
        for entries in cases:
            with self.subTest(list(entries)), self.assertRaises(SystemExit):
                self.fetch(zipped(entries))
            self.assertFalse((self.root / "vendor").exists() and self.placed())
        with self.assertRaises(SystemExit):
            fetch_mozc.wanted([*GOOD, f"top/{EXE}"])

    def test_a_wrong_manifest_is_refused_before_the_download(self):
        content = zipped(GOOD)
        url = manifest(content)["url"]
        for wrong in (
            # 学習の場所を選べず、利用者の Emacs のものを使ってしまう
            {"version": "v0.0.4"},
            {"version": "latest"},
            {"url": url.replace("kurouna", "someone")},
            {"url": url.replace("https", "http")},
            {"sha256": "0" * 63},
            {"sha256": "A" * 64},
            {"size": 0},
            {"size": "1"},
            {"size": True},
        ):
            with self.subTest(wrong), self.assertRaises(SystemExit):
                self.fetch(content, **wrong)
        self.assertEqual(self.asked, [])

    def test_the_manifest_of_this_repository_is_good(self):
        fetch_mozc.manifest_of(ROOT)


class Download(unittest.TestCase):
    def read(self, *answers):
        """(状態, 送る量) の順に答える相手から読む。最後の答えは繰り返す。返すのは、読めた量と尋ねた数。"""
        asked = []

        class Server(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                status, sent = answers[min(len(asked), len(answers) - 1)]
                asked.append(self.path)
                self.send_response(status)
                self.send_header("Content-Length", "1000")
                self.end_headers()
                self.wfile.write(b"x" * sent)

            def log_message(self, *_):
                pass

        server = http.server.HTTPServer(("127.0.0.1", 0), Server)
        self.addCleanup(server.server_close)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.shutdown)
        with mock.patch.object(download.time, "sleep"), contextlib.redirect_stderr(io.StringIO()):
            try:
                return len(download.read(f"http://127.0.0.1:{server.server_port}/a.zip")), len(asked)
            except SystemExit as told:
                self.assertIn("/a.zip", str(told))
                return None, len(asked)

    def test_a_cut_download_is_tried_again(self):
        self.assertEqual(self.read((200, 400), (200, 1000)), (1000, 2))

    def test_a_server_in_trouble_is_asked_again(self):
        self.assertEqual(self.read((503, 1000), (200, 1000)), (1000, 2))

    def test_what_cannot_be_had_is_told(self):
        self.assertEqual(self.read((404, 1000)), (None, 1))
        self.assertEqual(self.read((500, 1000)), (None, 4))

    def test_only_the_written_content_passes(self):
        download.check("x", b"abc", hashlib.sha256(b"abc").hexdigest())
        with self.assertRaises(SystemExit):
            download.check("x", b"abd", hashlib.sha256(b"abc").hexdigest())


if __name__ == "__main__":
    unittest.main()
