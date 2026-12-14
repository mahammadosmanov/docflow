import "./CellComparison.css";
import { Button } from "../components/ui";
import { keyed } from "../lib/keyed";
import {
  AdjustableDataRegion,
  ColumnResizeHandle,
} from "../components/AdjustableDataRegion";
import {
  TableProperties,
} from "lucide-react";
import {
  useId,
  useMemo,
  useState,
} from "react";
import {
  type Strings,
} from "../i18n";
import {
  type Plan,
} from "../types";
import {
  MAX_WORKBOOK_CELL_PREVIEWS,
  summarizeWorkbookCellChanges,
} from "./workbookCellChanges";

export function WorkbookChangePreview({ plan, s }: { plan: Plan; s: Strings }) {
  return <CellComparison key={plan.planId} plan={plan} s={s} />;
}

function changeKind(before: string, after: string) {
  if (before === after) return "same";
  if (!before) return "fill";
  return after ? "replace" : "clear";
}

function CellComparison({ plan, s }: { plan: Plan; s: Strings }) {
  const changes = useMemo(() => summarizeWorkbookCellChanges(plan), [plan]);
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState("");
  const term = query.trim().toLowerCase();
  const visible = changes.filter(({ workbook, sheet, cell, before, after, rfiCode }) => {
    if (kind && changeKind(before, after) !== kind) return false;
    return !term || [s.t(`plan.workbookChanges.kind.${workbook}`), `${sheet}!${cell}`, rfiCode, before, after]
      .some((value) => value.toLowerCase().includes(term));
  });
  const headerId = useId();
  const [widths, setWidths] = useState([170, 150, 220, 260, 260]);
  const columns = [
    "plan.workbookChanges.workbook",
    "plan.workbookChanges.sheetCell",
    "plan.workbookChanges.rfi",
    "plan.workbookChanges.before",
    "plan.workbookChanges.after",
  ];
  const labels = columns.map((key) => s.t(key));
  const tableWidth = widths.reduce((total, width) => total + width, 0);
  if (changes.length === 0) return null;
  return (
    <details className="workbook-change-preview">
      <summary>
        <span>
          <TableProperties aria-hidden="true" />
          <strong>{s.t("plan.workbookChanges.title")}</strong>
        </span>
        <small>
          {s.t("plan.workbookChanges.count", { count: changes.length })}
        </small>
      </summary>
      <p>{s.t("plan.workbookChanges.help")}</p>
      <div className="cell-comparison-filters">
        <label className="field">
          <span>{s.t("diff.search")}</span>
          <input type="search" value={query} onChange={(event) => setQuery(event.target.value)} />
        </label>
        <label className="field">
          <span>{s.t("diff.kind")}</span>
          <select value={kind} onChange={(event) => setKind(event.target.value)}>
            <option value="">{s.t("filter.all")}</option>
            <option value="fill">{s.t("diff.fill")}</option>
            <option value="replace">{s.t("diff.replace")}</option>
            <option value="clear">{s.t("diff.clear")}</option>
            <option value="same">{s.t("templates.editor.unchanged")}</option>
          </select>
        </label>
        <Button variant="secondary" disabled={!query && !kind} onClick={() => {
          setQuery("");
          setKind("");
        }}>{s.t("action.clear")}</Button>
        <small role="status">
          {visible.length === 0 ? s.t("diff.noMatches") : s.t("diff.shown", { count: visible.length, total: changes.length })}
        </small>
      </div>
      <AdjustableDataRegion
        s={s}
        className="workbook-change-table-wrap"
        label={s.t("plan.workbookChanges.title")}
      >
        <table
          style={{ tableLayout: "fixed", width: `${tableWidth}px`, minWidth: 0 }}
        >
          <colgroup>
            {widths.map((width, index) => (
              <col key={columns[index]} style={{ width }} />
            ))}
          </colgroup>
          <thead>
            <tr>
              {labels.map((label, index) => (
                <th
                  key={columns[index]}
                  className="adjustable-column-header"
                  scope="col"
                  aria-labelledby={`${headerId}-${index}`}
                  style={{ width: widths[index] }}
                  title={label}
                >
                  <span id={`${headerId}-${index}`}>{label}</span>
                  <ColumnResizeHandle
                    width={widths[index]}
                    label={label}
                    s={s}
                    onWidthChange={(width) =>
                      setWidths((current) =>
                        current.map((existing, columnIndex) =>
                          columnIndex === index ? width : existing,
                        ),
                      )
                    }
                  />
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {keyed(visible, (change) => [change.workbook, change.sheet, change.cell, change.rfiCode]).map(({ item: change, key }) => (
              <tr key={key}>
                <td>{s.t(`plan.workbookChanges.kind.${change.workbook}`)}</td>
                <td>
                  <code>
                    {change.sheet}!{change.cell}
                  </code>
                </td>
                <td>{change.rfiCode || "—"}</td>
                <td>{change.before || s.t("plan.workbookChanges.blank")}</td>
                <td>{change.after || s.t("plan.workbookChanges.blank")}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </AdjustableDataRegion>
      {changes.length === MAX_WORKBOOK_CELL_PREVIEWS && (
        <small className="workbook-change-limit">
          {s.t("plan.workbookChanges.limit", {
            count: MAX_WORKBOOK_CELL_PREVIEWS,
          })}
        </small>
      )}
    </details>
  );
}
