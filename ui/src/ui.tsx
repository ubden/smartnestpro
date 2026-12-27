import { type ReactNode, useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { len, num, parse, plain, t, unitName } from "./i18n";
import type { Shape } from "./types";

const PATHS = {
  plus: "M12 5v14M5 12h14", minus: "M5 12h14", x: "M6 6l12 12M18 6L6 18", undo: "M9 7L4 12l5 5M4 12h11a5 5 0 0 1 0 10h-3", redo: "M15 7l5 5-5 5M20 12H9a5 5 0 0 0 0 10h3",
  save: "M5 4h11l3 3v13H5zM8 4v5h7V4M8 20v-6h8v6", out: "M12 15V4M8 8l4-4 4 4M5 14v6h14v-6", fit: "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5", search: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l4 4",
  gear: "M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM19 12l2-1-1-3-2 .5-1.500-1.500.5-2-3-1-1 2h-2l-1-2-3 1 .5 2L6 7.500 4 7l-1 3 2 1v2l-2 1 1 3 2-.5L7.500 18l-.5 2 3 1 1-2h2l1 2 3-1-.5-2 1.500-1.500 2 .5 1-3-2-1z",
  print: "M7 9V3h10v6M7 17H4v-7h16v7h-3M7 14h10v7H7z", back: "M15 5l-7 7 7 7", next: "M9 5l7 7-7 7", check: "M5 12.500l4.500 4.500L19 7.500", warn: "M12 4L2.500 20h19zM12 10v5M12 17.500v.5", stop: "M7 7h10v10H7z", turn: "M4 12a8 8 0 0 1 14-5l2 2M20 4v5h-5M20 12a8 8 0 0 1-14 5l-2-2M4 20v-5h5", pin: "M9 4h6l-1 6 3 3v2H7v-2l3-3zM12 15v6", lock: "M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 0 1 7 0v3", box: "M4 4h4M12 4h3M19 4h1v3M20 11v3M20 18v2h-3M13 20h-3M6 20H4v-3M4 13v-3", ruler: "M3 15L15 3l6 6L9 21zM7 11l2 2M10 8l3 3M13 5l2 2", move: "M12 3v18M3 12h18M9 6l3-3 3 3M9 18l3 3 3-3M6 9l-3 3 3 3M18 9l3 3-3 3", trash: "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13", tag: "M4 4h8l8 8-8 8-8-8zM8 8v.1", list: "M8 6h12M8 12h12M8 18h12M4 6v.1M4 12v.1M4 18v.1", shape: "M4 4h9v9H4zM16 11a5 5 0 1 1-5 5", compare: "M4 20V10h4v10M10 20V4h4v16M16 20v-7h4v7", clock: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 8v4l3 2",
  mirror: "M12 3v18M9 7L4 17h5zM15 7l5 10h-5z", coin: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM9.500 9.500h5M9.500 12.500h5M12 9.500v7",
  path: "M5 19a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM7 17h8a4 4 0 0 0 0-8H9a3 3 0 0 1 0-6h10M16 1l3 2-3 2", play: "M8 5l11 7-11 7z", pause: "M8 5v14M16 5v14", copy: "M9 9h11v11H9zM5 15H4V4h11v1",
  folder: "M3 6h7l2 2h9v11H3z", file: "M6 3h8l4 4v14H6zM14 3v4h4",
} as const;
export type IconName = keyof typeof PATHS;

export const Icon = ({ name, size = 18 }: { name: IconName; size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
    <path d={PATHS[name]} />
  </svg>
);

/**
 * Sayı alanı: ondalık virgül/nokta, birim ve kesir kabul eder. Geçersiz değer kaydedilmez,
 * çıkınca eski değere döner. Oklar 1, Shift 10, Alt 0,1 artırır.
 */
export function NumberField(p: {
  value: number | null; onChange: (v: number | null) => void; length?: boolean; min?: number; max?: number; integer?: boolean; suffix?: string; label?: string; placeholder?: string; empty?: boolean; digits?: number;
}) {
  const shown = (v: number | null) => (v === null ? "" : p.length ? len(v, 4) : num(v, p.digits ?? 4));
  const [text, setText] = useState<string | null>(null);
  const read = (s: string): number | null | undefined => {
    if (!s.trim() && p.empty) return null;
    const v = parse(s, p.length ?? false);
    if (v === null || v < (p.min ?? 0) - 1e-9 || v > (p.max ?? 1e6) || (p.integer && !Number.isInteger(v))) return undefined;
    return v;
  };
  const bad = text !== null && read(text) === undefined;
  const unit = p.suffix ?? (p.length ? unitName() : "");
  const commit = () => {
    if (text !== null) {
      const v = read(text);
      if (v !== undefined && v !== p.value) p.onChange(v);
    }
    setText(null);
  };
  return (
    <span className={`number${bad ? " bad" : ""}`} title={bad ? t("badNumber") : undefined}>
      <input
        value={text ?? shown(p.value)}
        inputMode="decimal"
        aria-label={p.label}
        aria-invalid={bad}
        placeholder={p.placeholder}
        onChange={(e) => setText(e.target.value)}
        onFocus={(e) => e.target.select()}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit();
          if (e.key === "Escape") {
            e.stopPropagation();
            setText(null);
          }
          if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
          e.preventDefault();
          const now = text === null ? p.value : read(text);
          const unit = p.length && unitName() === "in" ? 25.4 : 1;
          const step = p.integer ? (e.shiftKey ? 10 : 1) : (e.shiftKey ? 10 : e.altKey ? 0.1 : 1) * unit;
          const v = Math.min(Math.max((now ?? 0) + (e.key === "ArrowUp" ? step : -step), p.min ?? 0), p.max ?? 1e6);
          setText(null);
          p.onChange(p.length ? plain(v) * unit : +v.toFixed(6));
        }}
      />
      {unit && <i>{unit}</i>}
    </span>
  );
}

export function TextField(p: { value: string; onChange: (v: string) => void; label?: string; placeholder?: string; className?: string; keep?: boolean; shown?: string }) {
  const [text, setText] = useState<string | null>(null);
  return (
    <input
      className={p.className ?? "text"}
      value={text ?? p.shown ?? p.value}
      title={p.className && p.value}
      onFocus={() => p.shown && setText(p.value)}
      aria-label={p.label}
      placeholder={p.placeholder}
      onChange={(e) => setText(e.target.value)}
      onBlur={() => {
        const v = text?.trim();
        if (v !== undefined && v !== p.value && (v || p.keep)) p.onChange(v);
        setText(null);
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter") e.currentTarget.blur();
        if (e.key === "Escape") setText(null);
      }}
    />
  );
}

export const Row = ({ label, children }: { label: string; children: ReactNode }) => (
  <div className="row">
    <span>{label}</span>
    {children}
  </div>
);

export const Switch = ({ on, onChange, label }: { on: boolean; onChange: (v: boolean) => void; label: string }) => <input type="checkbox" role="switch" checked={on} aria-label={label} onChange={(e) => onChange(e.target.checked)} />;

export const Check = ({ on, onChange, label, hint }: { on: boolean; onChange: (v: boolean) => void; label: string; hint?: string }) => (
  <label className="check">
    <input type="checkbox" checked={on} onChange={(e) => onChange(e.target.checked)} />
    <span>
      {label}
      {hint && <small>{hint}</small>}
    </span>
  </label>
);

export function Choice<T extends string>({ value, options, onChange, label }: { value: T | null; options: readonly (readonly [T, string])[]; onChange: (v: T) => void; label: string }) {
  const name = useId();
  return (
    <div className="choice" role="radiogroup" aria-label={label}>
      {options.map(([v, text]) => (
        <label key={v} className={v === value ? "on" : ""}>
          <input type="radio" name={name} checked={v === value} onChange={() => onChange(v)} />
          {text}
        </label>
      ))}
    </div>
  );
}

export function Modal({ children, close, className = "", label }: { children: ReactNode; close?: () => void; className?: string; label: string }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    ref.current?.showModal();
    // React'in autoFocus'u kapalı pencerede işlemez; varsayılan düğmeyi burada seç.
    ref.current?.querySelector<HTMLElement>("[data-focus]")?.focus();
  }, []);
  // Pencere, onu açan formun veya etiketin içinde kalmasın diye gövdeye çizilir.
  return createPortal(
    <dialog
      ref={ref}
      className={className}
      aria-label={label}
      onCancel={(e) => {
        e.preventDefault();
        close?.();
      }}
      onPointerDown={(e) => e.target === ref.current && close?.()}
    >
      <div>{children}</div>
    </dialog>,
    document.body,
  );
}

const path = (r: number[], h: number) => {
  let d = "";
  for (let i = 0; i < r.length; i += 2) d += `${i ? "L" : "M"}${r[i]!.toFixed(2)} ${(h - r[i + 1]!).toFixed(2)}`;
  return d + "Z";
};

export function Thumb({ shape }: { shape?: Shape }) {
  if (!shape) return <span className="thumb" />;
  const [w, h] = shape.size, m = Math.max(w, h);
  return (
    <svg className="thumb" viewBox={`${(w - m) / 2 - m * 0.04} ${(h - m) / 2 - m * 0.04} ${m * 1.08} ${m * 1.08}`} aria-hidden>
      <path d={[shape.far.outer, ...shape.far.holes].map((r) => path(r, h)).join("")} fillRule="evenodd" vectorEffect="non-scaling-stroke" />
    </svg>
  );
}
