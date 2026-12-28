import { useEffect, useState } from "react";
import { call, failure, web } from "../api";
import { camMeta } from "../cam";
import { getLanguage, len, type Text, t, unitName } from "../i18n";
import { actions, notify, useApp } from "../store";
import type { Cam, CamMeta, From, Local, Post, PostProperty, Rules, Verified } from "../types";
import { Check, Choice, Icon, NumberField, Row, TextField } from "../ui";
import { ActiveMachine } from "../pages/Machines";
import { today } from "./Export";

export const local = (x: Local) => x[getLanguage()] ?? x.en;
const FROM: Record<From, Text> = { table: "fromTable", setting: "fromSetting", suggested: "fromSuggested" };

/** Post'un nereye kadar denendiği. */
export const Status = ({ post }: { post: Post }) => (
  <span className={`status ${post.status}`} title={t(`st_${post.status}Text` as Text)}>
    {t(`st_${post.status}` as Text)}{post.verified && ` · ${post.verified.model}, ${post.verified.date}`}
  </span>
);

function Property({ p, value, onChange }: { p: PostProperty; value: string | number | boolean; onChange: (v: string | number | boolean) => void }) {
  const label = local(p.label);
  if (p.kind === "switch") return <Check on={value === true} label={label} onChange={onChange} />;
  return (
    <Row label={label}>
      {p.kind === "number" ? <NumberField value={+value} min={p.min} suffix="" label={label} onChange={(v) => v !== null && onChange(v)} />
        : p.kind === "choice" ? <select value={String(value)} aria-label={label} onChange={(e) => onChange(e.target.value)}>{p.options.map((o) => <option key={o.id} value={o.id}>{local(o.label)}</option>)}</select>
        : <TextField keep value={String(value)} label={label} onChange={onChange} />}
    </Row>
  );
}

/** Kesim yolunun kuralları ve makine kodu. */
export function CamPage() {
  const { boot, view } = useApp();
  const s = boot!.settings, c = s.cam;
  const [m, setMeta] = useState<CamMeta | null | undefined>();
  const load = () => camMeta().then(setMeta, (e) => (setMeta(null), notify(failure(e))));
  useEffect(() => void load(), [s, view?.material, view?.thickness]);
  if (m === undefined) return null;
  if (!m) return <p className="note">{t("camNoMachine")}</p>;
  const save = (x: Partial<Cam>) => void actions.settings({ ...s, cam: { ...c, ...x } });
  const r = m.rules, put = (x: Partial<Rules>) => save({ rules: { ...r, ...x } });
  const post = m.posts.find((p) => p.key === m.post), props = m.props[m.post] ?? {};
  const mm = unitName(), router = m.process === "router", hot = m.process === "laser" || m.process === "plasma";
  const field = (label: Text, value: number, change: (v: number) => void, o: { max?: number; min?: number; integer?: boolean; plain?: string; per?: string; zero?: string } = {}) => (
    <Row label={t(label)}>
      <NumberField length={o.plain === undefined} suffix={o.plain ?? mm + (o.per ?? "")} max={o.max ?? 500} min={o.min} integer={o.integer} empty={!!o.zero} placeholder={o.zero} value={o.zero && !value ? null : value} label={t(label)} onChange={(v) => (v !== null || o.zero) && change(v ?? 0)} />
    </Row>
  );
  const fits = m.posts.filter((p) => p.meta.processes.includes(m.process));
  const common = Math.abs((view?.nest.gap ?? 0) - m.tech.kerf) > 0.005;
  return (
    <>
      <ActiveMachine />
      <p className="note">{t("camText")}</p>
      <h4>{t("postTitle")}</h4>
      <Row label={t("post")}>
        <select value={m.post} aria-label={t("post")} onChange={(e) => save({ post: e.target.value })}>{fits.map((p) => <option key={p.key} value={p.key}>{p.meta.name}{p.own ? ` (${p.key.slice(6)})` : ""}</option>)}</select>
      </Row>
      {post && (
        <>
          <p className="facts"><Status post={post} />.{post.meta.extension} · {post.meta.version}</p>
          {(post.meta.notes[getLanguage()] ?? post.meta.notes.en).map((n) => <p className="note" key={n}>{n}</p>)}
          {post.meta.properties.filter((p) => !p.for?.length || p.for.includes(m.process)).map((p) => <Property key={`${m.post}.${p.id}`} p={p} value={props[p.id] ?? p.default} onChange={(v) => save({ props: { ...c.props, [m.post]: { ...props, [p.id]: v } } })} />)}
          <Tried post={post} onChange={(v) => save({ verified: [...c.verified.filter((x) => x.mark !== post.mark), ...(v ? [v] : [])] })} />
          {!web && <p className="links">
            <button className="link" onClick={() => void call<{ key: string }>("cam.post.copy", { post: m.post }).then((x) => (save({ post: x.key }), notify({ message: t("postCopied", x.key.slice(6)), good: true })), (e) => notify(failure(e)))}>{t("postCopy")}</button>
            <button className="link" onClick={() => void call("cam.post.folder").catch((e) => notify(failure(e)))}>{t("postFolder")}</button>
            <button className="link" onClick={() => void load()}>{t("postReload")}</button>
          </p>}
        </>
      )}
      {m.broken.map((b) => <p className="problem" key={b.key}><Icon name="warn" size={16} /><span>{b.key.replace("dosya:", "")}: {b.error}</span></p>)}

      <h4>{t(router ? "toolTitle" : "kerfTitle")}</h4>
      <Row label={t(router ? "toolDiameter" : "kerf")}><NumberField length empty placeholder={len(m.advice.kerf, 3)} min={m.process === "laser" || m.process === "knife" ? 0 : 0.05} max={60} value={c.kerf} label={t(router ? "toolDiameter" : "kerf")} onChange={(kerf) => save({ kerf })} /></Row>
      <p className="note">{t("kerfNow", len(m.tech.kerf, 3), mm, t(FROM[m.from.kerf]))}{m.advice.range[1] > 0 && ` ${t("kerfRange", len(m.advice.range[0], 2), len(m.advice.range[1], 2), mm)}${m.advice.source && ` (${m.advice.source})`}`}</p>
      {post?.meta.kerf.includes("controller") && <Check on={r.controller} label={t("byController")} hint={t("byControllerText")} onChange={(controller) => put({ controller })} />}

      <h4>{t("leadTitle")}</h4>
      <Row label={t("leadStyle")}><Choice value={r.lead} label={t("leadStyle")} options={(["none", "line", "arc", "hook"] as const).map((x) => [x, t(`ld_${x}`)] as const)} onChange={(lead) => put({ lead })} /></Row>
      <Row label={t("leadBegin")}><Choice value={r.begin} label={t("leadBegin")} options={[["corner", t("bg_corner")], ["edge", t("bg_edge")]]} onChange={(begin) => put({ begin })} /></Row>
      {r.lead === "line" && field("leadAngle", r.angle, (angle) => put({ angle }), { plain: "°", max: 90, min: 5 })}
      {r.lead !== "none" && field("leadIn", r.lead_in, (lead_in) => put({ lead_in }), { max: 200, zero: len(m.tech.lead, 2) })}
      {field("leadOut", r.lead_out, (lead_out) => put({ lead_out }), { max: 200 })}
      {field("overlap", r.overlap, (overlap) => put({ overlap }), { max: 200 })}
      <Check on={r.reverse} label={t("reverse")} hint={t("reverseText")} onChange={(reverse) => put({ reverse })} />

      <h4>{t("orderTitle")}</h4>
      <p className="note">{t("orderText")}</p>
      <Check on={r.avoid} label={t("avoid")} hint={t("avoidText")} onChange={(avoid) => put({ avoid })} />
      {hot && field("spread", r.spread, (spread) => put({ spread }), { max: 5000 })}
      <Check on={r.marks} label={t("doMarks")} onChange={(marks) => put({ marks })} />
      {m.process === "laser" && <Row label={t("markPower")}><NumberField max={100} value={c.mark_power} suffix="%" label={t("markPower")} onChange={(v) => v !== null && save({ mark_power: v })} /></Row>}

      {m.process === "plasma" && (
        <>
          <h4>{t("smallTitle")}</h4>
          <Check on={r.small.on} label={t("smallOn")} hint={t("smallText")} onChange={(on) => put({ small: { ...r.small, on } })} />
          {r.small.on && (
            <>
              {field("smallDiameter", r.small.diameter, (diameter) => put({ small: { ...r.small, diameter } }))}
              <Row label={t("smallSpeed")}><NumberField min={10} max={100} value={r.small.speed * 100} suffix="%" label={t("smallSpeed")} onChange={(v) => v !== null && put({ small: { ...r.small, speed: v / 100 } })} /></Row>
              {field("smallOver", r.small.over, (over) => put({ small: { ...r.small, over } }), { max: 50 })}
            </>
          )}
        </>
      )}

      <h4>{t("jointTitle")}</h4>
      <p className="note">{t("jointText")}</p>
      {field("jointEach", r.joints.count, (count) => put({ joints: { ...r.joints, count } }), { plain: "", integer: true, max: 50 })}
      {r.joints.count > 0 && (
        <>
          {field("jointWidth", r.joints.width, (width) => put({ joints: { ...r.joints, width } }), { max: 50, zero: len(m.advice.joint, 2) })}
          {field("jointBelow", r.joints.below, (below) => put({ joints: { ...r.joints, below } }), { max: 10000, zero: t("allParts2") })}
        </>
      )}

      <h4>{t("scrapTitle")}</h4>
      <Check on={r.common} label={t("common")} hint={t("commonText")} onChange={(on) => put({ common: on })} />
      {r.common && common && <p className="problem"><Icon name="warn" size={16} /><span>{t("commonGap", len(m.tech.kerf, 3), mm)}<button className="link" onClick={() => void actions.nestSettings({ gap: m.tech.kerf })}>{t("commonFix")}</button></span></p>}
      <Check on={r.offcut} label={t("offcut")} hint={t("offcutText")} onChange={(offcut) => put({ offcut })} />
      <Check on={r.skeleton.on} label={t("skeleton")} hint={t("skeletonText")} onChange={(on) => put({ skeleton: { ...r.skeleton, on } })} />
      {r.skeleton.on && <>{field("skeletonX", r.skeleton.x, (x) => put({ skeleton: { ...r.skeleton, x } }), { max: 10000, min: 50 })}{field("skeletonY", r.skeleton.y, (y) => put({ skeleton: { ...r.skeleton, y } }), { max: 10000, min: 50 })}</>}

      <h4>{t("areaTitle")}</h4>
      {field("areaX", r.area[0], (x) => put({ area: [x, r.area[1]] }), { max: 100000, zero: t("unknown") })}
      {field("areaY", r.area[1], (y) => put({ area: [r.area[0], y] }), { max: 100000, zero: t("unknown") })}
      <Row label={t("originLabel")}>
        <select value={r.origin} aria-label={t("originLabel")} onChange={(e) => put({ origin: e.target.value as Rules["origin"] })}>{(["bottom_left", "bottom_right", "top_left", "top_right"] as const).map((o) => <option key={o} value={o}>{t(`or_${o}`)}</option>)}</select>
      </Row>

      {(router || m.process === "knife") && (
        <>
          <h4>{t("depthTitle")}</h4>
          <p className="note">{t("depthText")}</p>
          {field("depthSafe", r.depth.safe, (safe) => put({ depth: { ...r.depth, safe } }), { min: 0.5 })}
          {field("depthStep", r.depth.step, (step) => put({ depth: { ...r.depth, step } }), { zero: t("onePass") })}
          {field("depthThrough", r.depth.through, (through) => put({ depth: { ...r.depth, through } }), { max: 50 })}
          {field("depthMark", r.depth.mark, (mark) => put({ depth: { ...r.depth, mark } }), { max: 50 })}
          {field("depthPlunge", r.depth.plunge, (plunge) => put({ depth: { ...r.depth, plunge } }), { max: 100000, min: 1, per: `/${t("minuteShort")}` })}
        </>
      )}
      <button className="link" onClick={() => save({ rules: null, kerf: null })}>{t("camReset")}</button>
    </>
  );
}

/** "Makinede doğrulandı" yalnız kullanıcının kendi denemesiyle verilir. */
function Tried({ post, onChange }: { post: Post; onChange: (v: Verified | null) => void }) {
  const [draft, setDraft] = useState<Verified | null>(null);
  if (!draft) return post.verified ? <button className="link" onClick={() => onChange(null)}>{t("triedRemove")}</button> : <button className="link" onClick={() => setDraft({ mark: post.mark, post: post.key, model: "", date: today(), person: "" })}>{t("triedAdd")}</button>;
  const field = (k: "model" | "date" | "person", label: Text) => <Row label={t(label)}><input className="text" type={k === "date" ? "date" : "text"} value={draft[k]} aria-label={t(label)} onChange={(e) => setDraft({ ...draft, [k]: e.target.value })} /></Row>;
  return (
    <div className="tried">
      <p className="note">{t("triedText")}</p>
      {field("model", "triedModel")}{field("person", "triedPerson")}{field("date", "triedDate")}
      <p className="links"><button onClick={() => setDraft(null)}>{t("cancel")}</button><button className="main" disabled={!draft.model.trim() || !draft.person.trim() || !draft.date} onClick={() => (onChange(draft), setDraft(null))}>{t("save")}</button></p>
    </div>
  );
}
