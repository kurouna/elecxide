"""アイコンを入れた 2 つの絵を作る。`assets/icons/elecxide.svg` を直したら、もう一度動かす。

- `assets/about/banner.svg`: `M-x about-elecxide` の頭
- `docs/images/banner.svg`: GitHub のソーシャルプレビューのもと。elecxzy のバナーと同じ組み立て

文字は、同梱している JetBrains Mono の輪郭を線に直して書く。見る人の環境に、そのフォントが無いこともある。
"""

import re
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FONT = (ROOT / "assets/fonts/jetbrains-mono/JetBrainsMono-Bold.ttf").read_bytes()


def at(form, offset):
    return struct.unpack_from(">" + form, FONT, offset)


TABLES = {FONT[12 + 16 * i : 16 + 16 * i].decode(): at("I", 20 + 16 * i)[0] for i in range(at("H", 4)[0])}
EM = at("H", TABLES["head"] + 18)[0]
HAS_LONG_OFFSETS = at("h", TABLES["head"] + 50)[0] == 1
WIDTHS = at("H", TABLES["hhea"] + 34)[0]


def glyph_of(char):
    """文字から字形の番号へ (cmap の形式 4)。"""
    code, cmap = ord(char), TABLES["cmap"]
    for i in range(at("H", cmap + 2)[0]):
        table = cmap + at("HHI", cmap + 4 + 8 * i)[2]
        if at("H", table)[0] != 4:
            continue
        count = at("H", table + 6)[0] // 2
        ends, starts = table + 14, table + 16 + 2 * count
        deltas, offsets = starts + 2 * count, starts + 4 * count
        for n in range(count):
            if at("H", ends + 2 * n)[0] < code:
                continue
            start, offset = at("H", starts + 2 * n)[0], at("H", offsets + 2 * n)[0]
            if start > code:
                break
            if offset == 0:
                return (code + at("h", deltas + 2 * n)[0]) & 0xFFFF
            return at("H", offsets + 2 * n + offset + 2 * (code - start))[0]
    raise ValueError(f"no glyph for {char!r}")


def outline(glyph):
    """字形の輪郭。点は (x, y, 曲線の上にあるか)。"""
    loca = TABLES["loca"]
    start, end = at("II", loca + 4 * glyph) if HAS_LONG_OFFSETS else (2 * n for n in at("HH", loca + 2 * glyph))
    if start == end:
        return []
    p = TABLES["glyf"] + start
    count = at("h", p)[0]
    p += 10
    if count < 0:
        parts = []
        while True:
            flags, part = at("HH", p)
            dx, dy = at("hh" if flags & 1 else "bb", p + 4)
            p += 8 if flags & 1 else 6
            assert not flags & 0xC8, "拡大した部品は読まない"
            parts += [[(x + dx, y + dy, on) for x, y, on in contour] for contour in outline(part)]
            if not flags & 0x20:
                return parts
    ends = at(f"{count}H", p)
    p += 2 * count
    p += 2 + at("H", p)[0]
    flags = []
    while len(flags) <= ends[-1]:
        flag, p = FONT[p], p + 1
        flags.append(flag)
        if flag & 8:
            flags += [flag] * FONT[p]
            p += 1

    def axis(p, short, same):
        value, values = 0, []
        for flag in flags:
            if flag & short:
                value += FONT[p] if flag & same else -FONT[p]
                p += 1
            elif not flag & same:
                value += at("h", p)[0]
                p += 2
            values.append(value)
        return values, p

    xs, p = axis(p, 2, 16)
    ys, _ = axis(p, 4, 32)
    points = [(x, y, flag & 1) for x, y, flag in zip(xs, ys, flags)]
    return [points[a:b] for a, b in zip([0] + [e + 1 for e in ends], [e + 1 for e in ends])]


def advance(glyph):
    return at("H", TABLES["hmtx"] + 4 * min(glyph, WIDTHS - 1))[0]


def width(text, size):
    return sum(advance(glyph_of(char)) for char in text) * size / EM


def words(text, x, y, size, fill):
    scale, d = size / EM, []
    for char in text:
        glyph = glyph_of(char)
        point = lambda a, b: f"{x + a * scale:.1f} {y - b * scale:.1f}"
        for contour in outline(glyph):
            first = next(i for i, (_, _, on) in enumerate(contour) if on)
            contour = contour[first:] + contour[: first + 1]
            d.append("M" + point(*contour[0][:2]))
            control = None
            for a, b, on in contour[1:]:
                if on:
                    d.append("L" + point(a, b) if control is None else f"Q{point(*control)} {point(a, b)}")
                    control = None
                else:
                    if control:
                        middle = (control[0] + a) / 2, (control[1] + b) / 2
                        d.append(f"Q{point(*control)} {point(*middle)}")
                    control = a, b
            d.append("Z")
        x += advance(glyph) * scale
    return f'<path d="{"".join(d)}" fill="{fill}"/>'


def pill(x, y, w, h, fill):
    return f'<rect x="{x:g}" y="{y:g}" width="{w:g}" height="{h:g}" rx="{h / 2:g}" fill="{fill}"/>'


def icon(x, y, size):
    svg = (ROOT / "assets/icons/elecxide.svg").read_text("utf-8")
    body = re.sub(r"<!--.*?-->|\n\s*", "", svg[svg.index(">") + 1 : svg.rindex("</svg>")])
    left, top, span, _ = (float(n) for n in re.search(r'viewBox="([^"]+)"', svg)[1].split())
    scale = size / span
    return f'<g transform="translate({x - left * scale:g} {y - top * scale:g}) scale({scale:g})">{body}</g>'


def write(path, w, h, parts):
    head = f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">'
    (ROOT / path).write_text(head + "".join(parts) + "</svg>\n", "utf-8", newline="\n")


def about():
    w, h = 720, 168
    lines = [(560, 34, 60), (630, 34, 46), (560, 52, 96), (560, 70, 40), (610, 70, 66)]
    write("assets/about/banner.svg", w, h, [
        f'<clipPath id="c"><rect width="{w}" height="{h}" rx="14"/></clipPath>',
        f'<rect width="{w}" height="{h}" rx="14" fill="#1e293b"/>',
        *(pill(x, y, n, 7, "#fb923c" if i == 0 else "#475569") for i, (x, y, n) in enumerate(lines)),
        f'<rect y="{h - 14}" width="{w}" height="14" fill="#f97316" clip-path="url(#c)"/>',
        icon(36, 22, 114.7),
        words("elecxide", 176, 92, 64, "#f8fafc"),
        words("Emacs keys. Native speed.", 180, 126, 17.5, "#cbd5e1"),
    ])


def social():
    w, h, left = 1280, 640, 466
    size, pad, gap = 19, 20, 12
    parts = [
        f'<clipPath id="c"><rect width="{w}" height="{h}" rx="24"/></clipPath><g clip-path="url(#c)">',
        f'<rect width="{w}" height="{h}" fill="#1e293b"/>',
        '<circle cx="1180" cy="-50" r="300" fill="#f97316" fill-opacity=".10"/>',
        '<circle cx="1250" cy="80" r="200" fill="#f97316" fill-opacity=".14"/>',
        icon(92, 158, 330),
        words("elecxide", left - 4, 270, 104, "#f8fafc"),
        words("Next-generation Emacs-like native editor", left, 348, 30, "#cbd5e1"),
    ]
    x = left
    for name in ["Native", "Emacs-like", "Rust", "Zero-config", "Lightweight"]:
        is_main = name == "Emacs-like"
        wide = width(name, size) + 2 * pad
        parts.append(pill(x, 410, wide, 48, "#7c2d12" if is_main else "#334155"))
        parts.append(words(name, x + pad, 441, size, "#fdba74" if is_main else "#cbd5e1"))
        x += wide + gap
    address = "github.com/kurouna/elecxide"
    parts.append(words(address, 1200 - width(address, 21), 579, 21, "#94a3b8"))
    write("docs/images/banner.svg", w, h, parts + ["</g>"])


about()
social()
