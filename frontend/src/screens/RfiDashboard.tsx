import { FolderOpen } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button, Header } from "../components/ui";
import type { Strings } from "../i18n";
import type { Bridge } from "../lib/bridge";
import { chooseFolder } from "../lib/platform";
import type { RfiDashboardResult } from "../types";
import "./RfiDashboard.css";

const stages = ["original", "signed", "mail", "supporting"] as const;
const pageSize = 30;

function EvidenceRow({ row, s }: { row: RfiDashboardResult["rows"][number]; s: Strings }) {
  return (
    <article className="rfi-evidence">
      <div className="rfi-controls">
        <h2>{row.code}</h2>
        {row.conflict && <strong className="safe-badge">{s.t("dashboard.conflict")}</strong>}
      </div>
      <dl>
        {stages.map((stage) => {
          const count = row.files.filter((file) => file.stage === stage).length;
          return (
            <div key={stage}>
              <dt>{s.t(`dashboard.${stage}`)}</dt>
              <dd>{count || s.t("dashboard.unknown")}</dd>
            </div>
          );
        })}
      </dl>
      {row.files.length > 0 && (
        <details>
          <summary>{s.t("dashboard.files", { count: row.files.length })}</summary>
          <ul>
            {row.files.map((file) => (
              <li key={file.path}>
                <bdi>{file.path}</bdi> · {s.t(`dashboard.${file.stage}`)}
                {!file.checked && <> · {s.t("dashboard.unchecked")}</>}
                {file.duplicateGroup !== null && <strong> · {s.t("dashboard.duplicate", { group: file.duplicateGroup })}</strong>}
              </li>
            ))}
          </ul>
        </details>
      )}
    </article>
  );
}

export function RfiDashboard({ bridge, s, onBack }: {
  bridge: Bridge;
  s: Strings;
  onBack: () => void;
}) {
  const [snapshot, setSnapshot] = useState<(RfiDashboardResult & { folder: string }) | null>(null);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const [query, setQuery] = useState("");
  const [incomplete, setIncomplete] = useState(false);
  const [limit, setLimit] = useState(pageSize);
  const requestId = useRef(0);

  useEffect(() => () => {
    requestId.current += 1;
  }, []);

  async function scan() {
    const currentRequest = ++requestId.current;
    setBusy(true);
    setFailed(false);
    setSnapshot(null);
    try {
      const selection = await chooseFolder(bridge, "rfi.dashboard", "root");
      if (!selection || currentRequest !== requestId.current) return;
      const result = await bridge.call("rfi/dashboard", { selectionId: selection.selectionId });
      if (currentRequest !== requestId.current) return;
      setQuery("");
      setIncomplete(false);
      setLimit(pageSize);
      setSnapshot({ ...result, folder: selection.displayPath });
    } catch {
      if (currentRequest === requestId.current) setFailed(true);
    } finally {
      if (currentRequest === requestId.current) setBusy(false);
    }
  }

  const term = query.trim().toLowerCase();
  const matches = snapshot?.rows.filter((row) =>
    (!incomplete || row.incomplete) && (row.code.toLowerCase().includes(term) ||
      row.files.some((file) => file.path.toLowerCase().includes(term))),
  ) ?? [];
  const visible = matches.slice(0, limit);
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
            <p><bdi>{snapshot.folder}</bdi></p>
            {snapshot.partial && <p role="alert"><strong>{s.t("dashboard.partial")}</strong></p>}
            <div className="rfi-controls">
              <label>{s.t("dashboard.search")}
                <input type="search" value={query} maxLength={512} onChange={(event) => {
                  setQuery(event.target.value);
                  setLimit(pageSize);
                }} />
              </label>
              <label>
                <input type="checkbox" checked={incomplete} onChange={(event) => {
                  setIncomplete(event.target.checked);
                  setLimit(pageSize);
                }} />
                {s.t("dashboard.incomplete")}
              </label>
            </div>
            <p role="status">{s.t("dashboard.summary", { shown: visible.length, total: snapshot.rows.length, visited: snapshot.visited })}</p>
            {visible.length === 0 && <p>{s.t("dashboard.empty")}</p>}
            {visible.map((row) => <EvidenceRow key={row.code} row={row} s={s} />)}
            {matches.length > limit && <Button variant="secondary" onClick={() => setLimit(limit + pageSize)}>{s.t("dashboard.more")}</Button>}
          </>
        )}
      </main>
    </div>
  );
}

export default RfiDashboard;
