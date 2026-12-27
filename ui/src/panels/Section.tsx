import type { ReactNode } from "react";

export const Section = ({ title, children, side }: { title: string; children: ReactNode; side?: ReactNode }) => (
  <section className="block">
    <h3>{title}{side}</h3>
    {children}
  </section>
);
