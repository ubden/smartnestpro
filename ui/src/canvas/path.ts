import { along, endOf, lengthOf, moment, type Sim, trackOf } from "../cam";
import type { Step, Toolpath } from "../types";
import type { Board, Camera } from "./scene";

type Layer = "idle" | "lead" | "cut" | "mark" | "extra" | "over";
type Layers = Record<Layer, Path2D>;
const LAYERS: Layer[] = ["idle", "over", "extra", "mark", "cut", "lead"];
const empty = (): Layers => ({ idle: new Path2D(), lead: new Path2D(), cut: new Path2D(), mark: new Path2D(), extra: new Path2D(), over: new Path2D() });
const layerOf = (s: Step): Layer => (s.kind === "mark" ? "mark" : s.kind === "offcut" || s.kind === "skeleton" ? "extra" : "cut");

function put(to: Path2D, p: number[]) {
  if (p.length < 4) return;
  to.moveTo(p[0]!, p[1]!);
  for (let i = 2; i < p.length; i += 2) to.lineTo(p[i]!, p[i + 1]!);
}

function add(to: Layers, s: Step, from: [number, number]) {
  put(to.idle, [...from, ...s.via.flat(), ...s.start]);
  put(to.lead, s.lead);
  put(to[layerOf(s)], s.path);
  put(to.lead, s.out);
  put(to.over, s.over);
}

/** Yolun bütünü bir kez hazırlanır; benzetimde kesilen bölüm adım adım büyür. */
let cache: { of: Toolpath; whole: Layers; done: Layers; count: number } | null = null;
function prepared(path: Toolpath, count: number) {
  if (cache?.of !== path) {
    const whole = empty();
    path.steps.forEach((s, i) => add(whole, s, i ? endOf(path.steps[i - 1]!) : [0, 0]));
    cache = { of: path, whole, done: empty(), count: 0 };
  }
  if (count < cache.count) Object.assign(cache, { done: empty(), count: 0 });
  for (; cache.count < count; cache.count++) add(cache.done, path.steps[cache.count]!, cache.count ? endOf(path.steps[cache.count - 1]!) : [0, 0]);
  return cache;
}

/** Takım yolu: boş gidiş kesik çizgi, giriş ve çıkış ayrı renk, kesilen yer kerf genişliğinde. */
export function drawPath(cv: HTMLCanvasElement, cam: Camera, b: Board, sim: Sim) {
  const path = sim.path;
  if (!path) return;
  const g = cv.getContext("2d")!, r = devicePixelRatio, W = cv.clientWidth, H = cv.clientHeight, k = cam.k;
  const css = getComputedStyle(document.documentElement), color = (n: string) => css.getPropertyValue(n);
  const colors: Record<Layer, string> = { idle: color("--muted"), lead: color("--good"), cut: color("--cut"), mark: color("--mark"), extra: color("--warn"), over: color("--cut") };
  const now = moment(sim), running = now.phase !== "done", { whole, done } = prepared(path, now.step);
  const px = 1 / k, kerf = path.tech.kerf;
  g.save();
  g.setTransform(r * k, 0, 0, -r * k, r * (W / 2 + (b.x - cam.x) * k), r * (H / 2 - (b.y - cam.y) * k));
  g.lineJoin = g.lineCap = "round";
  const stroke = (l: Layers, alpha: number, width: number) => {
    for (const n of LAYERS) {
      g.strokeStyle = colors[n];
      g.globalAlpha = n === "idle" ? alpha * 0.7 : alpha;
      g.lineWidth = px * (n === "idle" ? 1 : width);
      g.setLineDash(n === "idle" ? [5 * px, 5 * px] : n === "over" ? [2 * px, 4 * px] : []);
      g.stroke(l[n]);
    }
  };
  // Kesik, yakından bakınca gerçek genişliğiyle görünür.
  const slit = (l: Layers) => {
    if (kerf * k < 2.5) return;
    g.setLineDash([]);
    g.lineWidth = kerf;
    g.globalAlpha = 0.22;
    for (const n of ["cut", "lead", "extra"] as const) {
      g.strokeStyle = colors[n];
      g.stroke(l[n]);
    }
  };
  if (running) {
    stroke(whole, 0.28, 1);
    slit(done);
    stroke(done, 1, 1.8);
    const s = path.steps[now.step]!, from = now.step ? endOf(path.steps[now.step - 1]!) : ([0, 0] as [number, number]);
    const part = empty();
    if (now.phase === "idle") put(part.idle, along([...from, ...s.via.flat(), ...s.start], now.done).line);
    else {
      put(part.idle, [...from, ...s.via.flat(), ...s.start]);
      if (now.phase !== "pierce") {
        const track = trackOf(s), cut = lengthOf(track), all = lengthOf([...track, ...s.over]);
        put(part[layerOf(s)], along(track, cut ? Math.min((now.done * all) / cut, 1) : 1).line);
        if (now.phase === "over") put(part.over, along(s.over, (now.done * all - cut) / Math.max(all - cut, 1e-9)).line);
      }
    }
    slit(part);
    stroke(part, 1, 2.2);
  } else {
    slit(whole);
    stroke(whole, 1, 1.4);
  }
  g.restore();

  const at = ([x, y]: [number, number]) => [W / 2 + (b.x + x - cam.x) * k, H / 2 - (b.y + y - cam.y) * k] as const;
  g.save();
  // Sıra numaraları: yer varsa delme noktasında.
  g.font = "600 10px 'IBM Plex Sans', sans-serif";
  g.textAlign = "center";
  const taken = new Map<string, [number, number]>();
  let left = 400;
  for (let i = 0; i < path.steps.length && left > 0; i++) {
    const s = path.steps[i]!, [x, y] = at(s.start);
    if (x < -20 || y < -20 || x > W + 20 || y > H + 20) continue;
    // Numaralar birbirine ve arkadaki şekle yer bırakır; yaklaşınca hepsi görünür.
    const u = Math.floor(x / 40), w0 = Math.floor(y / 26), near = [-1, 0, 1].some((a) => [-1, 0, 1].some((c) => {
      const q = taken.get(`${u + a}:${w0 + c}`);
      return q && Math.abs(q[0] - x) < 40 && Math.abs(q[1] - y) < 26;
    }));
    if (near) continue;
    taken.set(`${u}:${w0}`, [x, y]);
    left--;
    g.fillStyle = color("--raised");
    g.strokeStyle = colors[layerOf(s)];
    g.globalAlpha = running && i > now.step ? 0.45 : 1;
    const text = String(i + 1), w = Math.max(g.measureText(text).width + 7, 14);
    g.beginPath();
    g.roundRect(x - w / 2, y - 7, w, 14, 7);
    g.fill();
    g.stroke();
    g.fillStyle = color("--ink");
    g.fillText(text, x, y + 3.5);
  }
  g.globalAlpha = 1;
  for (const p of path.problems) {
    const [x, y] = at(p.at);
    g.strokeStyle = p.stops ? color("--cut") : color("--warn");
    g.lineWidth = 2;
    g.beginPath();
    g.arc(x, y, p.stops ? 13 : 10, 0, 7);
    g.stroke();
  }
  if (now.tool) {
    const [x, y] = at(now.tool), on = now.phase === "cut" || now.phase === "pierce", size = Math.max((kerf * k) / 2, 5);
    g.fillStyle = on ? color("--accent") : color("--raised");
    g.strokeStyle = color("--accent");
    g.lineWidth = 2;
    g.beginPath();
    g.arc(x, y, now.phase === "pierce" ? size * (1 + 0.5 * Math.sin(now.done * Math.PI)) : size, 0, 7);
    g.fill();
    g.stroke();
  }
  g.restore();
}
