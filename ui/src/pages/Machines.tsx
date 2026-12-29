import { useEffect, useRef, useState } from "react";
import { call, chooseFolder, chooseText, failure } from "../api";
import { routed } from "../cam";
import { DxfRows } from "../dialogs/Export";
import { watts } from "../floor";
import { date, num, percent, type Text, t } from "../i18n";
import { changeMachine, changeTarget, CONTENTS, type Contents, type Delivery, KINDS, type Link, LINK, linked, type LinkKind, loadLinks, type Machine, machineName, type Naming, NAMING, openLinks, PORTS, putLinks, READ_PORTS, type Reader, sending, SOURCE, type Source, type Tab, type Target, useLinks } from "../links";
import { notify, set } from "../store";
import { Check, Choice, Close, Icon, NumberField } from "../ui";

const NEW_MACHINE: Omit<Machine, "dxf"> = { id: 0, name: "", note: "", kind: "laser", output: "dxf", link: LINK, naming: NAMING, watch: SOURCE, meter: SOURCE, follow: false, post: "", rules: false };
const DXF: Machine["dxf"] = { original_layers: false, sheet_outline: false, polyline: null, r12: false, layers: { cut: "CUT", mark: "MARK", bend: "BEND", ignore: "IGNORE", sheet: "SHEET", defect: "DEFECT" } };
const NEW_TARGET: Target = { id: 0, name: "", use: "partner", link: LINK, mail: "", contents: CONTENTS, lock: "", sign: false };

/** Makineler, ortaklar ve gönderim geçmişi. */
export function MachinesPage() {
  const { tab, machines, targets, active, deliveries, ready, open } = useLinks();
  const [adding, setAdding] = useState<Machine | Target | null>(null);
  useEffect(() => void loadLinks(), []);
  const go = (tab: Tab) => (setAdding(null), putLinks({ tab, open: null }));
  const show = (id: number) => (setAdding(null), putLinks({ open: id }));
  const close = () => (setAdding(null), putLinks({ open: null }));
  const last = (at: "machine" | "target", id: number) => deliveries.find((d) => d.state === "sent" && !d.draft && d.place.at === at && d.place.id === id)?.done;
  const machine = adding && "kind" in adding ? adding : tab === "machines" ? machines.find((m) => m.id === open) : undefined;
  const target = adding && "use" in adding ? adding : tab === "targets" ? targets.find((x) => x.id === open) : undefined;
  const row = (id: number, key: string, cells: React.ReactNode) => <tr key={key} className={id === open && !adding ? "on" : ""} onClick={() => show(id)}>{cells}</tr>;
  return (
    <div className="page">
      <header>
        <h1>{t("pageMachines")}</h1>
        <Choice value={tab} label={t("pageMachines")} options={[["machines", t("tabMachines")], ["targets", t("tabTargets")], ["log", t("tabLog")]]} onChange={go} />
        <div className="actions">
          {tab === "machines" && <button className="main" onClick={() => setAdding({ ...NEW_MACHINE, dxf: DXF })}><Icon name="plus" />{t("newMachine")}</button>}
          {tab === "targets" && <><button onClick={() => setAdding({ ...NEW_TARGET, use: "printer", link: { ...LINK, kind: "raw" } })}><Icon name="plus" />{t("newPrinter")}</button><button className="main" onClick={() => setAdding(NEW_TARGET)}><Icon name="plus" />{t("newPartner")}</button></>}
          {tab === "log" && <button onClick={() => void openReply()}><Icon name="folder" size={16} />{t("openReply")}</button>}
        </div>
      </header>
      {tab === "log" ? <Log /> : (
        <div className="split">
          <div className="scroll">
            {tab === "targets" && ready && !targets.length ? <div className="none"><h2>{t("noTargets")}</h2><p>{t("noTargetsText")}</p></div> : (
              <>
                {tab === "machines" && <p className="note page-note">{t("machinesText")}</p>}
                <table className="grid">
                  <thead><tr><th>{t("name")}</th><th>{t("machineKind")}</th><th className="minor">{t(tab === "machines" ? "outputKind" : "contents")}</th><th>{t("linkTitle")}</th><th className="minor">{t("lastSent")}</th></tr></thead>
                  <tbody>
                    {tab === "machines" ? machines.map((m) => row(m.id, `m${m.id}`, <>
                      <td className="long"><button className="link" onClick={() => show(m.id)}>{machineName(m)}</button> {m.id === active && <span className="state done">{t("activeMachine")}</span>}{m.note && <small className="under">{m.note}</small>}</td>
                      <td>{t(`m_${m.kind}` as Text)}</td><td className="minor">{t(m.output === "nc" ? "sendsNc" : "sendsDxf")}</td><td className="long"><Where link={m.link} />{m.watch.kind !== "none" && <small className="under">{t("watchTitle")}: {t(`wk_${m.watch.kind}`)}</small>}</td><td className="minor">{when(last("machine", m.id))}</td>
                    </>)) : targets.map((x) => row(x.id, `t${x.id}`, <>
                      <td className="long"><button className="link" onClick={() => show(x.id)}>{x.name}</button></td>
                      <td>{t(x.use === "printer" ? "labelPrinter" : "partner")}</td><td className="minor long">{x.use === "printer" ? "ZPL" : contentsOf(x.contents)}</td><td className="long">{linked(x.link) || !x.mail ? <Where link={x.link} /> : x.mail}</td><td className="minor">{when(last("target", x.id))}</td>
                    </>))}
                  </tbody>
                </table>
              </>
            )}
          </div>
          {machine && <MachineForm key={`m${machine.id}`} machine={machine} close={close} />}
          {target && <TargetForm key={`t${target.id}${target.use}`} target={target} close={close} />}
        </div>
      )}
    </div>
  );
}

/** Birden çok makine varken ayarların hangisine ait olduğu; makine değiştirmeye götürür. */
export function ActiveMachine() {
  const { machines, active } = useLinks(), m = machines.find((x) => x.id === active);
  return m && machines.length > 1 ? <p className="facts">{t("machineChosen", machineName(m))} <button className="link" onClick={() => openLinks("machines", m.id)}>{t("pageMachines")}</button></p> : null;
}

const when = (s?: string | null) => (s ? date(s.slice(0, 16)) : "");
const Where = ({ link }: { link: Link }) => (linked(link) ? <span title={link.path}>{link.kind === "folder" ? link.path : `${t(`lk_${link.kind}`)}${link.host ? ` · ${link.host}` : ""}`}</span> : <span className="faint">{t("notLinked")}</span>);
const ITEMS = ["dxf", "pdf", "parts", "drawings", "labels", "nc"] as const;
export const contentsOf = (c: Contents) => ITEMS.filter((k) => c[k]).map((k) => t(`ct_${k}`)).join(", ");

export function ContentsPick({ value, onChange, nc = true }: { value: Contents; onChange: (c: Contents) => void; nc?: boolean }) {
  return (
    <>
      {ITEMS.filter((k) => nc || k !== "nc").map((k) => <Check key={k} on={value[k]} label={t(`ct_${k}`)} onChange={(on) => onChange({ ...value, [k]: on })} />)}
      <Check on={value.customers} label={t("ct_customers")} hint={t("ct_customersText")} onChange={(customers) => onChange({ ...value, customers })} />
    </>
  );
}

/** Yazılan parola yalnız kaydederken gider; `undefined`: dokunulmadı, kayıtlı olan kalır. */
type Secret = string | undefined;
function Password({ value, onChange, kept, label }: { value: Secret; onChange: (v: Secret) => void; kept: boolean; label: Text }) {
  return <label>{t(label)}<input className="text" type="password" autoComplete="new-password" value={value ?? ""} placeholder={kept && value === undefined ? `•••••• (${t("lkKept")})` : ""} onChange={(e) => onChange(e.target.value)} /></label>;
}

const MACHINE_KINDS: LinkKind[] = ["folder", "ftp", "ftps", "ftps_implicit", "sftp", "fluidnc", "grblhal", "duet", "masso"];
const PARTNER_KINDS: LinkKind[] = ["folder", "ftp", "ftps", "ftps_implicit", "sftp"];
/** Gerçek cihazı olan yollar; ötekiler herkesin sunucusudur. */
const DEVICES: LinkKind[] = ["fluidnc", "grblhal", "duet", "masso", "raw"];

function LinkForm({ value: l, onChange, password, setPassword, kinds, name }: { value: Link; onChange: (l: Link) => void; password: Secret; setPassword: (v: Secret) => void; kinds: LinkKind[]; name: string }) {
  const [result, setResult] = useState<{ ok: boolean; fault?: string; detail?: string; message?: string } | "busy" | null>(null);
  const [masso, setMasso] = useState<{ id: string; name: string; online: boolean }[] | null>(null);
  // Alan değişince geç gelen eski sonuç gösterilmez.
  const turn = useRef(0);
  const put = (p: Partial<Link>) => {
    turn.current++;
    setResult(null);
    onChange({ ...l, ...p });
  };
  const test = async (link = l) => {
    const mine = ++turn.current;
    setResult("busy");
    const r = await call<Exclude<typeof result, "busy" | null>>("link.test", { link, name, ...(password !== undefined && { password }) }).catch((e) => ({ ok: false, message: failure(e).message }));
    if (mine === turn.current) setResult(r);
  };
  const text = (k: "user" | "path" | "key", label: Text, hint?: Text, full = false) => <label className={full ? "full" : ""}>{t(label)}<input className="text" spellCheck={false} value={l[k]} placeholder={hint && t(hint)} onChange={(e) => put({ [k]: e.target.value })} /></label>;
  const ftp = l.kind === "ftp" || l.kind === "ftps" || l.kind === "ftps_implicit", files = ftp || l.kind === "sftp", device = l.kind === "fluidnc" || l.kind === "grblhal" || l.kind === "duet";
  return (
    <>
      {kinds.length > 1 && <label className="full">{t("linkKind")}<select value={l.kind} onChange={(e) => put({ kind: e.target.value as LinkKind, port: 0, pin: "" })}>{kinds.map((k) => <option key={k} value={k}>{t(`lk_${k}`)}</option>)}</select></label>}
      {l.kind === "folder" && (
        <label className="full">{t("lkFolder")}
          <span className="with-button"><input className="text" spellCheck={false} value={l.path} placeholder={t("lkFolderHint")} onChange={(e) => put({ path: e.target.value })} /><button type="button" onClick={(e) => (e.preventDefault(), void chooseFolder().then((path) => path && put({ path })))}>{t("lkChoose")}</button></span>
        </label>
      )}
      {(files || device || l.kind === "raw") && (
        <div className="host full">
          <label>{t("lkHost")}<input className="text" spellCheck={false} value={l.host} placeholder={t("lkHostHint")} title={t("lkHostHint")} onChange={(e) => put({ host: e.target.value, pin: "" })} /></label>
          <label>{t("lkPort")}<NumberField integer empty min={1} max={65535} value={l.port || null} placeholder={String(PORTS[l.kind])} label={t("lkPort")} onChange={(v) => put({ port: v ?? 0, pin: "" })} /></label>
        </div>
      )}
      {(files || l.kind === "fluidnc") && text("user", "lkUser")}
      {(files || device) && <Password value={password} onChange={(v) => (setPassword(v), setResult(null))} kept={!!l.secret} label="lkPassword" />}
      {l.kind === "sftp" && text("key", "lkKey", "lkKeyHint", true)}
      {(files || device) && text("path", "lkPath", "lkPathHint", true)}
      {(l.kind === "fluidnc" || l.kind === "grblhal") && <div className="full"><Check on={l.flash} label={t("lkFlash")} onChange={(flash) => put({ flash })} /></div>}
      {l.kind === "masso" && (
        <label className="full">{t("lkMachine")}
          <span className="with-button">
            {masso?.length ? <select value={l.machine} onChange={(e) => put({ machine: e.target.value })}><option value="" disabled />{masso.map((m) => <option key={m.id} value={m.id}>{m.name || m.id}{m.online ? "" : ` (${t("lkOffline")})`}</option>)}</select> : <input className="text" value={l.machine} onChange={(e) => put({ machine: e.target.value })} />}
            <button type="button" onClick={(e) => (e.preventDefault(), void call<{ id: string; name: string; online: boolean }[]>("link.masso", { link: l }).then((r) => (setMasso(r), r.length ? r.length === 1 && put({ machine: r[0]!.id }) : notify({ message: t("lkNoMachine") })), (x) => notify(failure(x))))}>{t("lkFind")}</button>
          </span>
        </label>
      )}
      {l.kind === "ftp" && <p className="note full">{t("lkPlain")}</p>}
      {(files || device) && <p className="note full">{t("lkVault")}</p>}
      {DEVICES.includes(l.kind) && <p className="note full">{t("lkUntried")}</p>}
      <div className="full tested">
        <button type="button" disabled={!linked(l) || result === "busy"} onClick={() => void test()}>{t(result === "busy" ? "lkTesting" : "lkTest")}</button>
        {result && result !== "busy" && (result.ok ? <p className="good" role="status"><Icon name="check" size={16} />{t(l.kind === "raw" ? "lkGoodRaw" : l.kind === "masso" ? "lkGoodMasso" : "lkGood")}</p> : result.fault === "untrusted" ? (
          <div className="trust" role="alert">
            <p>{result.message}</p>
            <p>{t("lkPrint")}<code>{result.detail}</code></p>
            <p className="note">{t("lkPrintText")}</p>
            <button type="button" onClick={() => {
              const next = { ...l, pin: result.detail ?? "" };
              put(next);
              void test(next);
            }}>{t("lkTrust")}</button>
          </div>
        ) : <p className="problem" role="alert"><Icon name="warn" size={16} />{result.message}</p>)}
      </div>
    </>
  );
}

const READERS: Reader[] = ["none", "mtconnect", "fluidnc", "duet", "masso", "linuxcnc", "shelly"];
interface Seen { ok: boolean; message?: string; reading?: { state: "unknown" | "idle" | "running" | "paused" | "fault"; program: string; percent: number | null; watts: number | null }; devices?: { id: string; name: string }[] }

/** Makinenin durumunun okunduğu yer. `meter`: yalnız elektriği ölçen Shelly. */
function SourceForm({ value: s, onChange, password, setPassword, machine, meter }: { value: Source; onChange: (s: Source) => void; password: Secret; setPassword: (v: Secret) => void; machine: Machine; meter?: boolean }) {
  const [result, setResult] = useState<Seen | "busy" | null>(null);
  const [devices, setDevices] = useState<{ id: string; name: string }[]>([]);
  const turn = useRef(0);
  const put = (p: Partial<Source>) => {
    turn.current++;
    setResult(null);
    if ("host" in p || "kind" in p) setDevices([]);
    onChange({ ...s, ...p });
  };
  const test = async () => {
    const mine = ++turn.current;
    setResult("busy");
    const r = await call<Seen>("watch.test", { source: s, machine: machine.id, meter: !!meter, name: machineName(machine), ...(password !== undefined && { password }) }).catch((e): Seen => ({ ok: false, message: failure(e).message }));
    if (mine !== turn.current) return;
    setDevices(r.devices ?? []);
    if (r.ok && s.kind === "masso" && !s.device && r.devices?.length === 1) onChange({ ...s, device: r.devices[0]!.id });
    setResult(r);
  };
  const masso = s.kind === "masso", shelly = s.kind === "shelly", choose = masso || shelly || s.kind === "mtconnect";
  const seen = result && result !== "busy" ? result : null, open = !!seen?.ok && !s.device && devices.length > 1 && !shelly;
  const text = ({ reading: r }: Seen) => [shelly && !s.watts ? "" : t(`sg_${r!.state}`), r!.program, r!.percent !== null ? percent(r!.percent / 100) : "", r!.watts !== null ? watts(r!.watts) : ""].filter(Boolean).join(" · ");
  return (
    <>
      {!meter && <label className="full">{t("watchKind")}<select value={s.kind} onChange={(e) => {
        const kind = e.target.value as Reader;
        // Dosya gönderilen kartın adresi yeniden yazdırılmaz.
        put({ ...SOURCE, kind, host: kind === machine.link.kind ? machine.link.host : "", secret: s.secret });
      }}>{READERS.map((k) => <option key={k} value={k}>{t(`wk_${k}`)}</option>)}</select></label>}
      {s.kind !== "none" && (
        <>
          <p className="note full">{t(`wh_${s.kind}`)}</p>
          {!masso && (
            <div className="host full">
              <label>{t("lkHost")}<input className="text" spellCheck={false} value={s.host} placeholder={t("lkHostHint")} title={t("lkHostHint")} onChange={(e) => put({ host: e.target.value })} /></label>
              <label>{t("lkPort")}<NumberField integer empty min={1} max={65535} value={s.port || null} placeholder={String(READ_PORTS[s.kind])} label={t("lkPort")} onChange={(v) => put({ port: v ?? 0 })} /></label>
            </div>
          )}
          {s.kind === "fluidnc" && <label>{t("watchWeb")}<NumberField integer empty min={1} max={65535} value={s.web || null} placeholder="80" label={t("watchWeb")} onChange={(v) => put({ web: v ?? 0 })} /></label>}
          {(shelly || s.kind === "duet" || s.kind === "linuxcnc") && <Password value={password} onChange={(v) => (setPassword(v), setResult(null))} kept={!!s.secret} label="lkPassword" />}
          {masso && <label className="full">{t("watchFolder")}<input className="text" spellCheck={false} value={s.path} placeholder={t("watchFolderHint")} onChange={(e) => put({ path: e.target.value })} /></label>}
          {choose && (devices.length > 1 || s.device ? (
            <label>{t(shelly ? "watchChannel" : "watchDevice")}
              <select value={s.device} onChange={(e) => put({ device: e.target.value })}>
                {(!s.device || !masso) && <option value="">{t(devices.length > 1 && !shelly ? "watchPick" : "watchOnly")}</option>}
                {s.device && !devices.some((d) => d.id === s.device) && <option value={s.device}>{s.device}</option>}
                {devices.map((d) => <option key={d.id} value={d.id}>{d.name || d.id}</option>)}
              </select>
            </label>
          ) : null)}
          {shelly && !meter && <><label>{t("watchWatts")}<NumberField empty min={0} max={1e7} value={s.watts || null} placeholder={t("watchWattsHint")} label={t("watchWatts")} onChange={(v) => put({ watts: v ?? 0 })} /></label><p className="note full">{t("watchWattsText")}</p></>}
          <p className="note full">{t(s.kind === "mtconnect" ? "watchAgent" : "watchUntried")}</p>
          <div className="full tested">
            <button type="button" disabled={result === "busy" || (!masso && !s.host.trim())} onClick={() => void test()}>{t(result === "busy" ? "watchReading" : "watchRead")}</button>
            {seen && (seen.ok ? open ? <p className="problem" role="status"><Icon name="warn" size={16} />{t("watchMany")}</p> : <p className="good" role="status"><Icon name="check" size={16} />{t("watchGood", text(seen))}</p> : <p className="problem" role="alert"><Icon name="warn" size={16} />{seen.message}</p>)}
          </div>
        </>
      )}
    </>
  );
}

function NamingForm({ value: n, onChange, extension }: { value: Naming; onChange: (n: Naming) => void; extension: string }) {
  const [example, setExample] = useState("");
  const put = (p: Partial<Naming>) => onChange({ ...n, ...p });
  useEffect(() => {
    let live = true;
    call<string>("link.name", { naming: n, extension }).then((s) => live && setExample(s), () => live && setExample(""));
    return () => void (live = false);
  }, [JSON.stringify(n), extension]);
  return (
    <>
      <label className="full">{t("namePattern")}<input className="text" spellCheck={false} value={n.pattern} onChange={(e) => put({ pattern: e.target.value })} /></label>
      <p className="note full">{t("namePatternText")}</p>
      <label>{t("nameMax")}<NumberField integer empty min={8} max={200} value={n.max || null} placeholder={t("nameMaxNone")} label={t("nameMax")} onChange={(v) => put({ max: v ?? 0 })} /></label>
      <label>{t("nameExtension")}<input className="text" spellCheck={false} value={n.extension} placeholder={t("nameExtensionOwn")} onChange={(e) => put({ extension: e.target.value })} /></label>
      <div className="full field-choice"><span>{t("nameCase")}</span><Choice value={n.case} label={t("nameCase")} options={[["keep", t("nameKeep")], ["upper", t("nameUpper")], ["lower", t("nameLower")]]} onChange={(x) => put({ case: x })} /></div>
      <div className="full"><Check on={n.plain} label={t("namePlain")} onChange={(plain) => put({ plain })} /></div>
      {example && <p className="facts full">{t("nameExample", example)}</p>}
    </>
  );
}

function MachineForm({ machine, close }: { machine: Machine; close: () => void }) {
  const { active } = useLinks();
  const [m, setM] = useState(machine);
  const [password, setPassword] = useState<Secret>(), [watch, setWatch] = useState<Secret>(), [meter, setMeter] = useState<Secret>();
  const put = (p: Partial<Machine>) => setM((m) => ({ ...m, ...p }));
  const secrets = { ...(password !== undefined && { password }), ...(watch !== undefined && { watch_password: watch }), ...(meter !== undefined && { meter_password: meter }) };
  const changed = !m.id || Object.keys(secrets).length > 0 || JSON.stringify(m) !== JSON.stringify(machine), chosen = m.id === active;
  const save = async () => {
    const id = await changeMachine("machine.set", { machine: m, ...secrets });
    if (id !== null) close();
  };
  return (
    <form className="record-side" onSubmit={(e) => (e.preventDefault(), void save())} aria-label={machineName(m)}>
      <header><h2>{m.id ? machineName(machine) : t("newMachine")}</h2>{chosen && <small>{t("activeMachine")}</small>}<Close close={close} /></header>
      <div className="scroll">
        <div className="form">
          <label className="full">{t("name")}<input className="text" data-focus value={m.name} placeholder={t(`m_${m.kind}` as Text)} onChange={(e) => put({ name: e.target.value })} /></label>
          <label>{t("machineKind")}<select value={m.kind} disabled={!!m.id} onChange={(e) => put({ kind: e.target.value, ...(!routed(e.target.value) && { output: "dxf" }) })}>{Object.keys(KINDS).map((k) => <option key={k} value={k.slice(2)}>{t(k as Text)}</option>)}</select></label>
          <label>{t("machineNote")}<input className="text" value={m.note} placeholder={t("machineNoteHint")} title={t("machineNoteHint")} onChange={(e) => put({ note: e.target.value })} /></label>
          {routed(m.kind) && <label className="full">{t("outputKind")}<select value={m.output} onChange={(e) => put({ output: e.target.value as Machine["output"] })}><option value="dxf">{t("sendsDxf")}</option><option value="nc">{t("sendsNc")}{m.post ? ` · ${m.post}` : ""}</option></select></label>}
        </div>
        {m.output === "dxf" && <details><summary>{t("dxfOptions")}</summary><DxfRows value={m.dxf} onChange={(dxf) => put({ dxf })} /></details>}
        {!m.id ? <p className="note">{t("saveFirst")}</p> : chosen ? (
          <p className="links">
            {routed(m.kind) && <button type="button" className="link" onClick={() => set({ dialog: { settings: "cam" } })}>{t("machineCam")}</button>}
            <button type="button" className="link" onClick={() => set({ dialog: { settings: "machine" } })}>{t("machineSpeed")}</button>
          </p>
        ) : (
          <div className="use-this"><button type="button" onClick={() => void changeMachine("machine.use", { id: m.id }).then((ok) => ok !== null && notify({ message: t("machineChosen", machineName(m)), good: true }))}><Icon name="check" size={16} />{t("useMachine")}</button><p className="note">{t("useMachineText")}</p></div>
        )}
        <h3>{t("linkTitle")}</h3>
        <div className="form"><LinkForm value={m.link} onChange={(link) => put({ link })} password={password} setPassword={setPassword} kinds={MACHINE_KINDS} name={machineName(m)} /></div>
        <h3>{t("nameTitle")}</h3>
        <div className="form"><NamingForm value={m.naming} onChange={(naming) => put({ naming })} extension={m.output === "dxf" ? "dxf" : "nc"} /></div>
        <h3>{t("watchTitle")}</h3>
        <p className="note">{t("watchText")}</p>
        <div className="form"><SourceForm value={m.watch} onChange={(watch) => put({ watch })} password={watch} setPassword={setWatch} machine={m} /></div>
        {m.watch.kind !== "none" && m.watch.kind !== "shelly" && <Check on={m.follow} label={t("follow")} hint={t("followText")} onChange={(follow) => put({ follow })} />}
        {m.watch.kind !== "shelly" && (
          <>
            <h3>{t("meterTitle")}</h3>
            <Check on={m.meter.kind === "shelly"} label={t("meterOn")} hint={t("meterText")} onChange={(on) => put({ meter: { ...m.meter, kind: on ? "shelly" : "none" } })} />
            {m.meter.kind === "shelly" && <div className="form"><SourceForm meter value={m.meter} onChange={(meter) => put({ meter })} password={meter} setPassword={setMeter} machine={m} /></div>}
          </>
        )}
      </div>
      <footer>
        {!!m.id && !chosen && <button type="button" className="quiet" onClick={() => void changeMachine("machine.remove", { id: m.id }).then((ok) => ok !== null && close())}>{t("machineRemove")}</button>}
        <button className="main" disabled={!changed}>{t("save")}</button>
      </footer>
    </form>
  );
}

function TargetForm({ target, close }: { target: Target; close: () => void }) {
  const [x, setX] = useState(target);
  const [password, setPassword] = useState<Secret>();
  const [zip, setZip] = useState<Secret>();
  const put = (p: Partial<Target>) => setX((x) => ({ ...x, ...p }));
  const changed = !x.id || password !== undefined || zip !== undefined || JSON.stringify(x) !== JSON.stringify(target), printer = x.use === "printer";
  const save = async () => {
    if ((await changeTarget("target.set", { target: x, ...(password !== undefined && { password }), ...(zip !== undefined && { zip_password: zip }) })) !== null) close();
  };
  return (
    <form className="record-side" onSubmit={(e) => (e.preventDefault(), void save())} aria-label={x.name || t(printer ? "newPrinter" : "newPartner")}>
      <header><h2>{x.id ? target.name : t(printer ? "newPrinter" : "newPartner")}</h2>{!!x.id && <small>{t(printer ? "labelPrinter" : "partner")}</small>}<Close close={close} /></header>
      <div className="scroll">
        <div className="form">
          <label className="full">{t("name")}<input className="text" data-focus value={x.name} onChange={(e) => put({ name: e.target.value })} /></label>
          {!printer && <label className="full">{t("mailTo")}<input className="text" type="email" value={x.mail} onChange={(e) => put({ mail: e.target.value })} /></label>}
        </div>
        <h3>{t("linkTitle")}</h3>
        <div className="form"><LinkForm value={x.link} onChange={(link) => put({ link })} password={password} setPassword={setPassword} kinds={printer ? ["raw"] : PARTNER_KINDS} name={x.name} /></div>
        {!printer && (
          <>
            <h3>{t("contents")}</h3>
            <ContentsPick value={x.contents} onChange={(contents) => put({ contents })} />
            <div className="form"><Password value={zip} onChange={setZip} kept={!!x.lock} label="zipLock" /></div>
            <p className="note">{t("zipLockText")}</p>
            <Check on={x.sign} label={t("signPackage")} hint={t("signPackageText")} onChange={(sign) => put({ sign })} />
          </>
        )}
      </div>
      <footer>
        {!!x.id && <button type="button" className="quiet" onClick={() => void changeTarget("target.remove", { id: x.id }).then((ok) => ok !== null && close())}>{t("remove")}</button>}
        <button className="main" disabled={!changed || !x.name.trim()}>{t("save")}</button>
      </footer>
    </form>
  );
}

// ---------------------------------------------------------------- geçmiş

const CHIP: Record<string, string> = { failed: "late", sent: "done" };
export const stateText = (d: Delivery) => t(d.draft ? "st_draft" : d.now ? "st_now" : `st_${d.state}`);
/** Gönderilmiş dosya hakkında bilinmesi gereken; önemli olan önce. */
const remark = (d: Delivery): Text | null =>
  d.state === "cancelled" ? (d.left ? "leftover" : null) : d.state !== "sent" || d.draft ? null : d.gone ? "goneOnMachine" : d.old && !d.cut ? "oldOnMachine" : d.same ? "sameThere" : !d.checked && d.what !== "labels" ? "unchecked" : null;

function Log() {
  const { deliveries, ready } = useLinks();
  if (ready && !deliveries.length) return <div className="none"><h2>{t("logEmpty")}</h2><p>{t("logEmptyText")}</p></div>;
  return (
    <div className="scroll">
      <table className="grid log">
        <thead><tr><th>{t("logFile")}</th><th className="minor">{t("project")}</th><th>{t("logPlace")}</th><th className="minor">{t("logWhen")}</th><th>{t("logState")}</th><th /></tr></thead>
        <tbody>{deliveries.map((d) => <LogRow key={d.id} d={d} />)}</tbody>
      </table>
    </div>
  );
}

function LogRow({ d }: { d: Delivery }) {
  const [name, setName] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // Bildirim kapansa da sayfa açık kaldıkça satırda durur.
  const [seen, setSeen] = useState<"different" | "missing" | null>(null);
  const note = remark(d), exists = d.state === "failed" && d.fault === "exists", stuck = d.state === "waiting" || d.state === "failed";
  const run = (args: Record<string, unknown>) => void sending("send.retry", { id: d.id, ...args }).then((ok) => ok && setName(null));
  const ask = () => set({ dialog: { ask: t("overwriteAsk", d.name), text: t("overwriteText"), actions: [{ label: t("overwrite"), run: () => (set({ dialog: null }), run({ overwrite: true })) }, { label: t("cancel"), main: true, run: () => set({ dialog: null }) }] } });
  const check = async () => {
    setBusy(true);
    try {
      const r = await call<"same" | "different" | "missing" | "unknown">("send.check", { id: d.id });
      setSeen(r === "different" || r === "missing" ? r : null);
      notify({ message: t(`ck_${r}`, d.name), good: r === "same" });
    } catch (e) {
      notify(failure(e));
    }
    setBusy(false);
  };
  return (
    <tr className={d.state === "cancelled" ? "off" : ""}>
      <td className="long" title={d.name}>{d.name}<small className="under">{d.what === "package" ? t("sendPartner") : d.what === "labels" ? t("labels") : t("revisionShort", d.revision)}{d.size > 0 && ` · ${num(Math.max(1, d.size / 1024), 0)} KB`}</small></td>
      <td className="minor long" title={d.project}>{d.project}</td>
      <td className="long">{d.place_name}</td>
      <td className="minor">{when(d.done ?? d.created)}</td>
      <td className="why"><span className={`state ${CHIP[d.state] ?? ""}`}>{stateText(d)}</span>
        {stuck && d.message && <p className="problem">{d.message}</p>}
        {seen && <p className="problem">{t(`ck_${seen}`, d.name)}</p>}
        {note && <p className={note === "sameThere" || note === "unchecked" ? "note" : "problem"}>{t(note)}</p>}
        {d.reply && <p className="note">{t("received", d.reply.by, when(d.reply.at))}{d.reply.note && `: ${d.reply.note}`}</p>}
      </td>
      <td className="does">
        {name !== null ? (
          <form className="with-button" onSubmit={(e) => (e.preventDefault(), run({ name }))}><input className="text" autoFocus value={name} aria-label={t("newName")} onChange={(e) => setName(e.target.value)} /><button className="main" disabled={!name.trim() || name === d.name}>{t("send")}</button><button type="button" className="quiet" title={t("cancel")} aria-label={t("cancel")} onClick={() => setName(null)}><Icon name="x" size={15} /></button></form>
        ) : (
          <div>
            {exists ? <><button onClick={() => setName(d.name)}>{t("rename")}</button><button onClick={ask}>{t("overwrite")}</button></> : stuck && !d.now && <button onClick={() => run({})}>{t("retry")}</button>}
            {stuck && !d.now && <button className="quiet" onClick={() => void sending("send.cancel", { ids: [d.id] })}>{t("giveUp")}</button>}
            {d.state === "sent" && !d.draft && d.what !== "labels" && d.checked && <button disabled={busy} onClick={() => void check()}>{t("checkThere")}</button>}
          </div>
        )}
      </td>
    </tr>
  );
}

/** Ortağın "teslim aldım" dosyası. */
async function openReply() {
  try {
    const data = await chooseText("json");
    if (data === null) return;
    const { delivery: d, newest } = await call<{ delivery: Delivery; newest: number }>("send.reply", { data });
    const by = d.reply?.by || d.place_name;
    if (newest > d.revision) notify({ message: t("replyOld", by, d.revision, newest) });
    else notify({ message: t("replyDone", by, d.project, d.revision), good: true });
    void loadLinks();
  } catch (e) {
    notify(failure(e));
  }
}
