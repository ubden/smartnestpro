import { useState } from "react";
import { call, failure } from "../api";
import { len, paperOf, t, type Text, unitName } from "../i18n";
import { actions, notify, set, type SettingsPage, useApp } from "../store";
import { AboutPage, Powered } from "./About";
import { CamPage } from "./Cam";
import { MaterialsPage } from "./Materials";
import { CostPage, MachinePage } from "./Workshop";
import type { Company, Settings } from "../types";
import { Choice, Modal, Row, TextField } from "../ui";

export const CURRENCIES = ["TRY", "EUR", "USD", "GBP"] as const;
const FIELDS: [keyof Company, Text][] = [["name", "companyName"], ["address", "address"], ["phone", "phone"], ["email", "email"], ["tax_office", "taxOffice"], ["tax_no", "taxNo"], ["drawn_by", "drawnBy"], ["approved_by", "approvedBy"]];
const MORE: [keyof Company, Text][] = [["mersis", "mersis"], ["registry", "registry"], ["extra_name", "extraName"], ["extra_value", "extraValue"], ["number_pattern", "numberPattern"]];

export function General({ value, onChange }: { value: Settings; onChange: (s: Settings) => void }) {
  return (
    <>
      <Row label={t("language")}><Choice value={value.language} label={t("language")} options={[["tr", "Türkçe"], ["en", "English"], ["de", "Deutsch"]]} onChange={(language) => onChange({ ...value, language })} /></Row>
      <Row label={t("unit")}><Choice value={value.unit} label={t("unit")} options={[["mm", "mm"], ["inch", t("inch")]]} onChange={(unit) => onChange({ ...value, unit })} /></Row>
      <Row label={t("currency")}><Choice value={value.currency} label={t("currency")} options={CURRENCIES.map((c) => [c, c] as const)} onChange={(currency) => onChange({ ...value, currency })} /></Row>
    </>
  );
}

/** Seçilen resmi en çok 1200 piksellik PNG'ye çevirir; belgeler yalnız PNG okur. */
async function logoOf(file: File): Promise<string> {
  const url = URL.createObjectURL(file), image = new Image();
  try {
    image.src = url;
    await image.decode();
    // Vektör logo büyütülür, resim büyütülmez.
    const w = image.naturalWidth || 600, h = image.naturalHeight || 300, most = 1200 / Math.max(w, h), k = file.type.includes("svg") ? most : Math.min(1, most);
    const canvas = Object.assign(document.createElement("canvas"), { width: Math.max(1, Math.round(w * k)), height: Math.max(1, Math.round(h * k)) });
    canvas.getContext("2d")!.drawImage(image, 0, 0, canvas.width, canvas.height);
    return canvas.toDataURL("image/png").split(",")[1]!;
  } finally {
    URL.revokeObjectURL(url);
  }
}

function LogoField({ value, onChange }: { value: Company; onChange: (c: Company) => void }) {
  const [bad, setBad] = useState(false);
  return (
    <div className="logo-field full">
      {value.logo ? <img src={`data:image/png;base64,${value.logo}`} alt={t("logo")} /> : <span />}
      <div>
        <label className="pick">
          {t("chooseLogo")}
          <input type="file" accept="image/png,image/jpeg,image/svg+xml,image/webp" onChange={(e) => {
            const file = e.target.files?.[0];
            e.target.value = "";
            if (file) logoOf(file).then((logo) => (setBad(false), onChange({ ...value, logo })), () => setBad(true));
          }} />
        </label>
        {value.logo && <button className="link" onClick={() => onChange({ ...value, logo: "" })}>{t("removeLogo")}</button>}
        <small>{t(bad ? "logoBad" : "logoText")}</small>
      </div>
    </div>
  );
}

/** `full`: Ayarlar'daki uzun hâli; sihirbazda yalnız temel alanlar sorulur. */
export function CompanyForm({ value, onChange, full }: { value: Company; onChange: (c: Company) => void; full?: boolean }) {
  return (
    <div className="form">
      <LogoField value={value} onChange={onChange} />
      {(full ? [...FIELDS, ...MORE] : FIELDS).map(([k, label]) => (
        <label key={k} className={k === "address" || k === "name" ? "full" : ""}>
          {t(label)}
          <TextField keep value={value[k]} label={t(label)} onChange={(x) => onChange({ ...value, [k]: x })} />
        </label>
      ))}
      {full && (
        <>
          <p className="note full">{t("numberPatternText")}</p>
          <div className="accent-field full">
            {t("accent")}
            <input type="color" aria-label={t("accent")} value={value.accent || "#59646c"} onChange={(e) => onChange({ ...value, accent: e.target.value })} />
            {value.accent && <button className="link" onClick={() => onChange({ ...value, accent: "" })}>{t("noAccent")}</button>}
          </div>
        </>
      )}
    </div>
  );
}

const PAGES: [SettingsPage, Text][] = [["general", "se_general"], ["company", "se_company"], ["project", "se_project"], ["materials", "se_materials"], ["machine", "se_machine"], ["cam", "se_cam"], ["cost", "se_cost"], ["about", "se_about"]];

/** `back`: maliyet penceresinden gelindiyse kapanınca oraya dönülür. */
export function SettingsDialog({ start = "general", back }: { start?: SettingsPage; back?: boolean }) {
  const { boot } = useApp();
  const { settings: s, company, version } = boot!;
  const [page, setPage] = useState(start);
  const close = () => set({ dialog: back ? "cost" : null });
  return (
    <Modal close={close} className="settings" title={t("settings")}>
      <nav aria-label={t("settings")}>
        {PAGES.map(([p, name]) => <button key={p} className={p === page ? "on" : ""} aria-current={p === page ? "page" : undefined} data-focus={p === page || undefined} onClick={() => setPage(p)}>{t(name)}</button>)}
        <footer><small>SmartNestPro {version}</small><Powered /></footer>
      </nav>
      <section className={page} key={page}>
        <select className="narrow-pick" aria-label={t("settings")} value={page} onChange={(e) => setPage(e.target.value as SettingsPage)}>{PAGES.map(([p, name]) => <option key={p} value={p}>{t(name)}</option>)}</select>
        <h3>{t(PAGES.find((p) => p[0] === page)![1])}</h3>
        {page === "general" && (
          <>
            <General value={s} onChange={(x) => void actions.settings(x)} />
            <Row label={t("theme")}><Choice value={s.theme} label={t("theme")} options={[["system", t("system")], ["light", t("light")], ["dark", t("dark")]]} onChange={(theme) => void actions.settings({ ...s, theme })} /></Row>
          </>
        )}
        {page === "company" && <><p className="note">{t("companyText")}</p><CompanyForm full value={company} onChange={(c) => void actions.company(c)} /></>}
        {page === "project" && <ProjectPage />}
        {page === "materials" && <MaterialsPage />}
        {page === "machine" && <MachinePage />}
        {page === "cam" && <CamPage />}
        {page === "cost" && <CostPage />}
        {page === "about" && <AboutPage />}
      </section>
    </Modal>
  );
}

/** Yeni projenin başlangıç değerleri ve sektör paketi. */
function ProjectPage() {
  const { boot, view, sectors } = useApp();
  const s = boot!.settings;
  const [sector, setSector] = useState(s.sector);
  const machines = sectors.find((k) => k.id === sector)?.machines ?? [];
  const [machine, setMachine] = useState(s.machine);
  const tool = machines.includes(machine) ? machine : machines[0]!;
  const apply = async () => {
    try {
      await actions.settings(await call<Settings>("sector.apply", { settings: s, sector, machine: tool }));
      notify({ message: t("sectorApplied"), good: true });
    } catch (e) {
      notify(failure(e));
    }
  };
  return (
    <>
      <p className="note">{t("defaultsText")}</p>
      <p className="facts">{s.plates.map((p) => `${len(p.width)} × ${len(p.height)}`).join(", ")} {unitName()} · {t(`me_${s.nest.method}`)} · {t("gapLabel")} {len(s.nest.gap)} · {t("edgeLabel")} {len(s.nest.edge)}</p>
      <button onClick={() => void actions.settings({ ...s, nest: view!.nest, plates: view!.plates.filter((p) => p.stock === null) })}>{t("saveDefaults")}</button>
      <Row label={t("paper")}>
        <select value={s.paper} aria-label={t("paper")} onChange={(e) => void actions.settings({ ...s, paper: e.target.value as Settings["paper"] })}>
          {(["a4", "a3", "ansi_a", "ansi_b"] as const).map((p) => <option key={p} value={p}>{paperOf(p)}</option>)}
        </select>
      </Row>
      <h4>{t("sector")}</h4>
      <Row label={t("sector")}><select value={sector} aria-label={t("sector")} onChange={(e) => setSector(e.target.value)}>{sectors.map((k) => <option key={k.id} value={k.id}>{t(`s_${k.id}` as Text)}</option>)}</select></Row>
      <Row label={t("machine")}><select value={tool} aria-label={t("machine")} onChange={(e) => setMachine(e.target.value)}>{machines.map((m) => <option key={m} value={m}>{t(`m_${m}` as Text)}</option>)}</select></Row>
      <p className="note">{t("applySectorText")}</p>
      <button onClick={() => void apply()}>{t("applySector")}</button>
    </>
  );
}
