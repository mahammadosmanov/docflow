import {
  Check,
  FolderOpen,
  History,
  RefreshCw,
  Undo2,
} from "lucide-react";
import {
  useCallback,
  useEffect,
  useState,
} from "react";
import {
  Button,
  Header,
  IconButton,
} from "../components/ui";
import {
  EmptyState,
  Notice,
} from "../components/feedback";
import {
  BusyState,
} from "../components/BusyState";
import {
  Modal,
} from "../components/Modal";
import {
  type Strings,
} from "../i18n";
import {
  type Bridge,
} from "../lib/bridge";
import {
  chooseFolder,
} from "../lib/platform";
import {
  type HistoryPayload,
  type HistoryRow,
  type OperationDef,
  type PathSelection,
} from "../types";
import {
  formatDate,
  humanError,
} from "../helpers";

function historyTitle(opId: string, operations: OperationDef[], s: Strings): string {
  if (opId === "rfi.review") return s.t("review.title");
  const key = operations.find((operation) => operation.id === opId)?.titleKey
    ?? `op.${opId}.title`;
  const title = s.t(key);
  return title === key ? s.t("history.unknownOperation") : title;
}

function groupByDay(rows: HistoryRow[], locale: string) {
  const format = new Intl.DateTimeFormat(locale, { day: "numeric", month: "long", year: "numeric" });
  const groups: { day: string; rows: HistoryRow[] }[] = [];
  for (const row of rows) {
    const date = new Date(row.when);
    const day = Number.isNaN(date.getTime()) ? row.when : format.format(date);
    const last = groups.at(-1);
    if (last?.day === day) last.rows.push(row);
    else groups.push({ day, rows: [row] });
  }
  return groups;
}

export function HistoryScreen({
  bridge,
  s,
  operations,
  onBack,
}: {
  bridge: Bridge;
  s: Strings;
  operations: OperationDef[];
  onBack: () => void;
}) {
  const [payload, setPayload] = useState<HistoryPayload | null>(null);
  const [undoRow, setUndoRow] = useState<HistoryRow | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const load = useCallback(async () => {
    setBusy(true);
    try {
      setPayload(await bridge.call("history/list", { limit: 50 }));
    } catch (reason) {
      setError(humanError(reason, s));
    } finally {
      setBusy(false);
    }
  }, [bridge, s]);
  useEffect(() => {
    void load();
  }, [load]);

  const undo = async (row: HistoryRow, destination?: PathSelection) => {
    setUndoRow(null);
    setError("");
    setBusy(true);
    try {
      const result = await bridge.call("engine/undo", {
        journalId: row.journalId,
        cloudId: row.cloudId,
        ...(destination ? { destination } : {}),
      });
      await load();
      if (result.failed > 0) {
        setError(
          result.errors.map(({ key, subject }) => [s.t(key), subject].filter(Boolean).join(" · ")).join("\n")
          || s.t("recovery.outcomeUnknown"),
        );
      }
    } catch (reason) {
      setError(humanError(reason, s));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="screen">
      <Header
        onBack={onBack}
        backLabel={s.t("action.back")}
        trailing={
          <IconButton label={s.t("action.retry")} onClick={() => void load()}>
            <RefreshCw />
          </IconButton>
        }
      />
      <main className="pane">
        <div className="page-heading compact-heading">
          <div>
            <h1>{s.t("history.title")}</h1>
            <p>
              {payload?.online
                ? s.t("history.sourceCloud")
                : s.t("history.sourceLocal")}
            </p>
          </div>
          <span className="safe-badge">
            {payload?.online ? <Check /> : <History />}
            {s.t(payload?.online ? "history.cloud" : "history.local")}
          </span>
        </div>
        {busy && !payload ? (
          <BusyState label={s.t("history.title")} s={s} />
        ) : payload?.rows.length ? (
          <div className="history-days">
            {groupByDay(payload.rows, s.locale).map((group) => (
            <section className="history-day" key={group.day}>
            <h2>{group.day}</h2>
            <div className="history-list">
            {group.rows.map((row) => (
              <div
                className="history-row"
                key={`${row.cloudId}-${row.journalId}-${row.when}`}
              >
                <div className="history-copy">
                  <strong>
                    {historyTitle(row.opId, operations, s)}
                  </strong>
                  <small>
                    {formatDate(row.when, s.locale)} ·{" "}
                    {s.t("history.moves", { count: row.moves })}
                    {row.userEmail ? ` · ${row.userEmail}` : ""}
                  </small>
                </div>
                <span className={`history-size ${row.undone ? "undone" : ""}`} aria-hidden="true">
                  {Array.from({ length: Math.min(row.moves, 60) }, (_, index) => index).map((index) => <i key={index} />)}
                </span>
                {row.undone ? (
                  <span className="status-label">
                    <Check /> {s.t("history.undone")}
                  </span>
                ) : !row.undoAvailable ? (
                  <span className="status-label">
                    {s.t("history.localJournalRequired")}
                  </span>
                ) : (
                  <Button
                    variant="secondary"
                    icon={<Undo2 />}
                    disabled={busy}
                    onClick={() => setUndoRow(row)}
                  >
                    {s.t("action.undo")}
                  </Button>
                )}
              </div>
            ))}
            </div>
            </section>
            ))}
          </div>
        ) : (
          <EmptyState
            icon={<History />}
            title={s.t("history.empty")}
            message={s.t("history.empty.help")}
          />
        )}
        {error && <Notice kind="error">{error}</Notice>}
      </main>
      {undoRow && (
        <Modal
          title={s.t("action.undo")}
          closeLabel={s.t("action.close")}
          onClose={() => setUndoRow(null)}
        >
          <p className="muted">
            {s.t("history.moves", { count: undoRow.moves })}
          </p>
          <div className="modal-actions vertical">
            <Button icon={<Undo2 />} onClick={() => void undo(undoRow)}>
              {s.t("history.undoOriginal")}
            </Button>
            <Button
              variant="secondary"
              icon={<FolderOpen />}
              onClick={() =>
                void chooseFolder(bridge, "history.undo", "destination").then(
                  (folder) => {
                    if (folder) return undo(undoRow, folder);
                  },
                )
              }
            >
              {s.t("history.undoToFolder")}
            </Button>
          </div>
        </Modal>
      )}
    </div>
  );
}
