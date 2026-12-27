import { ART } from "../art";
import { t, type Text } from "../i18n";
import { actions, set, useApp } from "../store";
import { Icon, Modal } from "../ui";

export const SectorArt = ({ id }: { id: string }) => (
  <svg viewBox="0 0 62 46" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round" strokeLinecap="round" aria-hidden><path d={ART[id] ?? ART.hobby} /></svg>
);

/** Her sektörden denenmiş bir iş; kullanıcının sektörü önde. */
export function SamplesDialog() {
  const { sectors, boot } = useApp();
  const own = boot!.settings.sector, close = () => set({ dialog: null });
  const list = [...sectors].sort((a, b) => +(b.id === own) - +(a.id === own)).flatMap((s) => s.samples.map((id) => ({ id, sector: s.id })));
  return (
    <Modal close={close} className="samples" label={t("samples")}>
      <header><h2>{t("samples")}</h2><button className="quiet" onClick={close} title={t("close")}><Icon name="x" /></button></header>
      <p className="note">{t("samplesText")}</p>
      <div className="tiles">
        {list.map((s, i) => (
          <button key={s.id} data-focus={i === 0 || undefined} onClick={() => (close(), actions.sample(s.id))}>
            <SectorArt id={s.sector} />
            <b>{t(`x_${s.id}` as Text)}</b>
            <small>{t(`s_${s.sector}` as Text)}</small>
          </button>
        ))}
      </div>
    </Modal>
  );
}
