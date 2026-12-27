"""Bir kıyas işini Dunnock ile çözer ve Nestbolt yerleşim biçiminde yazar.

Kullanım: python run_dunnock.py is.json yerlesim.json preset tohum
Dunnock son plakayı x boyunca, ortak ölçüt ise y boyunca sıkıştırır. Bu yüzden iş -90 derece
döndürülüp çözülür, sonuç geri çevrilir. Düzlemde dönüşler yer değiştirdiği için parça açısı değişmez.
"""
import json
import math
import sys
import time

import dunnock


# Dunnock istenen boslugun yaklasik 0,003 mm altina inebiliyor (olculdu) ve 0 boslugu kabul etmiyor;
# ortak dogrulayici ikisini de reddederdi. Kiyas adil olsun diye kucuk bir pay eklenir.
PAY = 0.005


def r(p):  # (x, y) -> (y, -x)
    return (p[1], -p[0])


def main():
    job_path, out_path, preset, seed = sys.argv[1:5]
    job = json.load(open(job_path, encoding="utf-8"))
    if any(s["outline"] or s["defects"] or any(s["margins"].values()) for s in job["stocks"]):
        print(json.dumps({"unsupported": "duzensiz plaka, kusur veya kenar payi"}))
        return
    kinds = [p["rotations"] for p in job["parts"]]
    free = any(k["kind"] == "free" for k in kinds)
    lists = [tuple(sorted(int(d) for d in k["degrees"])) for k in kinds if k["kind"] == "list"]
    # Dunnock tek bir donus kumesi alir: listeli parcalarin ortak (en dar) kumesi secilir.
    rotations = min(lists, key=len) if lists else (0, 90, 180, 270)

    outlines = {}
    parts = []
    for p in job["parts"]:
        g = p["geometry"][0]
        outlines[p["id"]] = [r(q) for q in g["outer"]]
        parts.append(dunnock.Part(p["id"], outlines[p["id"]], p["quantity"], [[r(q) for q in h] for h in g["holes"]]))
    sheets = [dunnock.Sheet(s["height"], s["width"], s["count"] or 0, s["id"]) for s in job["stocks"]]
    t = time.perf_counter()
    res = dunnock.nest(parts, sheets, spacing_mm=job["clearance"] + PAY, edge_mm=max(job["edge_clearance"], 0.0),
                       rotations=rotations, straighten=free and not lists, preset=preset, seed=int(seed))
    elapsed = time.perf_counter() - t
    limited = any(s["count"] for s in job["stocks"])
    plan = (getattr(res, "stock", None) if limited else None) or res.highest_utilisation

    width = {s["id"]: s["width"] for s in job["stocks"]}
    layout = {"version": 1, "units": job["units"], "sheets": [], "placements": []}
    copies = {}
    for i, lay in enumerate(plan.sheets):
        sid = f"s{i}"
        fmt = getattr(lay, "sheet_id", None) or getattr(lay, "format_id", None) or lay.sheet.id
        layout["sheets"].append({"id": sid, "stock_id": fmt})
        for pl in lay.placements:
            a = math.radians(pl.rotation_deg)
            c, s = math.cos(a), math.sin(a)
            xs = [c * x - s * y for x, y in outlines[pl.part_id]]
            ys = [s * x + c * y for x, y in outlines[pl.part_id]]
            tx, ty = pl.x_mm - min(xs), pl.y_mm - min(ys)
            n = copies.get(pl.part_id, 0)
            copies[pl.part_id] = n + 1
            layout["placements"].append({
                "part_id": pl.part_id, "copy_index": n, "sheet_id": sid,
                "transform": {"translation": [width[fmt] - ty, tx], "rotation_radians": a, "mirrored": False},
            })
    json.dump(layout, open(out_path, "w", encoding="utf-8"))
    print(json.dumps({"elapsed": elapsed, "sheets": len(plan.sheets)}))


main()
