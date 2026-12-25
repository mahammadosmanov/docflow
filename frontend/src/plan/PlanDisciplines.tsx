import { useState } from "react";
import { DisciplineLegend } from "../components/DisciplineLegend";
import { PixelBar } from "../components/PixelCanvas";
import type { Strings } from "../i18n";
import { disciplines } from "../screens/useRfiEvidence";
import type { Plan } from "../types";

const code = /(?:^|[^A-Za-z0-9])(CIV|MEC|ELE|PRC)-\d{1,4}(?!\d)/;

function disciplineOf(values: unknown[]) {
  for (const value of values) {
    const match = typeof value === "string" ? code.exec(value) : null;
    if (match) return match[1];
  }
  return null;
}

/** Counts included editor rows, or planned effects when the plan has no editor. */
export function planDisciplines(plan: Plan, rows?: Record<string, unknown>[]) {
  const found = rows?.length
    ? rows
        .filter((row) => row.enabled !== false)
        .map((row) => disciplineOf([row.rfiCode, row.rfiNo, row.canonicalRfi, row.code, ...Object.values(row)]))
    : plan.steps
        .filter((step) => step.kind !== "mkdir")
        .map((step) => disciplineOf([step.dst, step.src]));
  const counts = disciplines
    .map((discipline) => ({ discipline: discipline as string, count: found.filter((item) => item === discipline).length }))
    .filter(({ count }) => count > 0);
  return { counts, unnamed: found.filter((item) => item === null).length };
}

export function PlanDisciplines({ plan, rows, s }: {
  plan: Plan;
  rows?: Record<string, unknown>[];
  s: Strings;
}) {
  const [active, setActive] = useState(-1);
  const { counts, unnamed } = planDisciplines(plan, rows);
  if (counts.length === 0) return null;
  const items = [
    ...counts.map(({ discipline, count }) => ({ discipline, label: discipline, count, fill: 0.8 })),
    ...(unnamed ? [{ discipline: "muted", label: s.t("plan.disciplines.unnamed"), count: unnamed, fill: 0.1 }] : []),
  ];
  return (
    <section className="plan-disciplines" aria-label={s.t("home.status.bar")}>
      <PixelBar
        label={s.t("home.status.bar")}
        active={active}
        onActive={setActive}
        segments={items.map((item) => ({ color: item.discipline.toLowerCase(), size: item.count, fill: item.fill }))}
      />
      <DisciplineLegend items={items.map((item) => ({ ...item, value: String(item.count) }))} />
    </section>
  );
}
