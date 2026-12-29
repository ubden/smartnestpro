import { useEffect, useRef, useState } from "react";
import { call, failure, web } from "../api";
import { setLocale, t, type Text } from "../i18n";
import { act, actions, firstSample, notify, set, useApp } from "../store";
import type { Settings } from "../types";
import { Icon } from "../ui";
import { SectorArt } from "./Samples";
import { DemoBar, Powered } from "./About";
import { CompanyForm, General } from "./Settings";

/** Dil ve birim, sektör ve makine, firma. Başlangıç değerleri sektör paketinden gelir. */
export function Wizard() {
  const { boot, sectors } = useApp();
  const [step, setStep] = useState(0);
  const page = useRef<HTMLElement>(null);
  // Önceki adımın kaydırma yeri kalırsa yeni adımın başlığı görünmez.
  useEffect(() => void page.current?.scrollTo(0, 0), [step]);
  const [s, setS] = useState<Settings>(boot!.settings);
  const [company, setCompany] = useState(boot!.company);
  const [touched, setTouched] = useState({ sector: false, machine: false });
  const change = (x: Settings) => {
    setLocale(x);
    setS(x);
  };
  const sector = sectors.find((k) => k.id === s.sector) ?? sectors[0]!;
  const finish = async (sample: string | null, own = { sector: s.sector, machine: s.machine }) => {
    try {
      // Malzeme adları seçilen dilde gelsin diye paket en sonda uygulanır.
      const settings = await call<Settings>("sector.apply", { settings: s, ...own });
      if (!(await act("company.set", { company }))) return;
      set({ boot: { ...boot!, company } });
      await actions.settings({ ...settings, ready: true });
      if (sample) actions.sample(sample, true);
    } catch (e) {
      notify(failure(e));
    }
  };
  return (<>
    {web && <DemoBar />}
    <main className="wizard" ref={page}>
      <div>
        <ol aria-hidden>{[0, 1, 2].map((i) => <li key={i} className={i <= step ? "on" : ""} />)}</ol>
        {step === 0 && (
          <>
            <h1>{t("welcome")}</h1>
            <p>{t("welcomeText")}</p>
            <General value={s} onChange={change} />
          </>
        )}
        {step === 1 && (
          <>
            <h1>{t("sectorTitle")}</h1>
            <div className="tiles" role="radiogroup" aria-label={t("sectorTitle")}>
              {sectors.map((k) => (
                <button key={k.id} role="radio" aria-checked={touched.sector && k.id === s.sector} onClick={() => (setTouched({ sector: true, machine: k.machines.length === 1 }), change({ ...s, sector: k.id, machine: k.machines.includes(s.machine) ? s.machine : k.machines[0]! }))}>
                  <SectorArt id={k.id} />
                  {t(`s_${k.id}` as Text)}
                </button>
              ))}
            </div>
            {touched.sector && (
              <>
                <h2>{t("machineTitle")}</h2>
                <div className="tiles small" role="radiogroup" aria-label={t("machineTitle")}>
                  {sector.machines.map((m) => (
                    <button key={m} role="radio" aria-checked={touched.machine && m === s.machine} onClick={() => (setTouched({ ...touched, machine: true }), change({ ...s, machine: m }))}>{t(`m_${m}` as Text)}</button>
                  ))}
                </div>
                <p className="note">{t("presetNote")}</p>
              </>
            )}
          </>
        )}
        {step === 2 && (
          <>
            <h1>{t("companyTitle")}</h1>
            <p>{t("companyText")}</p>
            <CompanyForm value={company} onChange={setCompany} />
          </>
        )}
        <footer>
          {step > 0 && <button className="quiet" onClick={() => setStep(step - 1)}><Icon name="back" />{t("back")}</button>}
          <span />
          {step === 2 && <button onClick={() => void finish(firstSample(sector.id))}>{t("trySample")}</button>}
          {step < 2 ? (
            <button className={web && step === 0 ? "" : "main"} disabled={step === 1 && !(touched.sector && touched.machine)} onClick={() => setStep(step + 1)}>{t("next")}</button>
          ) : (
            <button className="main" onClick={() => void finish(null)}>{t("finish")}</button>
          )}
          {web && step === 0 && <button className="main" onClick={() => void finish("mixed", { sector: "metal", machine: "laser" })}><Icon name="play" size={16} />{t("demoStart")}</button>}
        </footer>
        <Powered />
      </div>
    </main>
  </>);
}
