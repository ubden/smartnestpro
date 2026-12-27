"""Çıktıdaki her kesim konturunu özgün çizimdeki karşılığına oturtur ve en büyük sapmayı ölçer.

python tools/denetim/sapma.py <çıktı.dxf> "<özgün.dxf>|<ölçek>" ...      (gerekenler: ezdxf, numpy)
Ölçek, dosyanın biriminden milimetreye çarpandır: inç için 25.4. 0,01 mm aşılırsa çıkış kodu 1'dir.
"""
import sys
sys.stdout.reconfigure(encoding="utf8")
import ezdxf, math, numpy as np
from ezdxf import path, disassemble
def load(f, scale=1.0, layer=None):
    out, seen = [], set()
    for e in disassemble.recursive_decompose(ezdxf.readfile(f).modelspace()):
        if layer and e.dxf.layer != layer: continue
        try: p = np.array([(v.x, v.y) for v in path.make_path(e).flattening(0.002 / scale)]) * scale
        except TypeError: continue
        if len(p) < 2: continue
        ends = sorted([tuple(np.round(p[0], 2)), tuple(np.round(p[-1], 2))]); L = np.hypot(*np.diff(p, axis=0).T).sum()
        k = (str(ends), round(L, 2), tuple(np.round(p.mean(0), 1)))
        if k in seen: continue
        seen.add(k); out.append(p)
    return out
def rings(pool):
    shut = lambda p: math.dist(p[0], p[-1]) < 2e-3 and len(p) > 3
    done, pool = [p for p in pool if shut(p)], [p for p in pool if not shut(p)]
    for tol in (2e-3, 0.11, 3.0):
        n = len(pool)
        if not n: break
        ends = np.array([[p[0], p[-1]] for p in pool]).reshape(-1, 2); free = np.ones(2 * n, bool); left = []
        for i in range(n):
            if not free[2 * i]: continue
            free[2 * i:2 * i + 2] = False; c, flipped = pool[i], False
            while True:
                d = np.where(free, np.hypot(*(ends - c[-1]).T), 9e9); k = int(d.argmin()); own = math.dist(c[0], c[-1]) if len(c) > 3 else 9e9
                if min(own, d[k]) > tol:
                    if flipped: left.append(c); break
                    c, flipped = c[::-1], True; continue
                if own <= d[k]: done.append(np.vstack([c, c[:1]])); break
                q = pool[k // 2]; c = np.vstack([c, q if k % 2 == 0 else q[::-1]]); free[k // 2 * 2:k // 2 * 2 + 2] = False
        pool = left
    return done, pool
length = lambda p: np.hypot(*np.diff(p, axis=0).T).sum()
area = lambda p: np.sum(p[:-1, 0] * p[1:, 1] - p[1:, 0] * p[:-1, 1]) / 2
def sample(p, n):
    if area(p) < 0: p = p[::-1]
    s = np.r_[0, np.cumsum(np.hypot(*np.diff(p, axis=0).T))]; t = np.arange(n) * s[-1] / n
    return np.interp(t, s, p[:, 0]) + 1j * np.interp(t, s, p[:, 1])
def foot(q, p):  # q noktalarının p çizgisi üstündeki en yakın yerleri
    a, d = p[:-1], p[1:] - p[:-1]; n = np.maximum((d * d).sum(1), 1e-18); out = np.empty_like(q)
    for i in range(0, len(q), 512):
        w = q[i:i + 512, None] - a; t = np.clip((w * d).sum(2) / n, 0, 1); f = a + t[..., None] * d
        k = ((q[i:i + 512, None] - f) ** 2).sum(2).argmin(1); out[i:i + 512] = f[np.arange(len(k)), k]
    return out
def fit(o, r):  # o: çıktı, r: özgün
    a, b = sample(o, 1024), sample(r, 1024); ca, cb = a.mean(), b.mean()
    c = np.fft.ifft(np.fft.fft(a - ca) * np.conj(np.fft.fft(b - cb))); u = c[np.abs(c).argmax()]; u /= abs(u)
    z = o[:, 0] + 1j * o[:, 1]; best = 9e9
    for _ in range(40):
        q = (z - ca) * np.conj(u) + cb; f = foot(np.c_[q.real, q.imag], r); f = f[:, 0] + 1j * f[:, 1]; best = min(best, np.abs(q - f).max())
        if best < 1e-4: break
        ca, cb = z.mean(), f.mean(); u = np.vdot(f - cb, z - ca); u /= abs(u)
    q = (r[:, 0] + 1j * r[:, 1] - cb) * u + ca  # ters yön: özgünde olup çıktıda olmayan yer kalmasın
    return max(best, np.abs(q - (lambda g: g[:, 0] + 1j * g[:, 1])(foot(np.c_[q.real, q.imag], o))).max())
out, left_out = rings(load(sys.argv[1], 1.0, "CUT")); print("çıktı konturu", len(out), "açık", len(left_out))
source = []
for a in sys.argv[2:]:
    f, k = a.rsplit("|", 1); r, l = rings(load(f, float(k))); source += r; print(" özgün", len(r), "kontur", len(l), "açık", f.split("/")[-1][:30])
worst, none = [], 0
for o in out:
    L, A = length(o), abs(area(o)); c = [r for r in source if abs(length(r) - L) < 0.02 + 2e-4 * L and abs(abs(area(r)) - A) < 0.02 + 5e-4 * A]
    d = min((fit(o, r) for r in c[:12]), default=None)
    if d is None: none += 1; print("  karşılığı yok: çevre", round(L, 2), "alan", round(A, 2))
    else: worst.append(d)
w = np.array(worst); print(f"eşleşen {len(w)}/{len(out)}, en büyük sapma {w.max():.5f} mm, ortanca {np.median(w):.5f} mm, 0,01 mm üstü {(w > .01).sum()}")
sys.exit(bool(none or left_out or (w > .01).any()))
