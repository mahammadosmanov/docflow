import { useId, useMemo, useState } from "react";
import type { Strings } from "../i18n";
import type { Plan } from "../types";
import "./PlanIssues.css";
import { isPlanEditorReady, isRfiCodeCandidate, needsPlanReview } from "./editorRules";

const PAGE_SIZE = 25;
const kinds = ["warning", "conflict", "duplicate", "incomplete", "review"] as const;
type Kind = typeof kinds[number];
type Row = Record<string, unknown>;
type Props = { plan: Plan; editor: Row | null; rows?: Row[]; s: Strings };
type Issue = {
  id: string;
  kind: Kind;
  subject: string;
  message: string;
  index?: number;
  comparisonCode?: string;
  warningKey?: string;
};

// Classify only explicit diagnostics, never prose, path substrings or shared groups.
const conflicts = new Set([
  "warn.exists", "warn.rfi.fileGroup.exists", "warn.rfi.documents.outputExists",
  "warn.rfi.reviewExists", "warn.rfi.orientationReviewExists", "warn.rfi.warningReviewExists",
  "warn.rfi.archiveAmbiguous", "warn.rfi.groupScheduleMismatch", "warn.rfi.fastScan.rereadDiffers",
  "warn.rfi.followUp.reason.sourceConflict", "warn.rfi.followUp.reason.mappingAmbiguous",
  "warn.rfi.followUp.reason.targetOccupied", "warn.rfi.followUp.reason.placedElsewhere",
]);
function classify(key: string, fallback: Kind): Kind {
  if (conflicts.has(key)) return "conflict";
  if (["warn.duplicate", "warn.rfi.signedDuplicate", "warn.rfi.followUp.reason.targetDuplicate"].includes(key)) return "duplicate";
  return fallback;
}

function collectIssues({ plan, editor, rows, s }: Props): Issue[] {
  const issues: Issue[] = plan.warnings.map(({ key, subject }, index) => ({
    id: `warning-${index}`, kind: classify(key, "warning"), warningKey: key, subject, message: s.t(key),
  }));
  if (!editor || !rows) return issues;
  const signed = plan.opId === "rfi.stage_signed_first_pages";
  const scan = editor.kind === "rfiScan";
  // Exact IDs only. A repeated ID can represent a valid group outside the
  // scan editor, but it can never locate one row for a warning.
  const byId = new Map<string, number | null>();
  if (scan || issues.length) {
    rows.forEach((row, index) => {
      const id = scan || signed ? row.code : row.code ?? row.rfiNo;
      if (isRfiCodeCandidate(id)) byId.set(id, byId.has(id) ? null : index);
    });
  }
  for (const issue of issues) {
    if (signed) {
      const tokens = issue.subject.split(/[^\p{L}\p{N}-]+/u).filter((token) => token.includes("-RFI-"));
      const index = tokens.length === 1 ? byId.get(tokens[0]) : undefined;
      if (index == null) continue;
      const id = rows[index]._rowId;
      if (typeof id === "string" && id) issue.comparisonCode = tokens[0];
    } else {
      issue.index = byId.get(issue.subject) ?? undefined;
    }
  }
  rows.forEach((row, index) => {
    const subject = [row.code, row.rfiNo, row.sourceFile, row.fileName, row.target]
      .find((value): value is string => typeof value === "string" && value.length > 0) ?? "";
    if (needsPlanReview(row)) {
      const reason = typeof row.reasonKey === "string" ? row.reasonKey : "";
      issues.push({ id: `review-${index}`, kind: classify(reason, "review"), subject, index,
        message: s.t(reason || "issues.checkRow") });
    }
    if (scan && typeof row.code === "string" && byId.get(row.code) === null) {
      issues.push({ id: `duplicate-${index}`, kind: "duplicate", subject, index,
        message: s.t("issues.checkDuplicate") });
    }
    if (!isPlanEditorReady(editor, [row])) {
      const invalid = editor.kind === "rfiScan" && !isRfiCodeCandidate(row.code);
      issues.push({ id: `incomplete-${index}`, kind: "incomplete", subject, index,
        message: s.t(invalid ? "error.rfi.fastScan.codeInvalid" : "issues.required") });
    }
  });
  return issues;
}

// The table paginates independently. Only focus a mounted control that
// encodes the source index. Never click a checkbox or reset table filters.
function focusRow(button: HTMLButtonElement, index: number, s: Strings) {
  const table = button.closest(".plan-flow-scroll")?.querySelector(".editor-table tbody");
  if (!table) return false;
  const label = s.t("editor.selectRow", { row: index + 1 });
  const target = Array.from(table.querySelectorAll<HTMLInputElement>("input[name], .selection-column input"))
    .find((input) => input.name.endsWith(`-${index}`) || input.getAttribute("aria-label") === label);
  target?.focus();
  return target !== undefined && document.activeElement === target;
}

export function PlanIssues({ plan, editor, rows, s, canFocus, onCompare }: Props & {
  canFocus: boolean;
  onCompare: (code: string) => void;
}) {
  const [unavailable, setUnavailable] = useState<Issue | null>(null);
  const [filter, setFilter] = useState("all");
  const title = useId();
  const [query, setQuery] = useState("");
  const [requestedPage, setPage] = useState(0);
  const issues = useMemo(() => collectIssues({ plan, editor, rows, s }), [plan, editor, rows, s]);
  const warningKeys = useMemo(() => [...new Set(plan.warnings.map(({ key }) => key))], [plan.warnings]);
  const matches = useMemo(() => {
    const text = query.trim().toLocaleLowerCase(s.locale);
    return issues.filter(({ kind, subject, message, warningKey }) =>
      (filter === "all" || kind === filter || (warningKey && filter === `key:${warningKey}`)) &&
      (!text || `${subject} ${message}`.toLocaleLowerCase(s.locale).includes(text)));
  }, [issues, filter, query, s.locale]);
  if (!issues.length) return null;
  const pages = Math.ceil(matches.length / PAGE_SIZE);
  const page = Math.max(0, Math.min(requestedPage, pages - 1));
  const start = page * PAGE_SIZE;
  return (
    <section id="signed-warning-list" className="warning-review plan-issues" aria-labelledby={title}>
      <div className="warning-review-heading">
        <strong id={title}>{s.t("issues.title")}</strong>
        <div className="warning-review-filters">
          <select aria-label={s.t("issues.filter")} value={filter.startsWith("key:") ? "all" : filter}
            onChange={(event) => { setFilter(event.target.value); setPage(0); }}>
            <option value="all">{s.t("issues.all")}</option>
            {kinds.map((kind) => <option key={kind} value={kind}>{s.t(`issues.${kind}`)}</option>)}
          </select>
          {warningKeys.length > 1 && (
            <select aria-label={s.t("plan.warnings.type")} value={filter.startsWith("key:") ? filter.slice(4) : ""}
              onChange={(event) => { setFilter(event.target.value ? `key:${event.target.value}` : "all"); setPage(0); }}>
              <option value="">{s.t("plan.warnings.all")}</option>
              {warningKeys.map((key) => <option key={key} value={key}>{s.t(key)}</option>)}
            </select>
          )}
          <input type="search" aria-label={s.t("issues.search")} placeholder={s.t("issues.search")}
            value={query} onChange={(event) => { setQuery(event.target.value); setPage(0); }} />
        </div>
      </div>
      <small>{s.t("issues.scope")}</small>
      <div role="status">
        {s.t("issues.count", { filtered: matches.length, total: issues.length })}
        {pages > 1 && <span>{s.t("review.page.position", { page: page + 1, pages })}</span>}
      </div>
      {pages > 1 && (
        <nav className="review-pages" aria-label={s.t("issues.title")}>
          <button type="button" disabled={!page} onClick={() => setPage(page - 1)}>{s.t("review.page.previous")}</button>
          <button type="button" disabled={page + 1 === pages} onClick={() => setPage(page + 1)}>{s.t("review.page.next")}</button>
        </nav>
      )}
      <ul className="warning-review-list">
        {matches.slice(start, start + PAGE_SIZE).map((issue) => (
          <li key={issue.id}>
            <div>
              <strong>{s.t(`issues.${issue.kind}`)} {issue.index !== undefined && s.t("issues.row", { row: issue.index + 1 })}</strong>
              {issue.subject && <span>{issue.subject}</span>}
              <span>{issue.message}</span>
              {unavailable === issue && <span role="status">{s.t("issues.hidden")}</span>}
            </div>
            {canFocus && issue.comparisonCode && (
              <button type="button" onClick={() => issue.comparisonCode && onCompare(issue.comparisonCode)}>
                {s.t("plan.warnings.focus")}
              </button>
            )}
            {canFocus && issue.index !== undefined && (editor?.selectionEnabled === true || editor?.kind === "rfiScan") && (
              <button type="button" onClick={(event) => {
                if (issue.index !== undefined) {
                  setUnavailable(focusRow(event.currentTarget, issue.index, s) ? null : issue);
                }
              }}>{s.t("issues.jump", { row: issue.index + 1 })}</button>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}
