import { useEffect, useState } from "react";
import { call, failure } from "../api";
import { floorName } from "../floor";
import { money, t } from "../i18n";
import { changeMachine, openLinks } from "../links";
import { notify, set, useApp } from "../store";
import { Icon, Modal } from "../ui";
import { clock } from "./Cost";

interface Row { id: number; name: string; kind: string; suits: boolean; seconds: number | null; cost: number | null; missing: string[] }

/** Aynı işin her makinedeki süresi ve maliyeti, yan yana. */
export function CompareMachines() {
  const { boot } = useApp();
  const [data, setData] = useState<{ active: number; rows: Row[] } | null>(null);
  const close = () => set({ dialog: null });
  const load = () => call<{ active: number; rows: Row[] }>("floor.compare").then(setData, (e) => (notify(failure(e)), close()));
  // Yalnız açılışta; makine değişince ayrıca okunur.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => void load(), []);
  const able = data?.rows.filter((r) => r.suits) ?? [];
  const least = (k: "seconds" | "cost") => (able.length > 1 ? Math.min(...able.map((r) => r[k] ?? Infinity)) : null);
  const quick = least("seconds"), cheap = least("cost");
  const use = (id: number) => void changeMachine("machine.use", { id }).then((ok) => (ok === null ? undefined : load()));
  return (
    <Modal className="compare-machines" title={t("compareMachines")} close={close}>
      <p className="note">{t("compareWhy")}</p>
      {data?.rows.length === 1 && <p className="note">{t("compareOne")} <button className="link" onClick={() => (close(), openLinks("machines"))}>{t("pageMachines")}</button></p>}
      <ul className="versus">
        {data?.rows.map((r) => (
          <li key={r.id} className={r.id === data.active ? "on" : ""}>
            <div><b>{floorName(r)}</b>{!r.suits ? <small>{t("compareNot")}</small> : !!r.missing.length && <small className="warn">{t("compareMissing")}</small>}</div>
            {r.suits && <><span className={r.seconds === quick ? "best" : ""}>{r.seconds ? clock(r.seconds) : "—"}</span><span className={r.cost === cheap ? "best" : ""}>{r.cost === null ? "—" : money(r.cost, boot!.settings.currency)}</span></>}
            <div className="does-this">{r.id === data.active ? <span className="state done"><Icon name="check" size={13} />{t("compareHere")}</span> : r.suits && <button onClick={() => use(r.id)}>{t("compareUse")}</button>}</div>
          </li>
        ))}
      </ul>
    </Modal>
  );
}
