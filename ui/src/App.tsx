import { type RefObject, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Canvas } from "./canvas/Canvas";
import { command, onKey, tip } from "./commands";
import { DemoBar, Logo, Powered, UpdateAsk } from "./dialogs/About";
import { CompareMachines } from "./dialogs/Compare";
import { CostDialog } from "./dialogs/Cost";
import { DrawingDialog } from "./dialogs/Drawing";
import { ExportDialog } from "./dialogs/Export";
import { Palette } from "./dialogs/Palette";
import { SamplesDialog } from "./dialogs/Samples";
import { SendMachineDialog, SendPartnerDialog } from "./dialogs/Send";
import { SettingsDialog } from "./dialogs/Settings";
import { CutDialog, OrderDialog, ReleaseDialog, RemnantDialog, ScenarioDialog, VersionsDialog } from "./dialogs/Shop";
import { ShapesDialog } from "./dialogs/Shapes";
import { TableDialog } from "./dialogs/Table";
import { Wizard } from "./dialogs/Wizard";
import { desktop, web } from "./api";
import { hasPath } from "./cam";
import { type Text, t } from "./i18n";
import { pending, useErp } from "./erp";
import { useFloor } from "./floor";
import { ErpPage } from "./pages/Erp";
import { FloorPage } from "./pages/Floor";
import { LibraryDialog, LibraryPage } from "./pages/Library";
import { useLinks } from "./links";
import { MachinesPage } from "./pages/Machines";
import { OrdersPage } from "./pages/Orders";
import { StockDialog, StockPage } from "./pages/Stock";
import { Inspector } from "./panels/Inspector";
import { PartsPanel } from "./panels/Parts";
import { Review } from "./panels/Review";
import { Route } from "./panels/Route";
import { Strip } from "./panels/Strip";
import { go } from "./shop";
import { act, actions, firstSample, set, useApp } from "./store";
import { Choice, Icon, type IconName, Modal, TextField, useSlot } from "./ui";

function Tool({ id, icon, on }: { id: Text; icon: IconName; on?: boolean }) {
  const c = command(id);
  return <button className={`quiet${on ? " on" : ""}`} aria-pressed={on} title={tip(id)} aria-label={t(id)} disabled={c.on?.() === false} onClick={c.run}><Icon name={icon} /></button>;
}

/**
 * Üst çubuk sığana kadar basamak basamak sıkışır (`duzen.css`, `data-tight`). Genişliği dil, rozetler,
 * proje adı ve "Yeni sürüm" düğmesi de değiştirir; bu yüzden pencereye bakılmaz, çubuk ölçülür.
 * Yalnız telefonda düzen sabittir: hep son basamak.
 */
function useFit(bar: RefObject<HTMLElement | null>) {
  const fit = () => {
    const h = bar.current;
    if (!h) return;
    const phone = matchMedia("(max-width: 620px)").matches;
    let steps = "";
    h.dataset.tight = steps;
    for (let n = 1; n <= 7 && (phone || h.scrollWidth > h.clientWidth); n++) h.dataset.tight = steps += ` ${n}`;
  };
  useLayoutEffect(fit);
  useEffect(() => {
    const o = new ResizeObserver(fit);
    o.observe(bar.current!);
    void document.fonts.ready.then(fit);
    return () => o.disconnect();
  }, []);
}

function Top() {
  const { view, tab, review, page, update } = useApp();
  const { waiting, failed } = useLinks();
  const { asks } = useFloor(), news = pending(useErp());
  const v = view!, job = page === "job";
  // Dar ekranda menü yana kayar; açık sayfanın adı görünür kalsın.
  const bar = useRef<HTMLElement>(null), pages = useRef<HTMLElement>(null);
  useFit(bar);
  useEffect(() => {
    const n = pages.current, on = n?.querySelector(".on")?.getBoundingClientRect(), own = n?.getBoundingClientRect();
    if (n && on && own) n.scrollLeft += on.left + on.width / 2 - own.left - own.width / 2;
  }, [page]);
  return (
    <header className="top" ref={bar}>
      <Logo size={26} />
      <nav className="pages" ref={pages} aria-label={t("pages")}>
        {([["job", "pageJob"], ["orders", "pageOrders"], ["stock", "pageStock"], ["library", "pageLibrary"], ["machines", "pageMachines"], ["floor", "pageFloor"], ["erp", "pageErp"]] as const).filter(([p]) => !web || (p !== "machines" && p !== "floor" && p !== "erp")).map(([p, id]) => (
          <button key={p} className={page === p ? "on" : ""} aria-current={page === p ? "page" : undefined} title={tip(id)} onClick={() => go(p)}>{t(id)}{p === "machines" && waiting + failed > 0 && <span className={`badge${failed ? " bad" : ""}`} title={t("badge", waiting + failed)}>{waiting + failed}</span>}{p === "floor" && asks > 0 && <span className="badge" title={t("floorWarn", asks)}>{asks}</span>}{p === "erp" && news > 0 && <span className="badge bad" title={t("erpWarn", news)}>{news}</span>}</button>
        ))}
      </nav>
      {!job && <div className="grow" />}
      {job && <><TextField className="plain title" value={v.name} placeholder={t("untitled")} label={t("project")} onChange={(name) => void act("project.set", { name })} />
      {v.dirty && !!v.files.length && <span className="dot" title={t("unsavedTitle")} />}
      <nav className="file-tools">
        <Tool id="open" icon="folder" /><Tool id="save" icon="save" /><Tool id="undo" icon="undo" /><Tool id="redo" icon="redo" />
      </nav>
      <div className="grow">
        {(v.result || !!v.released.length) && !review.length && <Choice value={tab} label={t("layout")} options={[["parts", t("parts")], ["layout", v.stale ? `${t("layout")} (${t("staleShort")})` : t("layout")]]} onChange={(tab) => set({ tab })} />}
      </div></>}
      {update?.state === "new" && <button className="new-version" onClick={() => set({ dialog: { settings: "about" } })}>{t("updateChip", update.release.version)}</button>}
      <button className="quiet wide" onClick={() => set({ dialog: "palette" })}><Icon name="search" />{t("commands")}<kbd>Ctrl K</kbd></button>
      <Tool id="settings" icon="gear" />
      {job && <button disabled={!v.parts.length} onClick={() => set({ dialog: "export" })} title={tip("export")} aria-label={t("export")}><Icon name="out" /><span className="word">{t("export")}</span></button>}
    </header>
  );
}

/** Süren iş ve bildirim. Ekranda düğme olmayan bir yerde, pencere açıksa onun başlığının altında durur. */
function Toasts() {
  const { busy, notice } = useApp();
  const slot = useSlot();
  if (!busy && !notice) return null;
  const box = (
    <div className="toasts">
      {busy && <div className="busy" role="status"><span />{busy}</div>}
      {notice && (
        <div className={`notice${notice.good ? " good" : ""}`} role="alert">
          <Icon name={notice.good ? "check" : "warn"} />
          <p>{notice.message}{notice.detail && notice.detail !== notice.message && <small>{notice.detail}</small>}</p>
          <button className="quiet" onClick={() => set({ notice: null })} title={t("close")} aria-label={t("close")}><Icon name="x" size={15} /></button>
        </div>
      )}
    </div>
  );
  return slot ? createPortal(box, slot) : box;
}

function Empty() {
  const { boot } = useApp();
  return (
    <div className="empty">
      <svg viewBox="0 0 320 170" aria-hidden>
        <rect x="1" y="1" width="318" height="168" rx="2" />
        <path d="M14 14h92v26H48v58H14zM116 98h-58V50h22v26h36zM128 14h70v40a35 35 0 0 1-70 0zM208 14h98v24l-60 60h-38zM306 52v46h-46zM14 110h86a22 22 0 0 1 0 44H14zM136 132a22 22 0 1 0 44 0 22 22 0 0 0-44 0M196 112h110v42H196z" />
      </svg>
      <h1>{t("dropTitle")}</h1>
      <p>{t("dropText")}</p>
      <div>
        <button className="main" onClick={() => void actions.choose()}><Icon name="plus" />{t("choose")}</button>
        <button onClick={() => actions.sample(firstSample(boot!.settings.sector))}>{t("trySample")}</button>
      </div>
      <p>{(["shapes", "table", "fromLibrary", "samples"] as const).map((id) => <button className="link" key={id} onClick={command(id).run}>{t(id)}</button>)}</p>
      {!web && !!boot!.recent.length && (
        <nav aria-label={t("recent")}>
          <h2>{t("recent")}</h2>
          {boot!.recent.slice(0, 5).map((r) => <button className="link" key={r.path} title={r.path} onClick={() => actions.openPath(r.path)}>{r.name || r.path}</button>)}
        </nav>
      )}
      <Powered />
    </div>
  );
}

/** Tarayıcıda dosya bırakma; masaüstünde pencere olayı kullanılır. */
function useDrop() {
  const [over, setOver] = useState(false);
  useEffect(() => {
    if (desktop) return;
    const on = (e: DragEvent) => {
      e.preventDefault();
      setOver(e.type === "dragover");
      if (e.type === "drop") void actions.dropFiles([...(e.dataTransfer?.files ?? [])]);
    };
    const names = ["dragover", "dragleave", "drop"] as const;
    names.forEach((n) => window.addEventListener(n, on));
    return () => names.forEach((n) => window.removeEventListener(n, on));
  }, []);
  return over;
}

export function App() {
  const s = useApp();
  const over = useDrop();
  useEffect(() => {
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  if (!s.boot || !s.view) return s.notice ? <p className="center">{s.notice.message}</p> : web ? <p className="center">{{ tr: "SmartNestPro yükleniyor…", de: "SmartNestPro wird geladen…" }[navigator.language.slice(0, 2)] ?? "Loading SmartNestPro…"}</p> : null;
  if (!s.boot.settings.ready) return <><Wizard /><Toasts /></>;
  const job = s.page === "job", some = job && (s.view.files.length > 0 || s.view.released.length > 0);
  return (<>
    {web && <DemoBar />}
    <div className={`app${some ? "" : " bare"}`}>
      <Top />
      {some && <PartsPanel />}
      <main>
        {s.page === "orders" ? <OrdersPage /> : s.page === "stock" ? <StockPage /> : s.page === "library" ? <LibraryPage /> : s.page === "machines" ? <MachinesPage /> : s.page === "floor" ? <FloorPage /> : s.page === "erp" ? <ErpPage /> : !some ? <Empty /> : s.review.length ? <Review /> : <Canvas />}
        {some && !s.review.length && (
          <div className="tools-bar" role="toolbar" aria-label={t("tools")}>
            <Tool id="toolMove" icon="move" on={s.tool === "move"} /><Tool id="toolBox" icon="box" on={s.tool === "box"} /><Tool id="toolMeasure" icon="ruler" on={s.tool === "measure"} />
            {hasPath() && (!!s.view.result || !!s.view.released.length) && <Tool id="camPath" icon="path" on={s.route && s.tab === "layout"} />}
          </div>
        )}
        {some && !s.review.length && <div className="zoom"><Tool id="zoomIn" icon="plus" /><Tool id="zoomOut" icon="minus" /><Tool id="fit" icon="fit" /></div>}
        {some && !s.review.length && s.route && s.tab === "layout" && <Route />}
      </main>
      <Toasts />
      {some && <Inspector />}
      {some && !s.review.length && <Strip />}
      {desktop && !s.byStore && s.boot.settings.updates === null && <UpdateAsk />}
      {(over || s.dropping) && <div className="dropping">{t("dropNow")}</div>}
      {s.dialog === "palette" && <Palette />}
      {s.dialog === "export" && <ExportDialog />}
      {s.dialog === "labels" && <ExportDialog start="labels" />}
      {s.dialog === "nc" && <ExportDialog start="nc" />}
      {s.dialog === "send" && !web && <SendMachineDialog />}
      {typeof s.dialog === "object" && s.dialog && "send" in s.dialog && <SendMachineDialog programs={s.dialog.send} />}
      {s.dialog === "machines" && !web && <CompareMachines />}
      {s.dialog === "partner" && <SendPartnerDialog />}
      {s.dialog === "drawing" && !!s.view.parts.length && <DrawingDialog />}
      {s.dialog === "settings" && <SettingsDialog />}
      {typeof s.dialog === "object" && s.dialog && "settings" in s.dialog && <SettingsDialog start={s.dialog.settings} back={s.dialog.back} />}
      {s.dialog === "samples" && <SamplesDialog />}
      {(s.dialog === "cost" || s.dialog === "quote") && <CostDialog key={s.dialog} start={s.dialog} />}
      {s.dialog === "quote-pdf" && <ExportDialog start="quote" />}
      {s.dialog === "shapes" && <ShapesDialog />}
      {s.dialog === "table" && <TableDialog />}
      {s.dialog === "stock" && <StockDialog />}
      {s.dialog === "library" && <LibraryDialog />}
      {s.dialog === "order" && <OrderDialog />}
      {s.dialog === "release" && !!s.view.result && <ReleaseDialog />}
      {s.dialog === "scenarios" && <ScenarioDialog />}
      {s.dialog === "versions" && <VersionsDialog />}
      {s.dialog === "recover" && (
        <Modal className="ask" title={t("recoverTitle")}>
          <p>{t("recoverText")}</p>
          <footer>
            <button onClick={() => void actions.discard()}>{t("discard")}</button>
            <button className="main" data-focus onClick={() => void actions.recover()}>{t("recover")}</button>
          </footer>
        </Modal>
      )}
      {typeof s.dialog === "object" && s.dialog && "cut" in s.dialog && <CutDialog id={s.dialog.cut} />}
      {typeof s.dialog === "object" && s.dialog && "remnants" in s.dialog && <RemnantDialog ids={s.dialog.remnants} />}
      {typeof s.dialog === "object" && s.dialog && "ask" in s.dialog && (
        <Modal className="ask" close={() => set({ dialog: null })} title={s.dialog.ask}>
          <p>{s.dialog.text}</p>
          <footer>{[...s.dialog.actions].reverse().map((a) => <button key={a.label} className={a.main ? "main" : ""} data-focus={a.main || undefined} onClick={a.run}>{a.label}</button>)}</footer>
        </Modal>
      )}
    </div>
  </>);
}
