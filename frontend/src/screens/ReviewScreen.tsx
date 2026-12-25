import {
  ArrowRight,
  CircleAlert,
  Eye,
  FileCheck2,
  FileSearch,
  Pencil,
  RefreshCw,
  RotateCcw,
  Trash2,
} from "lucide-react";
import {
  useCallback,
  useEffect,
  useRef,
  useState,
} from "react";
import {
  Button,
  Header,
  Segmented,
} from "../components/ui";
import {
  EmptyState,
  Notice,
} from "../components/feedback";
import { ActionBar } from "../components/ActionBar";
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
  revealPath,
} from "../lib/platform";
import {
  type OperationResult,
  type PathSelection,
  type Plan,
  type ReviewAction,
  type ReviewDecision,
  type ReviewItem,
} from "../types";
import {
  humanError,
} from "../helpers";
import {
  formatConfidencePercent,
} from "../plan/EditablePlanTable";
import {
  PlanView,
} from "../plan/PlanView";
import {
  ResultView,
} from "./ResultView";
import { ReviewPage } from "./ReviewPage";

export function ReviewScreen({
  bridge,
  destination,
  s,
  onBack,
}: {
  bridge: Bridge;
  destination: PathSelection;
  s: Strings;
  onBack: () => void;
}) {
  const [items, setItems] = useState<ReviewItem[]>([]);
  const [actions, setActions] = useState<Record<string, ReviewAction>>({});
  const [codes, setCodes] = useState<Record<string, string>>({});
  const [plan, setPlan] = useState<Plan | null>(null);
  const [result, setResult] = useState<OperationResult | null>(null);
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState("");
  const [selectedId, setSelectedId] = useState("");
  const [codeRequest, setCodeRequest] = useState(0);
  const codeRef = useRef<HTMLInputElement>(null);
  const stageFocusRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (plan || result) stageFocusRef.current?.focus();
  }, [plan, result]);

  const scan = useCallback(async () => {
    setBusy(true);
    setError("");
    try {
      const rows = await bridge.call("engine/reviewScan", {
        destination,
      });
      setItems(rows);
      setActions(
        Object.fromEntries(rows.map((item) => [item.selectionId, "keep"])),
      );
      setCodes(
        Object.fromEntries(rows.map((item) => [item.selectionId, item.code])),
      );
    } catch (reason) {
      setError(humanError(reason, s));
    } finally {
      setBusy(false);
    }
  }, [bridge, destination, s]);

  useEffect(() => {
    void scan();
  }, [scan]);

  const setAllActions = (action: (item: ReviewItem) => ReviewAction) =>
    setActions(
      Object.fromEntries(items.map((it) => [it.selectionId, action(it)])),
    );

  const decisions = items.flatMap<ReviewDecision>((item) => {
    const action = actions[item.selectionId];
    return action && action !== "keep"
      ? [{ itemId: item.selectionId, action, code: codes[item.selectionId] ?? "" }]
      : [];
  });
  const missingCode = items.find(
    (item) => actions[item.selectionId] === "put" && !codes[item.selectionId]?.trim(),
  );

  const current = items.find((item) => item.selectionId === selectedId) ?? items[0];
  // The missing code can belong to another file; select it first, then focus its field.
  useEffect(() => {
    if (codeRequest > 0) codeRef.current?.focus();
  }, [codeRequest]);

  const preview = async () => {
    if (missingCode || decisions.length === 0) return;
    setBusy(true);
    setError("");
    try {
      setPlan(
        await bridge.call("engine/reviewPreview", {
          destination,
          decisions,
        }),
      );
    } catch (reason) {
      setError(humanError(reason, s));
    } finally {
      setBusy(false);
    }
  };
  const apply = async () => {
    if (!plan) return;
    setBusy(true);
    try {
      setResult(
        await bridge.call("engine/apply", {
          opId: "rfi.review",
          planId: plan.planId,
        }),
      );
    } catch (reason) {
      setError(humanError(reason, s));
    } finally {
      setBusy(false);
    }
  };
  const undo = async () => {
    if (!result?.journalId) return;
    try {
      await bridge.call("engine/undo", { journalId: result.journalId });
    } catch (reason) {
      setError(humanError(reason, s));
      return;
    }
    setResult(null);
    setPlan(null);
    await scan();
  };

  return (
    <div className="screen">
      <Header
        title={plan || result || busy ? s.t("review.title") : undefined}
        onBack={onBack}
        backLabel={s.t("action.back")}
      />
      <main className="work-pane review-pane">
        {result ? (
          <ResultView
            focusRef={stageFocusRef}
            result={result}
            s={s}
            error={error}
            onDone={onBack}
            onUndo={() => void undo()}
            onOpenDestination={() =>
              void revealPath(bridge, destination.selectionId)
            }
          />
        ) : plan ? (
          <PlanView
            focusRef={stageFocusRef}
            plan={plan}
            s={s}
            error={error}
            onCancel={() => setPlan(null)}
            onApply={() => void apply()}
          />
        ) : busy ? (
          <BusyState label={s.t("action.review")} s={s} />
        ) : (
          <div className="flow-layout">
            <div className="flow-scroll">
              <div className="page-heading compact-heading">
                <div>
                  <h1>{s.t("review.title")}</h1>
                  <p>{s.t("review.help")}</p>
                </div>
                <Button
                  variant="secondary"
                  icon={<RefreshCw />}
                  onClick={() => void scan()}
                >
                  {s.t("action.retry")}
                </Button>
              </div>
              {items.length ? (
                <>
                  <div className="review-batch-bar">
                    <span className="batch-label">{s.t("review.batch.label")}</span>
                    <div className="batch-actions">
                      <Button
                        variant="secondary"
                        icon={<RotateCcw />}
                        onClick={() => setAllActions(() => "keep")}
                      >
                        {s.t("review.selectAllKeep")}
                      </Button>
                      <Button
                        variant="secondary"
                        icon={<ArrowRight />}
                        onClick={() =>
                          setAllActions((it) =>
                            codes[it.selectionId]?.trim() ? "put" : "keep",
                          )
                        }
                      >
                        {s.t("review.selectAllPut")}
                      </Button>
                      <Button
                        variant="secondary"
                        icon={<Trash2 />}
                        onClick={() => setAllActions(() => "delete")}
                      >
                        {s.t("review.selectAllTrash")}
                      </Button>
                    </div>
                  </div>
                  <div className="review-layout">
                    <ul className="review-files" aria-label={s.t("review.title")}>
                      {items.map((item) => (
                        <li key={item.selectionId}>
                          <button
                            type="button"
                            aria-current={item === current ? "true" : undefined}
                            onClick={() => setSelectedId(item.selectionId)}
                          >
                            <strong>{item.name}</strong>
                            <small>{s.t(`review.${actions[item.selectionId] ?? "keep"}`)}</small>
                          </button>
                        </li>
                      ))}
                    </ul>
                    {current && (
                      <>
                        <ReviewPage bridge={bridge} item={current} s={s} />
                        <section className="review-decision" aria-label={current.name}>
                          <div>
                            <span className="muted">{s.t("ocr.confidence")}</span>
                            <strong className="review-score">
                              {formatConfidencePercent(current.confidence) ?? "—"}
                            </strong>
                          </div>
                          <Segmented
                            label={current.name}
                            value={actions[current.selectionId] ?? "keep"}
                            options={[
                              ["keep", s.t("review.keep")],
                              ["put", s.t("review.put")],
                              ["delete", s.t("review.delete")],
                            ]}
                            onChange={(action) =>
                              setActions((state) => ({
                                ...state,
                                [current.selectionId]: action as ReviewAction,
                              }))
                            }
                          />
                          <input
                            aria-label={s.t("review.codeFor", { name: current.name })}
                            aria-invalid={missingCode === current ? true : undefined}
                            ref={codeRef}
                            value={codes[current.selectionId] ?? ""}
                            placeholder={s.t("review.noCode")}
                            disabled={actions[current.selectionId] !== "put"}
                            onChange={(event) =>
                              setCodes((state) => ({
                                ...state,
                                [current.selectionId]: event.target.value,
                              }))
                            }
                          />
                          {current.targetExists && actions[current.selectionId] === "put" && (
                            <span className="row-warning">
                              <CircleAlert /> {s.t("review.willReplace")}
                            </span>
                          )}
                          <button
                            type="button"
                            className="file-button"
                            title={current.path}
                            onClick={() => void revealPath(bridge, current.selectionId)}
                          >
                            <FileSearch />
                            <span>
                              <strong>{current.name}</strong>
                              <small>{current.path}</small>
                            </span>
                          </button>
                        </section>
                      </>
                    )}
                  </div>
                </>
              ) : (
                <EmptyState
                  icon={<FileCheck2 />}
                  title={s.t("review.empty")}
                  message={s.t("review.empty.help")}
                />
              )}
              {error && <Notice kind="error">{error}</Notice>}
            </div>
            <ActionBar
              left={
                <span className="muted" role="status">
                  {missingCode
                    ? s.t("review.codeRequired", { name: missingCode.name })
                    : decisions.length
                      ? s.t("review.selected", { count: decisions.length })
                      : s.t("review.noChanges")}
                </span>
              }
              right={
                missingCode ? (
                  <Button icon={<Pencil />} onClick={() => {
                    setSelectedId(missingCode.selectionId);
                    setCodeRequest((count) => count + 1);
                  }}>
                    {s.t("review.enterCode")}
                  </Button>
                ) : (
                  <Button
                    icon={<Eye />}
                    disabled={!decisions.length || busy}
                    onClick={() => void preview()}
                  >
                    {s.t("action.preview")}
                  </Button>
                )
              }
            />
          </div>
        )}
      </main>
    </div>
  );
}
