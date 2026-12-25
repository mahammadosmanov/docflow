import {
  CheckCircle2,
  CircleAlert,
  RefreshCw,
  ChevronRight,
  Undo2,
} from "lucide-react";
import {
  useState,
} from "react";
import {
  Button,
  Header,
} from "../components/ui";
import {
  EmptyState,
  Notice,
} from "../components/feedback";
import {
  BusyState,
} from "../components/BusyState";
import {
  type Strings,
} from "../i18n";
import {
  type Bridge,
} from "../lib/bridge";
import {
  type OperationDef,
} from "../types";
import {
  humanError,
} from "../helpers";

import { RecoveryCounts, useRecovery } from "./HomeScreen";

export function RecoveryScreen({
  bridge,
  operations,
  s,
  onBack,
  onOpenOperation,
}: {
  bridge: Bridge;
  operations: OperationDef[];
  s: Strings;
  onBack: () => void;
  onOpenOperation: (operation: OperationDef) => void;
}) {
  const { payload, unavailable, refresh } = useRecovery(bridge);
  const [acting, setActing] = useState(false);
  const [error, setError] = useState("");
  const busy = acting || (!payload && !unavailable);

  const runAction = async (action: { journalId: string } | { queueId: string }) => {
    const failure = (message: string) => {
      const evidence = "journalId" in action
        ? `${s.t("review.home.verifyFiles")} ${action.journalId}`
        : action.queueId;
      setError(`${message} ${evidence}`);
    };
    setActing(true);
    setError("");
    try {
      if ("queueId" in action) {
        await bridge.call("engine/printQueueDiscard", action);
      } else {
        const result = await bridge.call("engine/undo", action);
        if (result.failed > 0 || result.meta?.effectState !== "committed") {
          failure(result.meta?.effectState === "partial_committed"
            ? s.t("effect.partial_committed")
            : s.t("error.rfi.followUp.recoveryRequired"));
        }
      }
    } catch (reason) {
      failure(humanError(reason, s));
    } finally {
      setActing(false);
      refresh();
    }
  };

  const queue = payload?.printQueue;
  const printOperation = operations.find((operation) => operation.id === "files.batch_print");
  const uncertainPrint = (queue?.counts.uncertain ?? 0) > 0;

  return (
    <div className="screen">
      <Header
        onBack={onBack}
        backLabel={s.t("action.back")}
        trailing={
          <Button variant="secondary" icon={<RefreshCw />} disabled={busy} onClick={refresh}>
            {s.t("action.retry")}
          </Button>
        }
      />
      <main className="pane">
        <div className="page-heading compact-heading">
          <div>
            <h1>{s.t("recovery.title")}</h1>
            <p>{s.t("recovery.help")}</p>
          </div>
        </div>
        {error && <Notice kind="error">{error}</Notice>}
        {unavailable && <Notice kind="error">{s.t("review.home.unavailable")}</Notice>}
        {busy && !payload ? (
          <BusyState label={s.t("recovery.title")} s={s} />
        ) : (
          <div className="flow-layout">
            {payload && (payload.journals.length > 0 || payload.printQueue) && (
              <RecoveryCounts payload={payload} s={s} />
            )}
            {payload?.journals.map((entry) => (
              <div className="history-row" key={entry.journalId}>
                <span className="history-icon">
                  {entry.disposition === "no_effect" ? <CheckCircle2 /> : <CircleAlert />}
                </span>
                <div className="history-copy">
                  <strong>
                    {s.t(
                      entry.disposition === "no_effect"
                        ? "recovery.noEffect"
                        : "recovery.outcomeUnknown",
                    )}
                  </strong>
                  {entry.warningKey && <small>{s.t(entry.warningKey)}</small>}
                  {entry.disposition === "outcome_unknown" && (
                    <small>{s.t("review.home.verifyFiles")}</small>
                  )}
                  <small>{entry.journalId}</small>
                  {entry.locator && <small><bdi>{entry.locator}</bdi></small>}
                </div>
                <span className="resume-queue-actions">
                  {entry.disposition === "outcome_unknown" && !entry.restoreOriginalAvailable && (
                    <span className="status-label">{s.t("recovery.manual")}</span>
                  )}
                  {entry.restoreOriginalAvailable && (
                    <Button
                      variant="secondary"
                      icon={<Undo2 />}
                      disabled={busy}
                      onClick={() => void runAction({ journalId: entry.journalId })}
                    >
                      {s.t("recovery.restoreOriginal")}
                    </Button>
                  )}
                </span>
              </div>
            ))}
            {queue && (
              <div className="resume-queue-card">
                <div>
                  <strong>{s.t(uncertainPrint ? "recovery.printQueue" : "print.resume.title")}</strong>
                  {uncertainPrint && <small>{s.t("review.home.verifyPrint")}</small>}
                  <small>{queue.queueId}</small>
                </div>
                <span className="queue-gauge" aria-hidden="true">
                  {(["completed", "uncertain", "pending"] as const).map((status) =>
                    (queue.counts[status] ?? 0) > 0 && (
                      <i key={status} className={status} style={{ flexGrow: queue.counts[status] }} />
                    ),
                  )}
                </span>
                <span className="resume-queue-actions">
                  <Button
                    variant="ghost"
                    disabled={busy}
                    onClick={() => void runAction({ queueId: queue.queueId })}
                  >
                    {s.t("print.resume.discard")}
                  </Button>
                  {printOperation && (
                    <Button
                      variant="secondary"
                      icon={<ChevronRight />}
                      disabled={busy}
                      onClick={() => onOpenOperation(printOperation)}
                    >
                      {s.t("review.home.openPrint")}
                    </Button>
                  )}
                </span>
              </div>
            )}
            {payload && !error &&
              payload.journals.length === 0 &&
              !payload.printQueue && (
                <EmptyState
                  icon={<CheckCircle2 />}
                  title={s.t("recovery.empty")}
                  message={s.t("recovery.empty.help")}
                />
              )}
          </div>
        )}
      </main>
    </div>
  );
}
