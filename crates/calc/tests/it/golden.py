"""elecxzy の電卓から作った「入力と答えの表」を、別の計算で確かめる。

倍精度を使わず、分数 (Fraction) と 60 桁の小数 (Decimal) で計算し直す。数の読み取りも正規表現でなく 1 文字ずつ読む。
使い方: python -X utf8 check.py <表> [見せる数] [正しい答えに直した表の書き出し先]
"""
import collections, json, math, re, statistics, sys
from decimal import Decimal as D, getcontext, ROUND_HALF_UP, localcontext
from fractions import Fraction as F

getcontext().prec = 70
getcontext().Emax = 10**8
getcontext().Emin = -10**8
BIG = F(2)**1024
class Bad(Exception): pass

# ---- 小数の関数 ----
def dec(x): return D(x.numerator) / D(x.denominator)
def trim(x):
    """分母の大きくなりすぎた値を 60 桁に縮める。"""
    if x.denominator.bit_length() + x.numerator.bit_length() < 3000: return x
    return F(dec(x).normalize())
def arctan_inv(n):
    s = t = D(1) / n; k = 1
    while abs(t) > D(10)**-75: t = -t / (n * n); k += 2; s += t / k
    return s
PI = F(4 * (4 * arctan_inv(5) - arctan_inv(239)))
def sin(x):
    x = x % (2 * PI); t = s = dec(x); d = t * t; k = 1
    while abs(t) > D(10)**-75: t = -t * d / ((k + 1) * (k + 2)); k += 2; s += t
    return F(s)
def cos(x): return sin(x + PI / 2)
def atan(x):
    if x < 0: return -atan(-x)
    if x > 1: return PI / 2 - atan(1 / x)
    n, y = 0, dec(x)
    while y > D('0.1'): y = y / (1 + (1 + y * y).sqrt()); n += 1
    t = s = y; k = 1
    while abs(t) > D(10)**-75: t = -t * y * y; k += 2; s += t / k
    return F(s) * 2**n
def ln(x):
    if x <= 0: raise Bad('ln')
    return F(dec(x).ln())
def exp(x):
    if x > 800: raise Bad('inf')
    if x < -800: return F(0)
    return F(dec(x).exp())
def root(x, n):
    if x < 0:
        if n == 2: raise Bad('nan')
        return -root(-x, n)
    return F(0) if x == 0 else (F(dec(x).sqrt()) if n == 2 else exp(ln(x) / n))
def power(a, b):
    if b.denominator == 1:
        n = int(b)
        if a == 0:
            if n < 0: raise Bad('inf')
            return F(n == 0)
        if abs(a) == 1: return a ** (n % 2)
        size = n * (math.log2(abs(a.numerator)) - math.log2(a.denominator))
        if size > 1030: raise Bad('inf')
        if size < -1080: return F(0)
        if abs(n) <= 2000: return trim(a ** n)
        r = exp(ln(abs(a)) * n); return -r if a < 0 and n % 2 else r
    if a < 0: raise Bad('nan')
    if a == 0:
        if b < 0: raise Bad('inf')
        return F(0)
    return exp(ln(a) * b)
def half_up(x): return F(math.floor(x + F(1, 2)))
def i32(x):
    if x.denominator != 1 or not -2**31 <= x < 2**31: raise Bad('int32')
    return int(x)
def wrap(n): return F((n + 2**31) % 2**32 - 2**31)
def whole(x):
    if x.denominator != 1 or abs(x) >= 2**53: raise Bad('whole')
    return int(x)
def fact(x):
    if x.denominator != 1 or not 0 <= x <= 170: raise Bad('fact')
    return F(math.factorial(int(x)))
def round_(x, d=F(0)):
    if d.denominator != 1 or abs(d) > 15: raise Bad('digits')
    s = F(10) ** int(d); return half_up(x * s) / s
def ratio(a, b):
    if b == 0: raise Bad('nan')
    return a / b
TSUBO = F(400, 121)
CONST = dict(pi=PI, e=exp(F(1)), tau=2 * PI, phi=(1 + root(F(5), 2)) / 2, percent=F(1, 100), permille=F(1, 1000), bp=F(1, 10000),
    k=F(1000), thousand=F(1000), million=F(10**6), billion=F(10**9), trillion=F(10**12), man=F(10**4), oku=F(10**8), cho=F(10**12),
    kb=F(1000), mb=F(10**6), gb=F(10**9), tb=F(10**12), kib=F(2**10), mib=F(2**20), gib=F(2**30), tib=F(2**40),
    minute=F(60), hour=F(3600), day=F(86400), week=F(604800), tsubo=TSUBO)
def sinh(x): return (exp(x) - exp(-x)) / 2
def cosh(x): return (exp(x) + exp(-x)) / 2
def tanh(x): return F(1 if x > 0 else -1) if abs(x) > 100 else sinh(x) / cosh(x)
def asin(x):
    if abs(x) > 1: raise Bad('nan')
    return PI / 2 * (1 if x > 0 else -1) if abs(x) == 1 else atan(x / root(1 - x * x, 2))
def atan2(y, x):
    if x > 0: return atan(y / x)
    if x < 0: return atan(y / x) + (PI if y >= 0 else -PI)
    return F(0) if y == 0 else PI / 2 * (1 if y > 0 else -1)
ONE = dict(sqrt=lambda x: root(x, 2), cbrt=lambda x: root(x, 3), abs=abs, exp=exp, sign=lambda x: F((x > 0) - (x < 0)), ln=ln,
    log2=lambda x: ln(x) / ln(F(2)), log10=lambda x: F(dec(x).log10()) if x > 0 else ln(x), sin=sin, cos=cos, tan=lambda x: ratio(sin(x), cos(x)),
    asin=asin, acos=lambda x: PI / 2 - asin(x), atan=atan, sinh=sinh, cosh=cosh, tanh=tanh, rad=lambda x: x * PI / 180, deg=lambda x: x * 180 / PI,
    floor=lambda x: F(math.floor(x)), ceil=lambda x: F(math.ceil(x)), trunc=lambda x: F(int(x)), fact=fact)
ONE['not'] = lambda x: F(~i32(x))
TWO = dict(pow=power, atan2=atan2, xor=lambda a, b: F(i32(a) ^ i32(b)), shl=lambda a, b: wrap(i32(a) << (i32(b) & 31)), shr=lambda a, b: F(i32(a) >> (i32(b) & 31)))
TWO['and'] = lambda a, b: F(i32(a) & i32(b)); TWO['or'] = lambda a, b: F(i32(a) | i32(b))
MANY = dict(min=lambda *x: min(x), max=lambda *x: max(x), hypot=lambda *x: root(sum(v * v for v in x), 2), avg=lambda *x: sum(x) / len(x), sum=lambda *x: sum(x),
    gcd=lambda *x: F(math.gcd(*map(whole, x))), lcm=lambda *x: F(math.lcm(*map(whole, x))))
SOME = dict(log=lambda x, b=None: ln(x) / ln(b) if b is not None and b != 1 else (ONE['log10'](x) if b is None else ratio(ln(x), F(0))), round=round_)

# ---- 文字 ----
KANA = {'　': ' ', '×': '*', '・': '*', '÷': '/', '−': '-', '、': ','}
def plain(s): return ''.join(chr(ord(c) - 0xfee0) if '！' <= c <= '～' else KANA.get(c, c) for c in s)
SMALL = {'十': 10, '百': 100, '千': 1000}; LARGE = {'万': 10**4, '億': 10**8, '兆': 10**12}
DIG = set('0123456789'); WORD = DIG | set('abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_'); NAME = WORD - DIG
SPACE = lambda c: c.isspace() or c == '\ufeff'
def magnitude(s, i):
    a = SMALL.get(s[i:i+1]); b = LARGE.get(s[i+1:i+2]) if a else LARGE.get(s[i:i+1])
    if a and b: return a * b, i + 2
    return (a or b, i + 1) if a or b else (1, i)
def run(s, i, among=DIG):
    j = i
    while j < len(s) and s[j] in among: j += 1
    return j
def decimal(s, i, groups, dot_end):
    """i からの 10 進の数。(値, 終わり) か None。`dot_end` なら「1.」も数。"""
    j = run(s, i); text = s[i:j]
    if groups and 1 <= len(text) <= 3:
        k = j
        while s[k:k+1] == ',' and run(s, k + 1) - k - 1 >= 3: k += 4
        if s[k:k+1] in DIG and s[k:k+1]: k -= 4  # 最後の組が 4 桁以上なら、その前まで
        if k > j: text, j = s[i:k].replace(',', ''), k
    if s[j:j+1] == '.' and (run(s, j + 1) > j + 1 or (dot_end and text)): k = run(s, j + 1); text += s[j:k]; j = k
    if not text.strip('.'): return None
    if s[j:j+1] in ('e', 'E') and s[j:j+1]:
        k = j + 1 + (s[j+1:j+2] in ('+', '-') and s[j+1:j+2] != '')
        if run(s, k) > k: e = run(s, k); text += s[j:e]; j = e
    m, j = magnitude(s, j)
    ex = text.lower().split('e')
    if len(ex) > 1 and abs(int(ex[1])) > 5000: v = F(0) if int(ex[1]) < 0 or not ex[0].strip('0.') else BIG
    else: v = F(text) * m
    return v, j
def based(s, i):
    if s[i:i+1] != '0': return None
    kind = {'x': 16, 'b': 2, 'o': 8}.get(s[i+1:i+2].lower())
    j = run(s, i + 2, {16: set('0123456789abcdefABCDEF'), 2: set('01'), 8: set('01234567')}[kind]) if kind else 0
    return (F(int(s[i+2:j], kind)), j) if kind and j > i + 2 else None
def scan(text):
    """文章の中の数。(始まり, 終わり, 値)。"""
    s, i, out = plain(text), 0, []
    while i < len(s):
        c, before = s[i], s[i-1] if i else ''
        if c in NAME: i = run(s, i, WORD); continue
        sign = c == '-' and not (before and (before in WORD or before in '.)'))
        got = based(s, i + sign)
        if got and s[got[1]:got[1]+1] in WORD and s[got[1]:]: i = run(s, i + sign, WORD); continue
        got = got or decimal(s, i + sign, True, False)
        if got is None: i += 1; continue
        v, j = got
        if v < BIG: out.append((i, j, -v if sign else v))
        i = j
    return out

# ---- 式。演算子の強さで読む ----
STRENGTH = {'|': 1, '&': 2, '<<': 3, '>>': 3, '+': 4, '-': 4, '*': 5, '/': 5, '%': 5}
def tokens(s):
    out, i, calls = [], 0, []
    while i < len(s):
        c = s[i]
        if SPACE(c): i += 1
        elif c in DIG or c == '.':
            got = based(s, i) or decimal(s, i, not (calls and calls[-1]), True)
            if not got: raise Bad('char')
            if got[0] >= BIG: raise Bad('inf')
            out.append(('n', got[0])); i = got[1]
        elif c in NAME: j = run(s, i, WORD); out.append(('w', s[i:j].lower())); i = j
        elif s[i:i+2] in ('<<', '>>'): out.append(('o', s[i:i+2])); i += 2
        elif c in '+-*/%^(),&|~!':
            if c == '(': calls.append(bool(out) and out[-1][0] == 'w')
            elif c == ')' and calls: calls.pop()
            out.append(('o', c)); i += 1
        else: raise Bad('char')
    return out
def binary(op, a, b):
    if op in '/%' and b == 0: raise Bad('zero')
    if op == '+': return a + b
    if op == '-': return a - b
    if op == '*': return a * b
    if op == '/': return a / b
    if op == '%': return a - b * int(a / b)
    a, b = i32(a), i32(b)
    return {'|': lambda: F(a | b), '&': lambda: F(a & b), '<<': lambda: wrap(a << (b & 31)), '>>': lambda: F(a >> (b & 31))}[op]()
def evaluate(text):
    if len(text) > 500: raise Bad('long')
    t = tokens(plain(text)); at = 0
    def op(): return t[at][1] if at < len(t) and t[at][0] == 'o' else None
    def need(x):
        nonlocal at
        if op() != x: raise Bad('need ' + x)
        at += 1
    def fine(v):
        if abs(v) >= BIG: raise Bad('inf')
        return trim(v)
    def climb(least, depth):
        nonlocal at
        a = unary(depth)
        while op() in STRENGTH and STRENGTH[op()] >= least:
            o = op(); at += 1; a = fine(binary(o, a, climb(STRENGTH[o] + 1, depth)))
        return a
    def unary(depth):
        nonlocal at
        o = op()
        if o in ('-', '+', '~') and o: at += 1; v = unary(depth); return -v if o == '-' else v if o == '+' else F(~i32(v))
        v = atom(depth)
        while op() == '!': at += 1; v = fact(v)
        if op() == '^': at += 1; v = fine(power(v, unary(depth)))
        return v
    def atom(depth):
        nonlocal at
        if at >= len(t): raise Bad('end')
        if depth > 64: raise Bad('deep')
        kind, v = t[at]; at += 1
        if kind == 'n': return v
        if kind == 'o':
            if v != '(' : raise Bad('token')
            r = climb(1, depth + 1); need(')'); return r
        fn = ONE.get(v) or TWO.get(v) or MANY.get(v) or SOME.get(v)
        if not fn:
            if v in CONST: return CONST[v]
            raise Bad('name')
        need('('); args = []
        if op() != ')':
            args.append(climb(1, depth + 1))
            while op() == ',': at += 1; args.append(climb(1, depth + 1))
        need(')')
        n = len(args)
        if not (n == 1 if v in ONE else n == 2 if v in TWO else n >= 1 if v in MANY else 1 <= n <= 2): raise Bad('args')
        return fine(fn(*args))
    if not t: raise Bad('empty')
    r = climb(1, 0)
    if at != len(t): raise Bad('rest')
    return fine(r)

# ---- 見せ方 ----
def js(x):
    """JavaScript の数の書き方。"""
    if x == 0: return '0'
    sign, digits, e = x.normalize().as_tuple(); s = ''.join(map(str, digits)); n = len(s) + e
    if n > 21: out = s[0] + ('.' + s[1:] if len(s) > 1 else '') + f'e+{n-1}'
    elif n >= len(s): out = s + '0' * (n - len(s))
    elif n > 0: out = s[:n] + '.' + s[n:]
    elif n > -6: out = '0.' + '0' * -n + s
    else: out = s[0] + ('.' + s[1:] if len(s) > 1 else '') + f'e-{1-n}'
    return '-' * sign + out
def shown(x, digits=12):
    with localcontext() as c:
        c.prec, c.rounding = digits, ROUND_HALF_UP
        return js(+D(x) if isinstance(x, float) else D(x.numerator) / D(x.denominator))
def grouped(s):
    if 'e' in s: return s
    a, *b = s.split('.'); n = a.lstrip('-')
    return a[:len(a)-len(n)] + f'{int(n):,}' + ''.join('.' + x for x in b)
def described(v):
    s = shown(v); r = F(s)
    if r.denominator != 1 or abs(r) < 10 or abs(r) >= 2**53: return s
    n, g = abs(int(r)), '-' if r < 0 else ''
    return f'{s} ({g}0x{n:X}' + (f', {g}0b{n:b}' if n < 2**32 else '') + ')'

# ---- 比べる ----
def near(a, b, within=1e-11):
    """a は表の倍精度の値、b は厳密な値。"""
    if a is None: return False
    a = F(a); return abs(a - b) <= F(within) * max(abs(a), abs(b))
NUM = re.compile(r'-?\d+(?:\.\d+)?(?:e[+-]?\d+)?')
def alike(a, b, within=F(1, 10**11)):
    """数だけが、最後の桁のあたりで違う。"""
    x, y = NUM.findall(a), NUM.findall(b)
    if NUM.sub('#', a) != NUM.sub('#', b) or len(x) != len(y): return False
    return all(abs(F(p) - F(q)) <= within * max(abs(F(p)), abs(F(q))) for p, q in zip(x, y))
def rewritten(text, column):
    out, at = '', 0
    for (a, b, v), w in zip(scan(text), column):
        # 2^53 を超える整数は、値が変わらないなら書いてあるとおりに残す
        s = None if w is None or (w == v and abs(v) > 2**53 - 1) else shown(w)
        out += text[at:a] + (text[a:b] if s is None or s == plain(text)[a:b] else s); at = b
    return out + text[at:]
def tax(v):
    if v <= 0: return F(0)
    return F(math.floor(v * F('0.1021') if v <= 10**6 else F(102100) + (v - 10**6) * F('0.2042')))
def spread(v):
    m = sum(v) / len(v); return m, sum((x - m) ** 2 for x in v)
def z(v):
    m, s = spread(v)
    if len(v) < 2 or s == 0: return None
    d = root(s / (len(v) - 1), 2); return [(x - m) / d for x in v]
COLUMN = dict(percentages=lambda v: [x / sum(v) * 100 for x in v] if sum(v) else None, differences=lambda v: [F(0)] + [b - a for a, b in zip(v, v[1:])] if len(v) > 1 else None,
    cumulative=lambda v: [sum(v[:i+1]) for i in range(len(v))], z_scores=z, rounded2=lambda v: [half_up(x * 100) / 100 for x in v],
    residues7=lambda v: [x % 7 if x.denominator == 1 else None for x in v], scaled1_1=lambda v: [x * F('1.1') for x in v], tsubo=lambda v: [x / TSUBO for x in v],
    square_meters=lambda v: [x * TSUBO for x in v], tax_included10=lambda v: [F(math.floor(x * F('1.1'))) for x in v],
    tax_excluded8=lambda v: [F(math.floor(x / F('1.08'))) for x in v], withholding=lambda v: [tax(x) for x in v])
def quantile(v, q):
    v = sorted(v); p = F(len(v) - 1) * q; i = math.floor(p); return v[i] + (v[min(i + 1, len(v) - 1)] - v[i]) * (p - i)
def factors(n):
    out, p, n = [], 2, abs(n)
    while n > 1:
        if p * p > n: p = n
        k = 0
        while n % p == 0: n //= p; k += 1
        if k: out.append([p, k])
        p += 1
    return out
def converted(text, base):
    s, out, i, at, count = plain(text), '', 0, 0, 0
    while i < len(s):
        before = s[i-1] if i else ''
        sign = s[i] == '-' and not (before and (before in WORD or before in '.)')); j = i + sign
        if s[j:j+1] not in WORD or s[j:j+1] == '': i += 1; continue
        b = s[j-1] if j else ''
        free = not (b and (b in WORD or b == '.')) and not (b == ',' and s[j-2:j-1] in DIG and j > 1 and s[j-2:j-1] != '')
        got = based(s, j) or ((F(int(s[j:run(s, j)])), run(s, j)) if run(s, j) > j else None)
        e = got[1] if got else j; a = s[e:e+1]
        ends = not (a and (a in WORD or a == '.' or a in SMALL or a in LARGE)) and not (a == ',' and s[e+1:e+2] in DIG and s[e+1:e+2] != '')
        if got and free and ends:
            v = int(got[0]) * (-1 if sign else 1)
            if abs(v) < 2**53:
                w = '-' * (v < 0) + {2: '0b{:b}', 8: '0o{:o}', 10: '{}', 16: '0x{:X}'}[base].format(abs(v))
                if w != s[i:e]: out += text[at:i] + w; at = e; count += 1
            i = e
        else: i = run(s, j, WORD)
    return [out + text[at:], count]
def exact(s, i):
    """i からの正確な数。(値, 終わり) か None。分母は整数。"""
    got = based(s, i)
    if got: return got
    j, whole_ = i, run(s, i) > i
    if whole_:
        j = run(s, i)
        if j - i <= 3:
            while s[j:j+1] == ',' and run(s, j + 1) == j + 4: j += 4
    point = s[j:j+1] == '.' and run(s, j + 1) > j + 1
    if point: j = run(s, j + 1)
    if not whole_ and not point: return None
    v, e = F(s[i:j].replace(',', '')), j + 1 + (s[j+1:j+2] in ('+', '-') and s[j+1:j+2] != '')
    has_e = s[j:j+1] in ('e', 'E') and s[j:j+1] != '' and run(s, e) > e
    if has_e: v *= F(10) ** int(s[j+1:run(s, e)]); j = run(s, e)
    m, j = magnitude(s, j); v *= m
    k = run(s, j + 1)
    if s[j:j+1] == '/' and k > j + 1:
        d = int(s[j+1:k]); m, k = magnitude(s, k)
        v, j = (None if point or has_e or d == 0 else v / (d * m)), k
    return v, j
def rational_sum(text):
    s, i, total = plain(text), 0, F(0)
    while i < len(s):
        got = None if i and (s[i-1] in WORD or s[i-1] in './') else exact(s, i + (s[i] in '+-'))
        if got:
            v, j = got; a, b = s[j:j+1], s[j+1:j+2]
            cut = a and (a in WORD or (a == '.' and b and (b in WORD or b == '.')) or (a == '/' and b and b in DIG))
            if not cut:
                if v is not None: total += -v if s[i] == '-' else v
                i = j; continue
        i += 1
    return str(total)

def check(kind, x, y):
    """正しければ None、違えば (種類, 正しい答え)。"""
    if kind == 'evaluate':
        try: v = evaluate(x)
        except Bad as e: return None if y is None else ('答えが無いはず', str(e))
        if y is None: return '答えがあるはず', shown(v)
        if shown(y[0]) != y[1] or described(y[0]) != y[2]: return '見せ方', [shown(y[0]), described(y[0])]
        if near(y[0], v) or (abs(v) < F(1, 10**12) and abs(y[0]) < 1e-9): return None if shown(v) == y[1] or v == 0 or abs(v) < 1e-9 else ('最後の桁', shown(v))
        return '値', shown(v)
    if kind == 'extract':
        b = x[0].encode(); at = len(b[:x[1]].decode())
        chars = lambda c: plain(c) in WORD or SPACE(plain(c)) or plain(c) in '.,+-*/%^()&|~!<>十百千万億兆'
        i = j = at
        while i > 0 and at - i < 120 and chars(x[0][i-1]): i -= 1
        while j < len(x[0]) and j - at < 120 and chars(x[0][j]): j += 1
        w = []; k = i
        while k < j:
            if SPACE(x[0][k]): k += 1; continue
            e = k
            while e < j and not SPACE(x[0][e]): e += 1
            w.append((k, e)); k = e
        best = None
        if w and len(w) <= 24:
            here = next((n for n, q in enumerate(w) if at <= q[1]), len(w) - 1)
            for n in range(len(w), 0, -1):
                for p in range(max(0, here - n + 1), min(here, len(w) - n) + 1):
                    s = x[0][w[p][0]:w[p+n-1][1]]
                    try: evaluate(s); best = best or [len(x[0][:w[p][0]].encode()), s]
                    except Bad: pass
        return None if best == y else ('範囲', best)
    if kind == 'numbers':
        v = [q[2] for q in scan(x)]
        return None if len(v) == len(y) and all(near(a, b, 1e-15) for a, b in zip(y, v)) else ('値', [shown(q) for q in v])
    if kind.startswith('convert'):
        w = converted(x, int(kind[7:])); return None if w == y else ('値', w)
    if kind in COLUMN:
        c = COLUMN[kind]([q[2] for q in scan(x)])
        if c is None: return None if y is None else ('答えが無いはず', None)
        w = rewritten(x, c)
        if y is None: return '答えがあるはず', w
        return None if w == y else ('最後の桁' if alike(w, y) else '値', w)
    v = [F(repr(q)) for q in x] if isinstance(x, list) else F(repr(x)) if isinstance(x, (int, float)) else x
    if kind in ('summary', 'report'):
        n = len(v); s = sum(v); m, sq = spread(v)
        if kind == 'summary': w = f"Sum: {grouped(shown(s))} ({n:,} number{'s' * (n != 1)}, mean {grouped(shown(m))})"
        else:
            c = collections.Counter(v); top = max(c.values()); mode = next(q for q in v if c[q] == top) if top > 1 else None
            va = sq / (n - 1) if n > 1 else None
            rows = [('Count', F(n)), ('Sum', s), ('Mean', m), ('Median', quantile(v, F(1, 2))), ('Min', min(v)), ('Max', max(v)), ('Range', max(v) - min(v)), ('Variance (sample)', va),
                ('Std deviation (sample)', None if va is None else root(va, 2)), ('Variance (population)', sq / n), ('Std deviation (population)', root(sq / n, 2)),
                ('Q1 (25%)', quantile(v, F(1, 4))), ('Q3 (75%)', quantile(v, F(3, 4))), ('Mode', mode)]
            w = ''.join(f"{a:26}  {'-' if b is None else shown(b)}\n" for a, b in rows)
        return None if w == y else ('最後の桁' if alike(w, y) else '値', w)
    if kind == 'manuscript':
        cs = [c for c in x if not SPACE(c)]; cj = sum('\u3000' <= c <= '\u30ff' or '\u3400' <= c <= '\u4dbf' or '\u4e00' <= c <= '\u9fff' or '\uf900' <= c <= '\ufaff' or '\uff00' <= c <= '\uff60' for c in cs)
        ja = bool(cs) and cj * 10 > len(cs) * 3; words = len(x.split()); paras, blank = 0, True
        for l in x.split('\n'): paras += blank and bool(l.strip()); blank = not l.strip()
        w = [len(cs), paras, -(-len(cs) // 400), 0 if not cs else -(-len(cs) // 400) if ja else -(-words // 200), 'japanese' if ja else 'english']
        return None if w == y else ('値', w)
    if kind == 'rational': w = rational_sum(x); return None if w == y else ('値', w)
    if kind == 'gcd': w = math.gcd(*map(int, v)); return None if w == y else ('値', w)
    if kind == 'lcm':
        w = 0 if 0 in v else math.lcm(*map(int, v)); w = w if w < 2**53 else None
        return None if w == y else ('値', w)
    if kind == 'theory':
        rows = [('n', 'factorization', 'τ', 'σ', 'φ', 'μ', 'notes')]
        for q in map(int, v):
            f = factors(q); text = ' * '.join(str(p) if k == 1 else f'{p}^{k}' for p, k in f)
            if q <= 0: rows.append((str(q), None)); continue
            ds = math.prod((p**(k+1) - 1) // (p - 1) for p, k in f)
            notes = ['prime'] * (len(f) == 1 and f[0][1] == 1) + ['perfect' if ds == 2 * q else 'abundant' if ds > 2 * q else 'deficient']
            rows.append((str(q), text or '-', str(math.prod(k + 1 for _, k in f)), str(ds), str(math.prod((p - 1) * p**(k-1) for p, k in f)), str(0 if any(k > 1 for _, k in f) else (-1)**len(f)), ' '.join(notes)))
        got = [re.split(r'  +', l.strip()) for l in y.rstrip('\n').split('\n')]
        ok = len(got) == len(rows) and all(a[0] == b[0] and (b[1] is None or tuple(a) == b) for a, b in zip(got, rows))
        return None if ok else ('値', rows)
    if kind in ('returns', 'volatility'):
        need = 2 if kind == 'returns' else 3
        if len(v) < need or any(q <= 0 for q in v): return None if y is None else ('答えが無いはず', None)
        if kind == 'returns': w = [v[-1] / v[0] - 1, exp(ln(v[-1] / v[0]) / (len(v) - 1)) - 1]
        else:
            r = [b / a - 1 for a, b in zip(v, v[1:])]; w = [root(spread(r)[1] / (len(r) - 1), 2)]; y = None if y is None else [y]
        ok = y is not None and all(abs(F(a) - b) < F(5, 10**16) * max(1, abs(b)) for a, b in zip(y, w))
        return None if ok else ('値', [shown(q) for q in w])
    if kind == 'sequence':
        same = lambda q: all(abs(a - q[0]) <= F(1, 10**9) * max(1, abs(a), abs(q[0])) for a in q)
        diff = lambda q: [b - a for a, b in zip(q, q[1:])]
        d = diff(v); w = {'kind': 'unknown'}
        if same(v): w = dict(kind='constant', next=v[0])
        elif same(d): w = dict(kind='arithmetic', next=v[-1] + d[0])
        elif 0 not in v and same([b / a for a, b in zip(v, v[1:])]): w = dict(kind='geometric', next=v[-1] * v[1] / v[0])
        else:
            lv = [v, d]
            while len(lv) < 7 and len(lv[-1]) >= 3:
                lv.append(diff(lv[-1]))
                if same(lv[-1]): w = dict(kind='polynomial', next=sum(l[-1] for l in lv)); break
        ok = y is None if w['kind'] == 'unknown' else y and w['kind'] == y[0] and (near(y[1], w['next'], 1e-9) or abs(w['next']) < 1e-9)
        return None if ok else ('値', w['kind'])
    if kind == 'identify':
        for s in y:
            w = evaluate(s.replace('gamma', '0.5772156649015328606065120900824024310421'))
            if abs(w - v) > F(1, 10**9) * max(1, abs(v)) * F('1.0001'): return '値', shown(w)
        return None
    if kind == 'continued':
        terms = [int(q) for q in re.findall(r'-?\d+', y)]; w = F(terms[-1])
        for q in terms[-2::-1]: w = q + (1 / w if w else 0)
        ok = all(q > 0 for q in terms[1:]) and terms[0] == math.floor(v) and abs(w - v) <= (F(1, 10**6) if '…' in y else F(1, 10**10)) * max(1, abs(v))
        return None if ok else ('値', shown(w))
    if kind == 'fraction':
        p, q = y; w = F(p, q); best = v.limit_denominator(10000) if q <= 10000 else v
        return None if math.gcd(p, q) == 1 and abs(w - v) <= max(abs(best - v) * 2, F(1, 10**6)) else ('値', str(best))
    if kind == 'factorize': w = factors(int(v)); return None if w == y else ('値', w)
    if kind == 'binomial': a, b = map(int, v); w = str(math.comb(a, b)) if b <= a else None; return None if w == y else ('値', w)
    if kind == 'inverse':
        a, m = map(int, v)
        try: w = pow(a, -1, m) if m > 1 else None
        except ValueError: w = None
        return None if w == y else ('値', w)
    if kind == 'loan':
        p, r, t = v; n = int(half_up(t * 12)); r = r / 1200
        q = math.ceil(p / n if r == 0 else p * r / (1 - (1 + r) ** -n)); w = [q, q * n, q * n - int(p), n]
        return None if w == y else ('値', w)
    raise SystemExit('知らない種類 ' + kind)

def fixed(kind, x, y, r):
    """表に載せる答え。elecxzy の誤りは直し、倍精度で避けられない違いは elecxzy のまま。None なら載せない。"""
    if r is None: return y
    if r[0] == '文章の中の基数付きの数' or kind.startswith('convert') or (kind == 'tax_excluded8' and 'e' not in x):
        if kind == 'numbers': return [float(F(q)) for q in r[1]]
        return r[1]
    if kind in ('evaluate', 'z_scores', 'tsubo', 'report') and r[0] in ('値', '最後の桁') and 'e308' not in str(x): return y
    return None

tally, wrong = collections.Counter(), collections.defaultdict(list)
rows_out = []
for line in open(sys.argv[1], encoding='utf-8'):
    kind, x, y = map(json.loads, line.rstrip('\n').split('\t'))
    tally[kind] += 1
    try: r = check(kind, x, y)
    except (Bad, ArithmeticError, ValueError, TypeError, IndexError) as e: r = ('確かめられない', repr(e)[:80])
    if r and isinstance(x, str) and kind != 'evaluate' and re.search(r'(?<![0-9A-Za-z_])0[xXbBoO][0-9A-Fa-f]', plain(x)): r = ('文章の中の基数付きの数', r[1])
    if r: wrong[kind, r[0]].append((x, y, r[1]))
    keep = fixed(kind, x, y, r)
    if r is None or keep is not None: rows_out.append('\t'.join(json.dumps(q, ensure_ascii=False) for q in (kind, x, keep)))
print(sum(tally.values()), '件を確かめた。合わないもの', sum(map(len, wrong.values())))
top = int(sys.argv[2]) if len(sys.argv) > 2 else 4
for (kind, why), rows in sorted(wrong.items()):
    print(f'== {kind}: {why} {len(rows)} / {tally[kind]}')
    for x, y, w in rows[:top]: print('   入力', repr(x)[:150], '\n     表', repr(y)[:190], '\n     別', repr(w)[:190])
if len(sys.argv) > 3: open(sys.argv[3], 'w', encoding='utf-8', newline='\n').write('\n'.join(rows_out) + '\n')
