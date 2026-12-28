import { count, size, t } from "../i18n";
import { actions, set, shapes, useApp } from "../store";
import type { Part, SourceFile } from "../types";
import { Icon, NumberField, TextField, Thumb } from "../ui";

export function PartsPanel() {
  const { view, selection, review } = useApp();
  const v = view!;
  const total = v.parts.reduce((s, p) => s + p.quantity, 0);
  return (
    <aside className="left" aria-label={t("parts")}>
      <header>
        <div><h2>{t("parts")}</h2>{!!v.parts.length && <small>{v.parts.length} · {count(total, "copies")}</small>}</div>
        <button className="quiet" onClick={() => set({ dialog: "library" })} title={t("fromLibrary")} aria-label={t("fromLibrary")}><Icon name="list" /></button>
        <button className="quiet" onClick={() => void actions.choose()} title={t("addFiles")} aria-label={t("addFiles")}><Icon name="plus" /></button>
      </header>
      <div className="scroll">
        {v.files.map((f) => (
          <FileGroup key={f.id} file={f} parts={v.parts.filter((p) => p.file === f.id)} selection={selection} />
        ))}
      </div>
      {!!v.parts.length && !review.length && <footer><button onClick={() => set({ dialog: "order" })}><Icon name="list" size={16} />{t("makeOrder")}</button></footer>}
    </aside>
  );
}

/** Aynı dosyadan gelen adlar aynı başlar; ayıran son kısım görünür kalır. */
function tail(name: string, alone: boolean) {
  if (alone || name.length < 18) return undefined;
  const words = name.split(" ");
  let out = words.pop()!;
  while (words.length && out.length + words.at(-1)!.length < 14) out = `${words.pop()} ${out}`;
  return `… ${out}`;
}

function FileGroup({ file, parts, selection }: { file: SourceFile; parts: Part[]; selection: number[] }) {
  const { view } = useApp();
  const ask = file.fixes.filter((f) => f.kind === "ask").length;
  const open = () => set({ review: [file.id], inspect: file.id });
  // Tek parçalı dosyada dosya satırı ile parça satırı aynı şeyi iki kez söylerdi.
  const single = parts.length === 1;
  const flags = [!file.confirmed && t("unconfirmed"), file.habit && t("habitTag"), ask > 0 && `${t("ask")} ${ask}`].filter((x) => x !== false);
  return (
    <section className="file">
      {!single && <div className="file-head">
        <button onClick={open} title={t("details")}>
          <b>{file.name}</b>
          <small>
            {size(file.size)}
            {flags.map((f) => <em key={f}>{f}</em>)}
          </small>
        </button>
        <button className="quiet" onClick={() => void actions.removeFiles([file.id])} title={t("remove")}><Icon name="x" size={14} /></button>
      </div>}
      {!parts.length && <p className="note">{t("noParts")}</p>}
      <ul>
        {parts.map((p) => {
          const on = selection.includes(p.id);
          const blocked = view!.blocked.some((b) => b.part === p.id);
          return (
            <li key={p.id} className={on ? "on" : p.quantity || p.most ? "" : "off"} onClick={(e) => !(e.target as HTMLElement).closest("input:not(.plain), button") && actions.select(p.id, e.ctrlKey || e.metaKey || e.shiftKey)}>
              {single ? <button className="peek" onClick={() => (actions.select(p.id, false), open())} title={`${t("details")}: ${file.name}`}><Thumb shape={shapes.get(p.shape)} /></button> : <Thumb shape={shapes.get(p.shape)} />}
              <span className="part">
                <TextField className="plain" value={p.name} shown={tail(p.name, parts.length === 1)} label={t("name")} onChange={(name) => void actions.part([p.id], { name })} />
                <small>
                  <span className="no">{view!.parts.indexOf(p) + 1}</span>
                  <span className="dims">{size(p.size)}</span>
                  {blocked && <em>{t("blockedTag")}</em>}
                  {single && !!flags.length && <button className="flag" onClick={open} title={flags.join(" · ")} aria-label={flags.join(", ")}><Icon name="warn" size={14} /></button>}
                  {p.rule && <em className="mark" title={t("exception")}>●</em>}
                  {p.outdated && <em title={t("outdated", p.outdated)}>{t("newRevision", p.outdated)}</em>}
                  {p.tag.order && <span className="order-tag" title={p.tag.order}>{p.tag.order}</span>}
                </small>
              </span>
              <NumberField value={p.most ? null : p.quantity} placeholder={p.most ? "∞" : ""} integer max={10000} label={`${p.name}, ${t("quantity")}`} onChange={(q) => q !== null && void actions.part([p.id], { quantity: q })} />
            </li>
          );
        })}
      </ul>
    </section>
  );
}
