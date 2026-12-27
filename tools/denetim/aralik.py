"""Dışa aktarılan DXF'i kendi kodumuz olmadan denetler: parça sayısı, en küçük aralık, kenar payı, çakışma.

python tools/denetim/aralik.py <çıktı.dxf> <parça arası mm> <kenar payı mm>      (gerekenler: ezdxf, numpy)
Sorun varsa çıkış kodu 1'dir.
"""
import sys
sys.stdout.reconfigure(encoding="utf8")
import ezdxf, math, numpy as np
from ezdxf import path
doc = ezdxf.readfile(sys.argv[1]); gap, edge = float(sys.argv[2]), float(sys.argv[3])
print("ezdxf denetimi:", len(doc.audit().errors), "hata, birim", doc.header.get("$INSUNITS"))
count, cut, sheets, opened = {}, [], [], []
for e in doc.modelspace():
    k = f"{e.dxf.layer}/{e.dxftype()}"; count[k] = count.get(k, 0) + 1
    try: p = np.array([(v.x, v.y) for v in path.make_path(e).flattening(0.004)])
    except TypeError: continue
    closed = len(p) > 3 and math.dist(p[0], p[-1]) < 1e-3
    if e.dxf.layer == "CUT": (cut if closed else opened).append(p)
    elif closed and e.dxf.layer not in ("MARK", "BEND"): sheets.append(p)
print(count)
# Eğrili dış hat birden çok nesnedir; önce uç uca gelenler, sonra 3 mm'ye kadar tutma köprüleri birleştirilir.
def join(pool, tol):
    pool, left = list(pool), []
    while pool:
        c = pool.pop()
        while True:
            best = (math.dist(c[0], c[-1]) if len(c) > 3 else 9e9, None, None)
            for k, q in enumerate(pool):
                for r in (q, q[::-1]):
                    d = math.dist(c[-1], r[0])
                    if d < best[0]: best = (d, k, r)
            if best[0] > tol: break
            if best[1] is None: c = np.vstack([c, c[:1]]); cut.append(c); c = None; break
            c = np.vstack([c, best[2]]); pool.pop(best[1])
        if c is None: continue
        c = c[::-1]  # öteki uçtan da dene
        if any(min(math.dist(c[-1], q[0]), math.dist(c[-1], q[-1])) <= tol for q in pool): pool.append(c)
        else: left.append(c)
    return left
opened = join(opened, 2e-3); bridges = len(opened); opened = join(opened, 3.0)
print("köprülü açık zincir", bridges)
box = lambda p: (*p.min(0), *p.max(0))
area = lambda p: abs(np.sum(p[:-1, 0] * p[1:, 1] - p[1:, 0] * p[:-1, 1])) / 2
def inside(q, p):  # q noktaları p halkasının içinde mi
    a, b = p[:-1], p[1:]; x, y = q[:, None, 0], q[:, None, 1]
    c = (a[:, 1] > y) != (b[:, 1] > y)
    with np.errstate(all="ignore"): h = x < (b[:, 0] - a[:, 0]) * (y - a[:, 1]) / (b[:, 1] - a[:, 1]) + a[:, 0]
    return (c & h).sum(1) % 2 == 1
def dist(q, p):  # q noktalarının p kenarlarına en küçük uzaklığı
    a, d = p[:-1], p[1:] - p[:-1]; n = np.maximum((d * d).sum(1), 1e-18); best = np.inf
    for i in range(0, len(q), 1024):
        w = q[i:i + 1024, None] - a; t = np.clip((w * d).sum(2) / n, 0, 1)
        best = min(best, np.sqrt(((w - t[..., None] * d) ** 2).sum(2)).min())
    return best
def cross(p, q):
    a, b, c, d = p[:-1, None], p[1:, None], q[None, :-1], q[None, 1:]
    s = lambda u, v, w: (v[..., 0] - u[..., 0]) * (w[..., 1] - u[..., 1]) - (v[..., 1] - u[..., 1]) * (w[..., 0] - u[..., 0])
    return bool(((s(a, b, c) * s(a, b, d) < 0) & (s(c, d, a) * s(c, d, b) < 0)).any())
cut.sort(key=lambda c: -area(c)); B = [box(c) for c in cut]; depth, parent = [], []
for i, c in enumerate(cut):
    o = [j for j in range(i) if B[j][0] <= B[i][0] and B[j][1] <= B[i][1] and B[j][2] >= B[i][2] and B[j][3] >= B[i][3] and inside(c[:1], cut[j])[0]]
    depth.append(len(o)); parent.append(max(o) if o else None)
part = {i: [i] for i in range(len(cut)) if depth[i] % 2 == 0}
for i in range(len(cut)):
    if depth[i] % 2: part[parent[i]].append(i)
keys = list(part); least, bad = np.inf, 0
for n, i in enumerate(keys):
    for j in keys[n + 1:]:
        if B[i][0] > B[j][2] + gap + 1 or B[j][0] > B[i][2] + gap + 1 or B[i][1] > B[j][3] + gap + 1 or B[j][1] > B[i][3] + gap + 1: continue
        for u in part[i]:
            for v in part[j]:
                if B[u][0] > B[v][2] + gap + 1 or B[v][0] > B[u][2] + gap + 1 or B[u][1] > B[v][3] + gap + 1 or B[v][1] > B[u][3] + gap + 1: continue
                least = min(least, dist(cut[u], cut[v]), dist(cut[v], cut[u])); bad += cross(cut[u], cut[v])
        # Aralık yeterliyse bile biri ötekinin dolu yerinde olmamalı.
        for x, y in ((i, j), (j, i)): bad += sum(inside(cut[x][:1], cut[k])[0] for k in part[y]) % 2 == 1
S = [box(s) for s in sheets]; side, out = np.inf, 0
for i in keys:
    m = [min(B[i][0] - s[0], B[i][1] - s[1], s[2] - B[i][2], s[3] - B[i][3]) for s in S]; m = [x for x in m if x > -1e-6]
    if m: side = min(side, max(m))
    else: out += 1
print(f"parça {len(keys)}, delik {len(cut) - len(keys)}, açık kesim {len(opened)}, plaka {len(S)}")
print(f"en küçük aralık {least:.4f} mm (istenen {gap}), en küçük kenar payı {side:.4f} mm (istenen {edge}), çakışma {bad}, plaka dışında {out}")
sys.exit(bool(bad or out or least < gap - 0.005 or side < edge - 0.005))
