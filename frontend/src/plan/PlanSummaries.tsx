import { keyed } from "../lib/keyed";
import {
  Database,
  Eye,
  Shield,
} from "lucide-react";
import {
  type Strings,
} from "../i18n";
import {
  type Plan,
} from "../types";
import {
  StepRow,
} from "../screens/ResultView";
import {
  summarizePlanImpact,
} from "./planImpact";

export * from "./workbookCellChanges";
export * from "./planImpact";

export function PlanImpactSummary({ plan, s }: { plan: Plan; s: Strings }) {
  const impact = summarizePlanImpact(plan);
  const entries = (
    [
      ["plan.impact.outputs", impact.outputs],
      ["plan.impact.updates", impact.updates],
      ["plan.impact.moves", impact.moves],
      ["plan.impact.printJobs", impact.printJobs],
      ["plan.impact.drafts", impact.drafts],
      ["plan.impact.cleanup", impact.cleanup],
      ["plan.impact.warnings", impact.warnings],
    ] satisfies [string, number][]
  ).filter(([, count]) => count > 0);
  return (
    <section className="plan-impact" aria-labelledby="plan-impact-title">
      <div className="plan-impact-heading">
        <Shield aria-hidden="true" />
        <div>
          <strong id="plan-impact-title">{s.t("plan.impact.title")}</strong>
          <span>{s.t("plan.impact.previewOnly")}</span>
        </div>
      </div>
      {entries.length > 0 && (
        <dl className="plan-impact-counts">
          {entries.map(([key, count]) => (
            <div key={key}>
              <dt>{s.t(key)}</dt>
              <dd>{count}</dd>
            </div>
          ))}
        </dl>
      )}
    </section>
  );
}

export function ScanIndexSummary({ plan, s }: { plan: Plan; s: Strings }) {
  const raw = plan.meta?.scanIndex;
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const data = raw as Record<string, unknown>;
  const count = (key: string) =>
    typeof data[key] === "number" && Number.isFinite(data[key])
      ? Math.max(0, Math.trunc(data[key] as number))
      : 0;
  const entries: [string, number][] = [
    ["scanIndex.discovered", count("discovered")],
    ["scanIndex.reused", count("reused")],
    ["scanIndex.analyzed", count("analyzed")],
    ["scanIndex.failed", count("failed")],
    ["scanIndex.interrupted", count("priorInterruptedRuns")],
  ];
  const visibleEntries = entries.filter(
    ([key, value]) => key !== "scanIndex.interrupted" || value > 0,
  );
  return (
    <section
      className="plan-impact scan-index-summary"
      aria-labelledby="scan-index-title"
    >
      <div className="plan-impact-heading">
        <Database aria-hidden="true" />
        <div>
          <strong id="scan-index-title">{s.t("scanIndex.title")}</strong>
          <span>
            {data.forceRescan === true
              ? s.t("scanIndex.forceApplied")
              : s.t("scanIndex.help")}
          </span>
        </div>
      </div>
      <dl className="plan-impact-counts">
        {visibleEntries.map(([key, value]) => (
          <div key={key}>
            <dt>{s.t(key)}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

export function BatchPerformanceSummary({ plan, s }: { plan: Plan; s: Strings }) {
  if (plan.opId !== "rfi.process_scans_fast_covers") return null;
  const raw = plan.meta?.batchReport;
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const data = raw as Record<string, unknown>;
  const entries: [string, string | number][] = [];
  if (typeof data.elapsedMs === "number" && Number.isFinite(data.elapsedMs)) {
    const seconds = Math.max(0, data.elapsedMs) / 1000;
    entries.push(["batchReport.elapsed", `${seconds.toFixed(1)} s`]);
  }
  const cache = plan.meta?.ocrCache;
  if (cache && typeof cache === "object" && !Array.isArray(cache)) {
    for (const [key, label] of [["reused", "batchReport.cacheReuse"], ["analyzed", "batchReport.freshWork"]] as const) {
      const value = (cache as Record<string, unknown>)[key];
      if (typeof value === "number" && Number.isSafeInteger(value) && value >= 0) entries.push([label, value]);
    }
  }
  const phase = data.slowestPhase;
  if (phase === "scan_ocr" || phase === "scan_planning" || phase === "scan_discovery") {
    entries.push(["batchReport.slowestPhase", s.t(phase === "scan_discovery" ? "batchReport.prepare" : `progress.phase.${phase}`)]);
  }
  const scanIndex = plan.meta?.scanIndex;
  if ((!scanIndex || typeof scanIndex !== "object" || Array.isArray(scanIndex)) &&
      typeof data.failed === "number" && Number.isFinite(data.failed)) {
    entries.push(["batchReport.failed", Math.max(0, Math.trunc(data.failed))]);
  }
  if (entries.length === 0) return null;
  return (
    <section className="plan-impact scan-index-summary" aria-labelledby="batch-report-title">
      <div className="plan-impact-heading">
        <Database aria-hidden="true" />
        <div><strong id="batch-report-title">{s.t("batchReport.title")}</strong></div>
      </div>
      <dl className="plan-impact-counts">
        {entries.map(([key, value]) => <div key={key}><dt>{s.t(key)}</dt><dd>{value}</dd></div>)}
      </dl>
    </section>
  );
}

export function PlanExactEffects({ plan, s }: { plan: Plan; s: Strings }) {
  const effects = plan.steps.filter((step) => step.kind !== "mkdir");
  if (effects.length === 0) return null;
  return (
    <details className="plan-exact-effects">
      <summary>
        <Eye aria-hidden="true" />
        <span>{s.t("plan.exact.title", { count: effects.length })}</span>
        <small>{s.t("plan.exact.help")}</small>
      </summary>
      <div className="plan-exact-list">
        {keyed(effects, (step) => [step.kind, step.src, step.dst, step.noteKey]).map(({ item: step, key }) => (
          <StepRow key={key} step={step} s={s} fullPath />
        ))}
      </div>
    </details>
  );
}
