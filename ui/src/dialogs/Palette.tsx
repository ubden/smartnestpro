import { useMemo, useState } from "react";
import { COMMANDS, shortcut } from "../commands";
import { t } from "../i18n";
import { set } from "../store";
import { Close, Icon, Modal } from "../ui";

const fold = (s: string) => s.toLocaleLowerCase("tr").normalize("NFD").replace(/\p{M}/gu, "").replaceAll("ı", "i");

export function Palette() {
  const [query, setQuery] = useState("");
  const [at, setAt] = useState(0);
  const close = () => set({ dialog: null });
  const list = useMemo(() => {
    const words = fold(query).split(/\s+/).filter(Boolean);
    return COMMANDS.filter((c) => words.every((w) => fold(t(c.id)).includes(w))).sort((a, b) => +(a.on?.() === false) - +(b.on?.() === false));
  }, [query]);
  const run = (i: number) => {
    const c = list[i];
    if (!c || c.on?.() === false) return;
    close();
    c.run();
  };
  return (
    <Modal close={close} className="palette" label={t("commands")}>
      <div className="find">
        <Icon name="search" />
        <input
          data-focus value={query} placeholder={t("search")} aria-label={t("search")}
          onChange={(e) => (setQuery(e.target.value), setAt(0))}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              // Aynı tuş, açılan pencerenin formunu göndermesin.
              e.preventDefault();
              return run(at);
            }
            const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
            if (!step) return;
            e.preventDefault();
            setAt((at + step + list.length) % (list.length || 1));
          }}
        />
        <Close close={close} />
      </div>
      <ul role="listbox">
        {list.map((c, i) => (
          <li key={c.id} role="option" aria-selected={i === at} aria-disabled={c.on?.() === false} onPointerMove={() => setAt(i)} onClick={() => run(i)} ref={i === at ? (e) => e?.scrollIntoView({ block: "nearest" }) : undefined}>
            {t(c.id)}
            {c.keys && <kbd>{shortcut(c.keys)}</kbd>}
          </li>
        ))}
        {!list.length && <li className="note">{t("noCommand")}</li>}
      </ul>
    </Modal>
  );
}
