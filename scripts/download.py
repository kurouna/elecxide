"""決めた版を取ってきて、中身が変わっていないことを確かめる。ほかの台本が使う。"""

import hashlib
import http.client
import sys
import time
import urllib.error
import urllib.request


def read(url):
    """中身。途中で切れたら、やり直す。取れなければ、わけを言って止まる。"""
    for wait in (5, 15, 30, None):
        try:
            with urllib.request.urlopen(url, timeout=120) as answer:
                # 量を渡すと、途中で切れても、短いまま黙って返る
                return answer.read()
        except (OSError, http.client.HTTPException) as error:
            # 相手が一時的に断ることがある。無いと言われたのなら、待っても変わらない
            is_refused = isinstance(error, urllib.error.HTTPError) and error.code in (403, 404, 410)
            if wait is None or is_refused:
                sys.exit(f"{url} を取ってこられない: {error}")
            print(f"{url}: {error}。{wait} 秒待ってやり直す", file=sys.stderr)
            time.sleep(wait)


def check(name, content, digest):
    """決めたものと 1 バイトでも違えば止まる。"""
    found = hashlib.sha256(content).hexdigest()
    if found != digest:
        sys.exit(f"{name} の中身が、決めたものと違う: {found}")
