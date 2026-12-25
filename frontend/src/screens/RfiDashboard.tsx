import { FolderOpen } from "lucide-react";
import { type KeyboardEvent, useRef, useState } from "react";
import { Button, Header } from "../components/ui";
import type { Strings } from "../i18n";
import type { RfiDashboardResult } from "../types";
import { disciplines, type RfiEvidenceState } from "./useRfiEvidence";
import "./RfiDashboard.css";

const stages = ["original", "signed", "mail", "supporting"] as const;
type Row = RfiDashboardResult["rows"][number];

const shortCode = (code: string) => code.split("-RFI-").pop() ?? code;
const disciplineOf = (row: Row) =>
  disciplines.find((discipline) => row.code.includes(`-RFI-${discipline}-`)) ?? "";
const countOf = (row: Row, stage: (typeof stages)[number]) =>
  row.files.filter((file) => file.stage === stage).length;

function EvidenceDetail({ row, s }: { row: Row; s: Strings }) {
  return (
    <section className="rfi-detail" aria-live="polite" aria-label={row.code}>
      <h2>{row.code}</h2>
      {row.conflict && <p><strong>{s.t("dashboard.conflict")}</strong></p>}
      <dl data-discipline={disciplineOf(row)}>
        {stages.map((stage) => {
          const count = countOf(row, stage);
          return (
            <div key={stage} className={count ? "seen" : ""}>
              <dt>{s.t(`dashboard.${stage}`)}</dt>
              <dd>{count || s.t("dashboard.unknown")}</dd>
            </div>
          );
        })}
      </dl>
      {row.files.length > 0 && (
        <>
          <h3>{s.t("dashboard.files", { count: row.files.length })}</h3>
          <ul>
            {row.files.map((file) => (
              <li key={file.path}>
                <bdi>{file.path}</bdi>
                <span>
                  {s.t(`dashboard.${file.stage}`)}
                  {!file.checked && <> · {s.t("dashboard.unchecked")}</>}
                  {file.duplicateGroup !== null && <> · {s.t("dashboard.duplicate", { group: file.duplicateGroup })}</>}
                </span>
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}

export function RfiDashboard({ evidence, s, onBack }: {
  evidence: RfiEvidenceState;
  s: Strings;
  onBack: () => void;
}) {
  const { snapshot, busy, failed } = evidence;
  const [query, setQuery] = useState("");
  const [incomplete, setIncomplete] = useState(false);
  const [selected, setSelected] = useState("");
  const tiles = useRef<HTMLDivElement>(null);

  async function scan() {
    setQuery("");
    setIncomplete(false);
    setSelected("");
    await evidence.scan();
  }

  const term = query.trim().toLowerCase();
  const matches = snapshot?.rows.filter((row) =>
    (!incomplete || row.incomplete) && (row.code.toLowerCase().includes(term) ||
      row.files.some((file) => file.path.toLowerCase().includes(term))),
  ) ?? [];
  const groups = [...disciplines, ""]
    .map((discipline) => ({ discipline, rows: matches.filter((row) => disciplineOf(row) === discipline) }))
    .filter((group) => group.rows.length > 0);
  const ordered = groups.flatMap((group) => group.rows);
  const current = ordered.find((row) => row.code === selected) ??
    ordered.find((row) => row.conflict) ?? ordered[0];

  const move = (event: KeyboardEvent) => {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key];
    if (!step || !current) return;
    const index = ordered.indexOf(current) + step;
    if (!ordered[index]) return;
    event.preventDefault();
    setSelected(ordered[index].code);
    tiles.current?.querySelectorAll<HTMLButtonElement>("button.evidence-tile")[index]?.focus();
  };

  return (
    <div className="screen">
      <Header onBack={onBack} backLabel={s.t("action.back")} />
      <main className="pane rfi-dashboard">
        <div className="page-heading compact-heading">
          <div>
            <h1>{s.t("dashboard.title")}</h1>
            <p>{s.t("dashboard.intro")}</p>
            <p>{s.t("dashboard.limits")}</p>
          </div>
          <Button icon={<FolderOpen />} disabled={busy} onClick={() => void scan()}>{s.t("dashboard.choose")}</Button>
        </div>
        {busy && <p role="status">{s.t("dashboard.loading")}</p>}
        {failed && <p role="alert">{s.t("dashboard.failed")}</p>}
        {snapshot && (
          <>
            <p className="muted"><bdi>{snapshot.folder}</bdi></p>
            {snapshot.partial && <p role="alert"><strong>{s.t("dashboard.partial")}</strong></p>}
            <div className="rfi-controls">
              <label>{s.t("dashboard.search")}
                <input type="search" value={query} maxLength={512} onChange={(event) => setQuery(event.target.value)} />
              </label>
              <label>
                <input type="checkbox" checked={incomplete} onChange={(event) => setIncomplete(event.target.checked)} />
                {s.t("dashboard.incomplete")}
              </label>
              <p role="status">{s.t("dashboard.summary", { shown: matches.length, total: snapshot.rows.length, visited: snapshot.visited })}</p>
            </div>
            {!current ? <p>{s.t("dashboard.empty")}</p> : (
              <div className="evidence-layout">
                <div ref={tiles}>
                  <p className="evidence-key">
                    <span className="evidence-tile" aria-hidden="true">{stages.map((stage) => <i key={stage} className="seen" />)}</span>
                    {s.t("dashboard.key")}
                  </p>
                  {groups.map((group) => (
                    <section className="evidence-lane" key={group.discipline} data-discipline={group.discipline}>
                      <h2>
                        {group.discipline || s.t("dashboard.otherDiscipline")}
                        <small>{group.rows.filter((row) => countOf(row, "signed")).length} / {group.rows.length} · {s.t("dashboard.signed")}</small>
                      </h2>
                      <div className="evidence-tiles">
                        {group.rows.map((row) => (
                          <button
                            type="button"
                            key={row.code}
                            className={`evidence-tile ${row.conflict ? "conflict" : ""}`}
                            title={shortCode(row.code)}
                            aria-label={[
                              row.code,
                              ...stages.filter((stage) => countOf(row, stage)).map((stage) => s.t(`dashboard.${stage}`)),
                              ...(row.conflict ? [s.t("dashboard.conflict")] : []),
                            ].join(", ")}
                            aria-pressed={row === current}
                            tabIndex={row === current ? 0 : -1}
                            onClick={() => setSelected(row.code)}
                            onKeyDown={move}
                          >
                            {stages.map((stage) => <i key={stage} className={countOf(row, stage) ? "seen" : ""} />)}
                          </button>
                        ))}
                      </div>
                    </section>
                  ))}
                </div>
                <EvidenceDetail row={current} s={s} />
              </div>
            )}
          </>
        )}
      </main>
    </div>
  );
}

export default RfiDashboard;
