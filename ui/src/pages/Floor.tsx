import { type ReactNode, useEffect, useState } from "react";
import { call } from "../api";
import { clock } from "../dialogs/Cost";
import { arrange, type FloorMachine, floorName, hour, type Job, kwh, loadFloor, now, putFloor, record, type Run, SCRAPS, type ScrapReason, STOPS, type StopReason, useFloor, watts, worked } from "../floor";
import { date, len, percent, size, t, type Text, unitName } from "../i18n";
import { saveTable } from "../output";
import { notify, set } from "../store";
import { Check, Choice, Close, Icon, Modal, NumberField, TextField } from "../ui";
import { Devices } from "./Devices";
import { Report } from "./Report";

export type Ask = { what: "stop" | "done" | "drop"; job: Job; run: Run } | { what: "scrap"; job: Job; part: number };

/** Saniyede bir yeniden çizer; süreler akar. */
export function useTick(on = true) {
  const [, tick] = useState(0);
  useEffect(() => {
    if (!on) return;
    const id = setInterval(() => tick((n) => n + 1), 1000);
    return () => clearInterval(id);
  }, [on]);
}

export function FloorPage() {
  const { floor, tab } = useFloor();
  const [open, setOpen] = useState<number | null>(null);
  const [ask, setAsk] = useState<Ask | null>(null);
  const [wall, setWall] = useState(false);
  useEffect(() => void loadFloor(), []);
  const jobs = floor?.machines.flatMap((m) => [...(m.now ? [{ m, j: m.now as Job, run: m.now.run as Run | null }] : []), ...m.queue.map((j) => ({ m, j, run: null as Run | null }))]) ?? [];
  const own = jobs.find((x) => x.j.program === open);
  return (
    <div className="page floor">
      <header>
        <h1>{t("pageFloor")}</h1>
        <Choice value={tab} label={t("pageFloor")} options={[["board", t("tabBoard")], ["devices", t("tabDevices")], ["report", t("tabReport")]]} onChange={(tab) => putFloor({ tab })} />
        <div className="actions">
          {tab === "board" && <button onClick={() => setWall(true)}><Icon name="fit" size={16} />{t("wallView")}</button>}
          {tab === "report" && <><button onClick={() => void saveTable("runs", "xlsx")}>Excel</button><button onClick={() => void saveTable("runs", "csv")}>CSV</button></>}
        </div>
      </header>
      {!floor ? null : tab === "devices" ? <Devices /> : tab === "report" ? <Report /> : (
        <div className="split">
          <div className="scroll"><Board open={open} pick={setOpen} ask={setAsk} /></div>
          {own && <JobSide key={own.j.program} machine={own.m} job={own.j} run={own.run} ask={setAsk} close={() => setOpen(null)} />}
        </div>
      )}
      {ask && <AskDialog key={ask.what + ask.job.program} ask={ask} close={() => setAsk(null)} />}
      {wall && <Wall close={() => setWall(false)} />}
    </div>
  );
}

/** Kesimin yüzdesi; tahmin yoksa bilinmez. */
export function progress(j: Job, r: Run) {
  const done = worked(r);
  return { done, share: j.seconds ? Math.min(1, done / j.seconds) : null, left: j.seconds ? j.seconds - done : null };
}

export const sheetText = (j: Job) => [[j.material, j.grade].filter(Boolean).join(" "), j.thickness ? `${len(j.thickness)} ${unitName()}` : "", `${size([j.width, j.height])} ${unitName()}`.replace(/ /g, "\u00a0")].filter(Boolean).join(" · ");
const pieces = (j: Job) => j.parts.reduce((n, p) => n + p.quantity, 0);

/** Kaydı olmayan makinede durumu okuma söylüyorsa "boşta" denmez: kaydı açılmamış bir kesim sürüyor olabilir. */
function State({ m }: { m: FloorMachine }) {
  const run = m.now?.run;
  if (!run) return m.signal && m.signal.state !== null ? null : <span className="state">{t("fs_idle")}</span>;
  return run.state === "running" ? <span className="state done">{t("fs_go")}</span> : <span className="state halt">{t("fs_halt")}</span>;
}

export function Progress({ job, run }: { job: Job; run: Run }) {
  const p = progress(job, run);
  return (
    <div className={`cut-time${run.state === "paused" ? " halt" : ""}`}>
      {p.share !== null && <div className="run-bar" role="progressbar" aria-valuenow={Math.round(p.share * 100)} aria-valuemin={0} aria-valuemax={100} aria-label={job.number}><i style={{ width: `${p.share * 100}%` }} /></div>}
      <p>
        {p.share !== null && <b>{percent(Math.floor(p.share * 100) / 100)}</b>}
        <span>{t("elapsed", clock(p.done))}</span>
        {p.left === null ? <span>{t("noDuration")}</span> : p.left > 0 ? <span>{t("remaining", clock(p.left))}</span> : <span className="warn">{t("overTime")}</span>}
        {run.end !== null && run.state === "running" && <span>{t("endsAt", hour(run.end))}</span>}
        {run.energy !== null && <span>{t("sgEnergy")} {kwh(run.energy)}</span>}
      </p>
      {run.stop && <p className="warn">{[t(`sr_${run.stop.reason}`), clock(now() - run.stop.started), run.stop.note].filter(Boolean).join(" · ")}</p>}
      {run.unsure && !run.halted && <p className="warn">{t("unsureRun")}</p>}
      {run.partial && <p>{t("partialRun")}</p>}
    </div>
  );
}

/** Makinenin kendisinden okunan; kesim kaydından ayrı durur. Okunamıyorsa "durdu" değil "bilinmiyor" yazar. */
function SignalLine({ m, far }: { m: FloorMachine; far?: boolean }) {
  const s = m.signal;
  if (!s) return null;
  const lost = s.state === "unknown", why = s.error ?? s.meter_error;
  return (
    <div className={`signal ${s.state ?? "unknown"}`}>
      {(s.state !== null || s.watts !== null) && (
        <p>
          <i />{s.state !== null && <b>{t(`sg_${s.state}`)}</b>}
          {lost ? s.at !== null && <span>{t("sgLast", hour(s.at))}</span> : s.since !== null && s.state !== null && <span>{clock(Math.max(0, now() - s.since))}</span>}
          {s.program && <span className="nc-name">{s.program}</span>}
          {s.percent !== null ? <span>{percent(Math.floor(s.percent) / 100)}</span> : s.line !== null && s.line > 0 && <span>{t("sgLine", s.line)}</span>}
          {s.watts !== null && <span title={t("sgPower")}>{watts(s.watts)}</span>}
        </p>
      )}
      {s.fault && <p className="warn">{s.fault}</p>}
      {why && !far && <p className="why">{why}</p>}
      <Prompt m={m} far={far} />
    </div>
  );
}

/** Makine ile kayıt uyuşmuyorsa sorulur; kendiliğinden bir şey değiştirilmez. */
function Prompt({ m, far }: { m: FloorMachine; far?: boolean }) {
  const p = m.signal?.prompt;
  if (!p) return null;
  const text = p.what === "done" ? t(p.finished ? "ask_ended" : "ask_halted", hour(p.at)) : p.what === "start" ? t("ask_start", p.number) : p.what === "other" ? t("ask_other", p.number ?? p.name) : p.what === "busy" ? (p.name ? t("ask_unknown", p.name) : t("ask_busy")) : t("ask_quiet");
  return (
    <div className="ask-line" role="status">
      <p>{text}</p>
      {p.what === "start" && !far && <button className="main" onClick={() => void record("start", { program: p.program, machine: m.id })}><Icon name="check" size={16} />{t("ask_record")}</button>}
    </div>
  );
}

function RunButtons({ job, run, ask, more }: { job: Job; run: Run; ask: (a: Ask) => void; more?: boolean }) {
  return (
    <div className="run-does">
      <button className="main" onClick={() => ask({ what: "done", job, run })}><Icon name="check" size={16} />{t("doneCut")}</button>
      {run.state === "running" ? <button onClick={() => ask({ what: "stop", job, run })}><Icon name="pause" size={16} />{t("stopCut")}</button> : <button onClick={() => void record("resume", { program: job.program })}><Icon name="play" size={16} />{t("resumeCut")}</button>}
      {(run.halted || run.stop?.reason === "signal") && <button className="quiet" onClick={() => ask({ what: "stop", job, run })}>{t("stopWhy")}</button>}
      {more && <button className="quiet" onClick={() => ask({ what: "drop", job, run })}>{t("dropCut")}</button>}
    </div>
  );
}

const start = (m: FloorMachine, j: Job) => void record("start", { program: j.program, machine: m.id });

function Board({ open, pick, ask }: { open: number | null; pick: (id: number) => void; ask: (a: Ask) => void }) {
  const floor = useFloor().floor!;
  useTick(floor.machines.some((m) => m.now || m.signal));
  const busy = floor.machines.some((m) => m.now || m.queue.length || m.recent.length || m.signal);
  if (!busy && !floor.risk.length) return <div className="none"><h2>{t("floorNone")}</h2><p>{t("floorNoneText")}</p></div>;
  return (
    <div className="board">
      <Risks />
      <div className="stations">
        {floor.machines.map((m) => (
          <section key={m.id} className="station" aria-label={floorName(m)}>
            <header><h2>{floorName(m)}</h2><State m={m} /></header>
            <SignalLine m={m} />
            {m.now && (
              <div className="now">
                <button className="job-line" aria-expanded={open === m.now.program} onClick={() => pick(m.now!.program)}><Picture job={m.now} /><span><b>{m.now.number}</b><span>{m.now.project}</span><small>{sheetText(m.now)}</small></span></button>
                <Progress job={m.now} run={m.now.run} />
                <RunButtons job={m.now} run={m.now.run} ask={ask} />
              </div>
            )}
            {!m.now && !!m.queue[0] && m.signal?.prompt?.what !== "start" && <button className="main begin" onClick={() => start(m, m.queue[0]!)}><Icon name="play" size={16} />{m.queue[0].number}: {t("startCut")}</button>}
            {m.queue.length ? (
              <ol className="line">
                {m.queue.map((j) => (
                  <li key={j.program} className={j.program === open ? "on" : ""}>
                    <button className="job-line" aria-expanded={open === j.program} onClick={() => pick(j.program)}>
                      <span><b>{j.number}</b><span>{j.project}</span><small>{sheetText(j)}</small></span>
                      <span className="n">{j.seconds ? clock(j.seconds) : ""}{j.due && <small>{date(j.due)}</small>}</span>
                    </button>
                  </li>
                ))}
                {m.waiting > m.queue.length && <li className="note">{t("moreWaiting", m.waiting - m.queue.length)}</li>}
              </ol>
            ) : <p className="note">{t("queueEmpty")}</p>}
            <footer>{[t("todayCut", m.today), m.free !== null && (m.now || m.waiting) ? t("freeAt", hour(m.free)) : ""].filter(Boolean).join(" · ")}</footer>
          </section>
        ))}
      </div>
    </div>
  );
}

export function Risks() {
  const floor = useFloor().floor!;
  if (!floor.risk.length) return null;
  return (
    <section className="risks" aria-label={t("riskTitle")}>
      <h2>{t("riskTitle")}</h2>
      <ul>{floor.risk.map((r) => (
        <li key={r.id}><b>{r.order}</b><span className={`state ${r.level === "today" ? "halt" : "late"}`}>{t(`rk_${r.level}`, r.unplanned)}</span><span>{date(r.due)}</span><span>{t("piecesLeft", r.left)}{r.end !== null && ` · ${t("endsAt", hour(r.end))}`}</span></li>
      ))}</ul>
    </section>
  );
}

const pictures = new Map<number, string | null>();
/** Yayımlanırken saklanan plaka resmi. `img` içinde durduğu için çizimdeki kod çalışmaz. */
export function Picture({ job, big }: { job: Job; big?: boolean }) {
  const [url, setUrl] = useState<string | null>(pictures.get(job.program) ?? null);
  useEffect(() => {
    if (!job.picture || pictures.has(job.program)) return setUrl(pictures.get(job.program) ?? null);
    let live = true;
    call<{ svg: string | null }>("floor.picture", { program: job.program }).then((r) => {
      pictures.set(job.program, r.svg && `data:image/svg+xml;charset=utf-8,${encodeURIComponent(r.svg)}`);
      if (live) setUrl(pictures.get(job.program)!);
    }, () => undefined);
    return () => void (live = false);
  }, [job.program, job.picture]);
  return <span className={`plate-picture${big ? " big" : ""}`}>{url && <img src={url} alt="" />}</span>;
}

function JobSide({ machine, job, run, ask, close }: { machine: FloorMachine; job: Job; run: Run | null; ask: (a: Ask) => void; close: () => void }) {
  const { machines } = useFloor().floor!;
  useTick(!!run);
  const place = machine.queue.findIndex((j) => j.program === job.program);
  const time = (id: number) => job.times.find((x) => x[0] === id)?.[1];
  const fact = (label: Text, value: ReactNode) => !!value && <><dt>{t(label)}</dt><dd>{value}</dd></>;
  return (
    <aside className="record-side job-side" aria-label={job.number}>
      <header><h2>{job.number}</h2><small>{job.project}</small><Close close={close} /></header>
      <div className="scroll">
        <Picture job={job} big />
        {run && <Progress job={job} run={run} />}
        <dl className="job-facts">
          {fact("sheet", job.plate)}{fact("material", [job.material, job.grade].filter(Boolean).join(" "))}{fact("size", `${job.thickness ? `${len(job.thickness)} × ` : ""}${size([job.width, job.height])} ${unitName()}`)}
          {fact("rpTime", job.seconds ? clock(job.seconds) : t("noDuration"))}{fact("due", job.due && date(job.due))}
        </dl>
        {!run && (
          <label className="field-choice">{t("moveTo")}
            <select value={machine.id} onChange={(e) => void arrange("floor.move", { program: job.program, machine: +e.target.value, place: null })}>
              {machines.map((m) => <option key={m.id} value={m.id}>{time(m.id) ? t("ownMachine", floorName(m), clock(time(m.id)!)) : floorName(m)}</option>)}
            </select>
          </label>
        )}
        {!run && machine.waiting > 1 && (
          <div className="buttons">
            {place > 0 && <button onClick={() => void arrange("floor.move", { program: job.program, machine: machine.id, place: 0 })}>{t("moveUp")}</button>}
            <button onClick={() => void arrange("floor.sort", { machine: machine.id })}>{t("sortByDue")}</button>
          </div>
        )}
        <h3>{t("parts")} ({pieces(job)})</h3>
        <ul className="job-parts">
          {job.parts.map((p, i) => (
            <li key={i}><span><b>{i + 1}. {p.name}</b><small>{[p.code, p.order].filter(Boolean).join(" · ")}</small></span><span className="n">{p.quantity}</span>
              {run && <button className={p.scrap ? "bad" : "quiet"} onClick={() => ask({ what: "scrap", job, part: i })}>{p.scrap ? `${t("rpScrap")}: ${p.scrap}` : t("scrapCut")}</button>}
            </li>
          ))}
        </ul>
      </div>
      <footer>{run ? <RunButtons job={job} run={run} ask={ask} more /> : <button className="main" disabled={!!machine.now} title={machine.now ? `${floorName(machine)}: ${machine.now.number}` : undefined} onClick={() => start(machine, job)}><Icon name="play" size={16} />{t("startCut")}</button>}</footer>
    </aside>
  );
}

function AskDialog({ ask, close }: { ask: Ask; close: () => void }) {
  return ask.what === "stop" ? <StopDialog {...ask} close={close} /> : ask.what === "scrap" ? <ScrapDialog {...ask} close={close} /> : ask.what === "done" ? <DoneDialog {...ask} close={close} /> : (
    <Modal className="ask" title={t("dropTitle2")} close={close}>
      <p>{t("dropText2", ask.job.number)}</p>
      <footer><button onClick={close}>{t("cancel")}</button><button className="main" data-focus onClick={() => void record("drop", { program: ask.job.program }).then((r) => r && close())}>{t("dropCut")}</button></footer>
    </Modal>
  );
}

function StopDialog({ job, run, close }: { job: Job; run: Run; close: () => void }) {
  const [note, setNote] = useState(run.stop?.note ?? "");
  const stop = (reason: StopReason) => void record("stop", { program: job.program, reason, note }).then((r) => r && close());
  return (
    <Modal className="reasons" title={`${job.number}: ${t("stopWhy")}`} close={close}>
      <label className="field-choice">{t("stopNote")}<input className="text" maxLength={200} value={note} onChange={(e) => setNote(e.target.value)} /></label>
      <div className="reason-list">{STOPS.map((r, i) => <button key={r} data-focus={!i || undefined} onClick={() => stop(r)}>{t(`sr_${r}`)}</button>)}</div>
    </Modal>
  );
}

function ScrapDialog({ job, part, close }: { job: Job; part: number; close: () => void }) {
  const p = job.parts[part]!;
  const [quantity, setQuantity] = useState(p.scrap || 1), [reason, setReason] = useState<ScrapReason>(p.reason ?? "quality");
  return (
    <Modal className="reasons" title={t("badTitle", p.name)} close={close}>
      <p className="note">{t("scrapText")}</p>
      <div className="row"><span>{t("scrapCount")}</span><NumberField integer min={0} max={p.quantity} suffix={`/ ${p.quantity}`} value={quantity} label={t("scrapCount")} onChange={(v) => v !== null && setQuantity(v)} /></div>
      <label className="row"><span>{t("scrapReason")}</span><select value={reason} onChange={(e) => setReason(e.target.value as ScrapReason)}>{SCRAPS.map((r) => <option key={r} value={r}>{t(`sc_${r}`)}</option>)}</select></label>
      <footer><button onClick={close}>{t("cancel")}</button><button className="main" onClick={() => void record("scrap", { program: job.program, part, quantity, reason }).then((r) => r && close())}>{t("save")}</button></footer>
    </Modal>
  );
}

function DoneDialog({ job, run, close }: { job: Job; run: Run; close: () => void }) {
  const [rests, setRests] = useState(job.rests.map(() => ({ on: true, location: "", shelf: "" })));
  const [work] = useState(() => worked(run));
  // Düğmeye geç basıldıysa süre çok kısa çıkar; işaretsiz gelir.
  const [counted, setCounted] = useState(!run.unsure && !run.partial && !(job.seconds && work < 0.4 * job.seconds));
  const put = (i: number, x: Partial<(typeof rests)[number]>) => setRests(rests.map((r, k) => (k === i ? { ...r, ...x } : r)));
  const done = async () => {
    const r = await record("done", { program: job.program, counted, remnants: rests.flatMap((r, index) => (r.on ? [{ index, location: r.location, shelf: r.shelf }] : [])) });
    if (!r) return;
    close();
    if (r.remnants?.length) set({ dialog: { remnants: r.remnants.map((x) => x.id) } });
    else notify({ message: t("doneMade", job.number), good: true });
  };
  return (
    <Modal className="reasons" title={t("doneTitle", job.number)} close={close}>
      <Picture job={job} big />
      <p className="note">{t(rests.length ? "doneRests" : "doneNoRests")}</p>
      {!!rests.length && (
        <ul className="keeps">
          {job.rests.map((o, i) => (
            <li key={i} className={rests[i]!.on ? "" : "off"}>
              <Check on={rests[i]!.on} onChange={(on) => put(i, { on })} label={`${size([o.width, o.height])} ${unitName()}`} hint={o.shaped ? t("trueShape") : undefined} />
              {rests[i]!.on && (
                <div className="form">
                  <label>{t("location")}<TextField keep value={rests[i]!.location} label={t("location")} onChange={(location) => put(i, { location })} /></label>
                  <label>{t("shelf")}<TextField keep value={rests[i]!.shelf} label={t("shelf")} onChange={(shelf) => put(i, { shelf })} /></label>
                </div>
              )}
            </li>
          ))}
        </ul>
      )}
      <Check on={counted} onChange={setCounted} label={t("tookReally", clock(work), job.seconds ? clock(job.seconds) : "—")} hint={t(run.partial ? "partialRun" : "realTimeHint")} />
      <footer><button onClick={close}>{t("cancel")}</button><button className="main" onClick={() => void done()}><Icon name="check" size={16} />{t("saveDone")}</button></footer>
    </Modal>
  );
}

/** Bu bilgisayara bağlı büyük ekran için; uzaktaki televizyon aynı görünümü tarayıcıdan açar. */
function Wall({ close }: { close: () => void }) {
  const floor = useFloor().floor!;
  useTick();
  useEffect(() => {
    void document.documentElement.requestFullscreen?.().catch(() => undefined);
    const key = (e: KeyboardEvent) => e.key === "Escape" && (e.stopPropagation(), close());
    const left = () => !document.fullscreenElement && close();
    addEventListener("keydown", key, true);
    document.addEventListener("fullscreenchange", left);
    return () => {
      removeEventListener("keydown", key, true);
      document.removeEventListener("fullscreenchange", left);
      if (document.fullscreenElement) void document.exitFullscreen().catch(() => undefined);
    };
    // Yalnız açılışta.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <div className="wall" onClick={close} role="dialog" aria-label={t("wallView")}>
      <header><b>{t("tabBoard")}</b><small>{t("wallExit")}</small><time>{hour(now())}</time></header>
      <div className="wall-stations">
        {floor.machines.map((m) => (
          <section key={m.id} className={m.now ? (m.now.run.state === "running" ? "go" : "halt") : ""}>
            <header><h2>{floorName(m)}</h2><State m={m} /></header>
            <SignalLine m={m} far />
            {m.now ? <><p className="wall-job"><b>{m.now.number}</b> {m.now.project}</p><p>{sheetText(m.now)}</p><Progress job={m.now} run={m.now.run} /></> : <p className="wall-job">{m.queue[0] ? t("nextJob", m.queue[0].number) : t("queueEmpty")}</p>}
            <footer>{[t("jobsWaiting", m.waiting), t("todayCut", m.today)].join(" · ")}</footer>
          </section>
        ))}
      </div>
      <Risks />
    </div>
  );
}
