"""Makine kodunu kendi kodumuz olmadan denetler: kodu okur, takımın geçtiği yeri aynı plakanın DXF'iyle karşılaştırır.

python tools/denetim/gkod.py <plaka.dxf> <kod dosyası> <kerf mm> <laser|plasma|router|knife>      (gerekenler: ezdxf, numpy)
Sıfır noktası sol altta ve kerf uygulamada olmalı. Sorun varsa çıkış kodu 1'dir.
"""
import math, re, sys
import ezdxf, numpy as np
from ezdxf import path
sys.stdout.reconfigure(encoding="utf8")
TOL, STEP = 0.012, 0.5
drawing, file, kerf, process = sys.argv[1], sys.argv[2], float(sys.argv[3]), sys.argv[4]
half, faults = kerf / 2, []

# ---- Kod: her satırın sözcükleri, takımın yolu ve açık olduğu yerler
code = open(file, encoding="ascii").read()
solid = process in ("router", "knife")
edge = "M07" in code and "M02" in code and "G00" in code
qtp = "$0" in code
unit, x, y, z, mode, feed, on, idle, mark = 1.0, 0.0, 0.0, 50.0, 0, None, False, False, False
placed, spindle = True, 0.0  # takım değişince konum ancak yeni bir G0 ile doğrudur; frezenin devri
cuts, marks, rapid, lines, ended = [], [], 0.0, 0, False
marker = bool(re.search(r"^M10$", code, re.M))  # genel ISO: M9 … M10 markalama; GRBL'de M9 havayı kapatır
absolute = "I and J are absolute" in code
full = max([float(s) for s in re.findall(r"M[34] S(\d+)", code)] or [0])  # lazerde tam güç; altı markalamadır

def arc(a, b, c, ccw):
    r, q = math.dist(a, c), math.dist(b, c)
    if abs(r - q) > 0.006: faults.append(f"satır {lines}: yayın iki yarıçapı farklı ({r:.4f}, {q:.4f})")
    s, e = math.atan2(a[1] - c[1], a[0] - c[0]), math.atan2(b[1] - c[1], b[0] - c[0])
    w = (e - s) % (2 * math.pi) if ccw else -((s - e) % (2 * math.pi))
    if abs(w) < 1e-9: w = 2 * math.pi if ccw else -2 * math.pi
    n = max(2, math.ceil(abs(w) / (2 * math.acos(max(0.0, 1 - 0.002 / max(r, 0.003))))))
    p = [(c[0] + (r + (q - r) * i / n) * math.cos(s + w * i / n), c[1] + (r + (q - r) * i / n) * math.sin(s + w * i / n)) for i in range(1, n)]
    return p + [b]

def begin(kind):
    kind.append([(x, y)])
    return kind[-1]

now = None
for raw in code.splitlines():
    lines += 1
    text = re.sub(r"\([^)]*\)", "", raw).split(";")[0].strip()
    if not text or text == "%" or re.fullmatch(r"O\d+", text): continue
    text = text.replace("#<_hal[plasmac.cut-feed-rate]>", "1000 ")
    tool = re.search(r"\$(\d)", text)
    words = [(a, float(b)) for a, b in re.findall(r"([A-Z])\s*([-+]?\d*\.?\d+)", re.sub(r"\$\d", "", text))]
    if re.sub(r"([A-Z])\s*([-+]?\d*\.?\d+)", "", re.sub(r"\$\d", "", text)).strip(): faults.append(f"satır {lines}: okunamadı: {raw}")
    g = [v for a, v in words if a == "G"]; m = [int(v) for a, v in words if a == "M"]; v = {a: b for a, b in words if a not in "GM"}
    if 20 in g: unit = 25.4
    if 21 in g: unit = 1.0
    if 91.1 in g: absolute = False
    if 90.1 in g: absolute = True
    if 41 in g or 42 in g: faults.append("kerf denetleyicide; bu denetim uygulamadaki kerf içindir")
    motion = [int(q) for q in g if q in (0, 1, 2, 3)]
    if motion: mode = motion[-1]
    if "F" in v: feed = v["F"] * unit
    if 6 in m or (43 in g and "H" in v): placed = False
    if solid:
        if 3 in m: spindle = v.get("S", 0.0)
        if 5 in m:
            spindle = 0.0
            if z < 0: faults.append(f"satır {lines}: mil malzemenin içinde duruyor")
    if qtp:
        if 3 in m: on, mark, idle = True, tool.group(1) == "1", False
        if 5 in m: on = False
        if 62 in m: idle = True
        if 63 in m: idle = False
    elif edge:
        if 7 in m: on, mark = True, False
        if 9 in m: on, mark = True, True
        if 8 in m or 10 in m: on = False
    elif not solid:
        if 3 in m or 4 in m: on, mark = True, v.get("S", full) < full
        if 9 in m and marker: on, mark = True, True
        if 5 in m or 10 in m: on = False
    if 2 in m or 30 in m: ended = True
    if "Z" in v:
        z = v["Z"] * unit
        if solid: on = z < 0
    if not on: now = None
    if "X" in v or "Y" in v:
        b = (v.get("X", x / unit) * unit, v.get("Y", y / unit) * unit)
        if mode == 0:
            if on and not idle: faults.append(f"satır {lines}: takım açıkken boş gidiş")
            rapid += math.dist((x, y), b)
            placed = placed or ("X" in v and "Y" in v)
        else:
            if not on: faults.append(f"satır {lines}: takım kapalıyken kesme hareketi")
            if feed is None: faults.append(f"satır {lines}: ilerleme verilmemiş")
            if not placed: faults.append(f"satır {lines}: takım değişti, yeni kaydırmayla gidilmedi")
            if process == "router" and spindle <= 0: faults.append(f"satır {lines}: mil dönmeden kesme")
            if mode == 1: p = [b]
            else:
                i, j = v.get("I", 0) * unit, v.get("J", 0) * unit
                p = arc((x, y), b, (i, j) if absolute else (x + i, y + j), mode == 3)
            if on and not idle:
                if now is None: now = begin(marks if mark else cuts)
                now.extend(p)
        x, y = b
if not ended: faults.append("program sonu yok")
if solid and z < 0: faults.append("program takım malzemenin içindeyken bitiyor")

# ---- Çizim
doc = ezdxf.readfile(drawing)
loops, other = [], []
def flat(e):
    """ezdxf'in path modülü yayı Bézier'e çevirir ve R200'de 0,055 mm sapar; yay ve daire doğrudan bölünür."""
    kind = e.dxftype()
    if kind == "LWPOLYLINE":
        out = []
        for q in e.virtual_entities():
            p = flat(q)
            if out and math.dist(out[-1], p[0]) > math.dist(out[-1], p[-1]): p = p[::-1]
            out += p[1:] if out else p
        return out
    if kind == "LINE": return [(e.dxf.start.x, e.dxf.start.y), (e.dxf.end.x, e.dxf.end.y)]
    return [(q.x, q.y) for q in (e.flattening(0.002) if kind in ("ARC", "CIRCLE") else path.make_path(e).flattening(0.002))]
for e in doc.modelspace():
    try: p = flat(e)
    except TypeError: continue
    if e.dxf.layer == "CUT": loops.append(p)
    elif e.dxf.layer == "MARK": other.append(p)
def join(pool):
    out, ends = [], {}
    key = lambda q: (round(q[0], 2), round(q[1], 2))
    pool = [p for p in pool if len(p) > 1]
    for i, p in enumerate(pool):
        for q in (p[0], p[-1]): ends.setdefault(key(q), set()).add(i)
    used = set()
    for i, p in enumerate(pool):
        if i in used: continue
        used.add(i); c = list(p)
        while math.dist(c[0], c[-1]) > 0.02 or len(c) < 4:
            k = key(c[-1]); near = [j for dx in (-.01, 0, .01) for dy in (-.01, 0, .01) for j in ends.get((round(k[0] + dx, 2), round(k[1] + dy, 2)), ()) if j not in used]
            if not near: break
            used.add(near[0]); q = pool[near[0]]
            c += (q if math.dist(q[0], c[-1]) < math.dist(q[-1], c[-1]) else q[::-1])[1:]
        out.append(np.array(c))
    return out
rings = join(loops)
closed = [r for r in rings if math.dist(r[0], r[-1]) < 0.05 and len(r) > 3]
opened = [r for r in rings if not (math.dist(r[0], r[-1]) < 0.05 and len(r) > 3)]

def dense(p):
    p = np.asarray(p, float); out = [p[:1]]
    for a, b in zip(p, p[1:]):
        n = max(1, math.ceil(math.dist(a, b) / STEP))
        out.append(a + (b - a) * (np.arange(1, n + 1) / n)[:, None])
    return np.concatenate(out)

class Near:
    """Doğru parçalarına en kısa uzaklık; 12 mm'lik gözlerle."""
    def __init__(self, chains):
        s = np.concatenate([np.hstack([c[:-1], c[1:]]) for c in map(np.asarray, chains) if len(c) > 1])
        self.s, self.cell = s, {}
        for i, (ax, ay, bx, by) in enumerate(s):
            n = max(1, math.ceil(math.hypot(bx - ax, by - ay) / 6))
            for k in {(int((ax + (bx - ax) * t / n) // 12), int((ay + (by - ay) * t / n) // 12)) for t in range(n + 1)}: self.cell.setdefault(k, []).append(i)
    def __call__(self, p):
        out = np.full(len(p), 99.0); keys = np.floor(p / 12).astype(int)
        order = np.lexsort(keys.T); split = np.flatnonzero(np.any(np.diff(keys[order], axis=0), axis=1)) + 1
        for group in np.split(order, split):
            a, b = keys[group[0]]
            ids = sorted({i for u in (-1, 0, 1) for w in (-1, 0, 1) for i in self.cell.get((a + u, b + w), ())})
            if not ids: continue
            s, q = self.s[ids], p[group]; d = s[:, 2:] - s[:, :2]; l = np.maximum((d * d).sum(1), 1e-18)
            for part in range(0, len(q), 400):
                r = q[part:part + 400, None, :] - s[None, :, :2]; t = np.clip((r * d).sum(2) / l, 0, 1)
                out[group[part:part + 400]] = np.sqrt(((r - t[..., None] * d) ** 2).sum(2)).min(1)
        return out

def within(p, ring):
    a, b = ring[:-1], ring[1:]; hit = np.zeros(len(p), bool)
    box = (p[:, 0] >= ring[:, 0].min()) & (p[:, 0] <= ring[:, 0].max()) & (p[:, 1] >= ring[:, 1].min()) & (p[:, 1] <= ring[:, 1].max())
    k = np.flatnonzero(box)
    for part in range(0, len(k), 2000):
        q = p[k[part:part + 2000]]; up = (a[None, :, 1] > q[:, None, 1]) != (b[None, :, 1] > q[:, None, 1])
        with np.errstate(divide="ignore", invalid="ignore"): at = a[None, :, 0] + (q[:, None, 1] - a[None, :, 1]) / (b - a)[None, :, 1] * (b - a)[None, :, 0]
        hit[k[part:part + 2000]] = ((up & (q[:, None, 0] < at)).sum(1) % 2) == 1
    return hit

# Freze ve bıçakta markalama kesimle aynı takımdır: markalama çizgisinin üstünde kalan yollar ayrılır.
if solid and other:
    near = Near(other); keep = []
    for c in cuts: (marks if near(dense(c)).max() < 0.02 else keep).append(c)
    cuts = keep
if opened:
    near = Near(opened); inner = [c for c in cuts if near(dense(c)).max() < 0.02]; cuts = [c for c in cuts if not any(c is i for i in inner)]
else: inner = []

# 1. Takım, parçanın malzemesine girmez.
points = [dense(c) for c in cuts]; every = np.concatenate(points)
gone = Near(closed)(every); depth = np.zeros(len(every), int)
for r in closed: depth += within(every, r)
bad = (gone < half - TOL) if kerf else np.zeros(len(every), bool)
bad |= (depth % 2 == 1) & (gone > TOL)
if bad.any(): 
    k = np.flatnonzero(bad); worst = k[np.argsort(gone[k])]; seen = []
    for i in worst:
        if len(seen) < 5 and all(math.dist(every[i], every[j]) > 5 for j in seen): seen.append(i)
    faults.append(f"{len(k)} noktada takım parçaya giriyor: " + "; ".join(f"{every[i].round(3)} uzaklık {gone[i]:.4f}" for i in seen))
# 2. Bütün sınırlar kesilir.
reach, longest, left = Near(cuts), 0.0, 0.0
for r in closed:
    p = dense(r); d = reach(p) > half * 1.06 + TOL; run = 0.0
    size = np.hypot(*np.diff(p, axis=0).T) * (d[1:] & d[:-1])  # yalnız iki ucu da ulaşılmayan adım
    for v in size: run = run + v if v else 0.0; longest = max(longest, run)
    left += size.sum()
if longest > 6 * kerf + 0.5: faults.append(f"sınırın {longest:.1f} mm'lik kesintisiz bölümü kesilmiyor")
# 3. Delik, parçasının dış hattından önce kesilir.
owner = Near.__call__
first = {}
starts = np.array([c[-1] for c in cuts])
for i, r in enumerate(closed):
    close = Near([r])(starts); k = np.flatnonzero(close <= half * 1.5 + 2 * TOL)
    if len(k): first[i] = k
nest = [sum(within(r[:1] + 1e-7, q)[0] for j, q in enumerate(closed) if j != i) for i, r in enumerate(closed)]
late = 0
for i, r in enumerate(closed):
    if nest[i] % 2 == 0: continue
    holders = [j for j, q in enumerate(closed) if j != i and nest[j] == nest[i] - 1 and within(r[:1] + 1e-7, q)[0]]
    if holders and i in first and holders[0] in first and first[i].min() > first[holders[0]].max(): late += 1
if late: faults.append(f"{late} delik, parçası düştükten sonra kesiliyor")
span = lambda list_: sum(float(np.hypot(*np.diff(np.asarray(c), axis=0).T).sum()) for c in list_) / 1000
print(f"{file.replace(chr(92), '/').split('/')[-1]}: {lines} satır, {len(cuts) + len(inner)} kesim {span(cuts + inner):.2f} m, {len(marks)} markalama {span(marks):.2f} m, boşta {rapid / 1000:.2f} m; "
      f"{len(closed)} kapalı sınır, parçaya en yakın {gone.min():.4f} mm (yarım kerf {half}), ulaşılmayan {left:.1f} mm (en uzunu {longest:.2f})")
for f in faults[:12]: print("  SORUN:", f)
sys.exit(1 if faults else 0)
