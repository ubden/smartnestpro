import { useEffect, useState } from "react";
import { call } from "../api";
import { clock } from "../dialogs/Cost";
import { arrange, type BoardSet, hour, now, type Panel, type Role, useFloor } from "../floor";
import { num, t } from "../i18n";
import { notify } from "../store";
import { Choice, Icon, Modal, Row, TextField } from "../ui";
import { useTick } from "./Floor";

const ROLES = (): [Role, string][] => [["operator", t("role_operator")], ["viewer", t("role_viewer")]];

/** Atölye ekranını açma, cihaz ekleme ve çıkarma. */
export function Devices() {
  const { set: own, status, asks, devices } = useFloor().floor!.board;
  const [adding, setAdding] = useState(false), [gone, setGone] = useState<{ id: number; name: string } | null>(null), [busy, setBusy] = useState(false);
  const [blocked, setBlocked] = useState<boolean | null>(null);
  const save = async (x: Partial<BoardSet>) => {
    setBusy(true);
    const ok = await arrange("board.set", { board: { ...own, ...x } });
    setBusy(false);
    return ok;
  };
  useEffect(() => {
    if (!own.on) return setBlocked(null);
    let live = true;
    const look = () => void call<{ blocked: boolean | null }>("board.wall").then((r) => live && setBlocked(r.blocked), () => undefined);
    look();
    // Windows'un sorusu, sunucu açıldıktan sonra yanıtlanır.
    const id = setInterval(look, 10_000);
    return () => {
      live = false;
      clearInterval(id);
    };
  }, [own.on]);
  return (
    <div className="scroll devices">
      <section>
        <h2>{t("panelTitle")}{own.on && <span className={`state ${status.running ? "done" : "late"}`}>{status.running ? t("openState") : t("panelStarting")}</span>}</h2>
        <p className="note">{t("panelText")}</p>
        {!own.on ? (
          <div className="before">
            <h3>{t("panelFirst")}</h3>
            <ul><li>{t("panelWall")}</li><li>{t("panelSafe")}</li><li>{t("panelRecord")}</li></ul>
            <button className="main" disabled={busy} onClick={() => void save({ on: true })}>{t("panelOn")}</button>
          </div>
        ) : (
          <>
            {status.fault && <p className="warn">{status.fault}</p>}
            {status.running && !status.network && <p className="warn">{t("panelNoNet")}</p>}
            {blocked && <p className="warn">{t("panelBlocked")}</p>}
            {status.running && status.link && <p className="address"><span>{t("panelAddress")}</span><b>{status.link}</b></p>}
            {!!devices.length && !blocked && status.running && status.network && !status.reached && <p className="note">{t("panelUnseen")}</p>}
            <div className="buttons"><button className="main" disabled={!status.running} onClick={() => setAdding(true)}><Icon name="plus" size={16} />{t("addDevice")}</button><button disabled={busy} onClick={() => void save({ on: false })}>{t("panelOff")}</button></div>
          </>
        )}
      </section>
      {asks.map((a) => <AskCard key={a.id} a={a} />)}
      {(own.on || !!devices.length) && (
        <section>
          <h2>{t("tabDevices")}</h2>
          {!devices.length ? <p className="note"><b>{t("noDevices")}.</b> {t("noDevicesText")}</p> : (
            <ul className="device-list">
              {devices.map((d) => (
                <li key={d.id}>
                  <div><TextField keep value={d.name} placeholder={t("unnamedDevice")} label={t("deviceName")} onChange={(name) => void arrange("board.device", { id: d.id, name, role: d.role })} /><small>{t("deviceSeen")}: {hour(d.seen)}</small></div>
                  <select value={d.role} aria-label={t("deviceRole")} onChange={(e) => void arrange("board.device", { id: d.id, name: d.name, role: e.target.value })}>{ROLES().map(([r, text]) => <option key={r} value={r}>{text}</option>)}</select>
                  <button onClick={() => setGone(d)}>{t("removeDevice")}</button>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}
      {own.on && <Network own={own} status={status} busy={busy} save={save} />}
      {adding && <PairDialog close={() => setAdding(false)} />}
      {gone && (
        <Modal className="ask" title={t("removeDeviceAsk", gone.name || t("unnamedDevice"))} close={() => setGone(null)}>
          <p>{t("removeDeviceText")}</p>
          <footer><button onClick={() => setGone(null)}>{t("cancel")}</button><button className="main" data-focus onClick={() => void arrange("board.remove", { id: gone.id }).then((ok) => ok && setGone(null))}>{t("removeDevice")}</button></footer>
        </Modal>
      )}
    </div>
  );
}

function Network({ own, status, busy, save }: { own: BoardSet; status: Panel["status"]; busy: boolean; save: (x: Partial<BoardSet>) => Promise<boolean> }) {
  const [port, setPort] = useState(String(own.port)), [host, setHost] = useState(own.host);
  const good = /^\d{1,5}$/.test(port) && +port > 0 && +port < 65536;
  return (
    <details className="network">
      <summary>{t("panelMore")}</summary>
      <Row label={t("panelPort")}><input className="text" inputMode="numeric" aria-label={t("panelPort")} aria-invalid={!good} value={port} onChange={(e) => setPort(e.target.value.trim())} /></Row>
      <Row label={t("panelHost")}><input className="text" aria-label={t("panelHost")} placeholder={t("panelHostHint")} value={host} onChange={(e) => setHost(e.target.value)} /></Row>
      <button disabled={busy || !good || (+port === own.port && host.trim() === own.host)} onClick={() => void save({ port: +port, host })}>{t("panelApply")}</button>
      {!!status.links && status.links.length > 1 && <p className="note">{status.links.join(" · ")}</p>}
    </details>
  );
}

function AskCard({ a, done }: { a: Panel["asks"][number]; done?: () => void }) {
  const [name, setName] = useState(a.name), [role, setRole] = useState(a.role);
  const answer = async (yes: boolean) => {
    if (!(await arrange("board.answer", { ask: a.id, yes, name, role }))) return;
    if (yes) notify({ message: t("deviceAdded"), good: true });
    done?.();
  };
  return (
    <section className="asking">
      <h2>{t("askTitle")}</h2>
      <p>{t("askText")}</p>
      <p className="number-big">{a.number}</p>
      <div className="form">
        <label>{t("deviceName")}<input className="text" maxLength={40} value={name} onChange={(e) => setName(e.target.value)} /></label>
        <label>{t("deviceRole")}<select value={role} onChange={(e) => setRole(e.target.value as Role)}>{ROLES().map(([r, text]) => <option key={r} value={r}>{text}</option>)}</select></label>
      </div>
      <small>{t("askFrom", a.peer)}</small>
      <div className="buttons"><button onClick={() => void answer(false)}>{t("askNo")}</button><button className="main" onClick={() => void answer(true)}>{t("askYes")}</button></div>
    </section>
  );
}

function PairDialog({ close }: { close: () => void }) {
  const { pair, asks, status } = useFloor().floor!.board;
  const [role, setRole] = useState<Role>("operator");
  useTick();
  const make = (role: Role) => (setRole(role), void arrange("board.pair", { role }));
  useEffect(() => {
    void arrange("board.pair", { role: "operator" });
    return () => void arrange("board.unpair");
  }, []);
  const left = pair ? pair.until - now() : 0;
  if (asks[0]) return <Modal className="pair" title={t("addDevice")} close={close}><AskCard key={asks[0].id} a={asks[0]} done={close} /></Modal>;
  const file = `${status.link ?? ""}/smartnestpro.cer`;
  return (
    <Modal className="pair" title={t("addDevice")} close={close}>
      <Choice value={role} label={t("deviceRole")} options={ROLES()} onChange={make} />
      <p className="note">{t(role === "viewer" ? "roleViewerText" : "roleOperatorText")}</p>
      {pair && left > 0 ? (
        <div className="pair-code">
          {pair.qr && <svg viewBox={`0 0 ${pair.qr.size} ${pair.qr.size}`} role="img" aria-label={pair.link} shapeRendering="crispEdges"><rect width="100%" height="100%" fill="#fff" /><path d={pair.qr.path} fill="#000" /></svg>}
          <div><p>{t("pairScan")}</p><p className="address"><span>{t("panelAddress")}</span><b>{status.link}</b></p><p className="address"><span>{t("pairCode")}</span><b className="code">{pair.code}</b></p><small>{t("pairLeft", clock(left))}</small></div>
        </div>
      ) : pair !== null || left <= 0 ? <p className="note">{t("pairOver")} <button className="link" onClick={() => make(role)}>{t("pairAgain")}</button></p> : null}
      <details open><summary>{t("pairWarn")}</summary><p className="note">{t("pairWarnText")}</p></details>
      <details><summary>{t("pairInstall")}</summary><p className="note">{t("pairInstallText", file)}</p><code>{status.print}</code></details>
    </Modal>
  );
}

export const months = (n: number) => (n ? t("keepFor", num(n)) : t("keepEver"));
