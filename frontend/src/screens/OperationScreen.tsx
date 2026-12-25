import {
  Eye,
  FolderOpen,
  SlidersHorizontal,
} from "lucide-react";
import {
  useEffect,
  useRef,
  useState,
} from "react";
import {
  Button,
  Header,
  StepIndicator,
} from "../components/ui";
import {
  Notice,
} from "../components/feedback";
import { ActionBar } from "../components/ActionBar";
import {
  type Strings,
} from "../i18n";
import {
  type Bridge,
} from "../lib/bridge";
import {
  chooseFolder,
  revealPath,
} from "../lib/platform";
import {
  type OperationDef,
  type OperationResult,
  type PathSelection,
  type Plan,
} from "../types";
import {
  humanError,
  isPathSelection,
  parseRfiInputs,
} from "../helpers";
import {
  hasProfileValues,
  PresetToolbar,
} from "./PresetToolbar";
import {
  SchemaField,
} from "./SchemaField";
import {
  copySheetsFromPlan,
} from "../plan/EditablePlanTable";
import {
  PlanView,
} from "../plan/PlanView";
import {
  ResultView,
} from "./ResultView";
import { BusyStage } from "./BusyStage";
import { OperationScene } from "./OperationScene";
import { FollowUpExceptionsSettings } from "./FollowUpExceptionsSettings";
import { PreviousValuesCard } from "./PreviousValuesCard";
import { PrintQueueResumeCard } from "./PrintQueueResumeCard";
import { RfiPrintFinderPanel } from "./RfiPrintFinderPanel";
import { useRfiPrintFinder } from "./useRfiPrintFinder";
import { editorRowsOf } from "./operationState";
import { isParamVisible } from "../lib/operationValues";
import { useProgressTrail } from "./useProgressTrail";
import { usePrintQueue } from "./usePrintQueue";
import { useScanPreviewUpdate } from "./useScanPreviewUpdate";
import { useRunCancel } from "./useRunCancel";
import { useCopyTable } from "./useCopyTable";
import { useResultActions } from "./useResultActions";
import { useSavedParams } from "./useSavedParams";
import { useApplyRun } from "./useApplyRun";
import { useOperationShortcuts } from "./useOperationShortcuts";
import { usePreviewRun } from "./usePreviewRun";

/** Batch-print params whose change invalidates the RFI print finder results. */
const RFI_FINDER_PARAMS = [
  "rfi_system_root",
  "rfi_numbers",
  "include_first_page",
  "include_sketch",
];

export function OperationScreen({
  bridge,
  operation,
  initialValues,
  initialPlan,
  s,
  onBack,
  onReview,
  acquireApply,
  releaseApply,
  onPendingChange,
}: {
  bridge: Bridge;
  operation: OperationDef;
  initialValues?: Record<string, unknown>;
  initialPlan?: Plan;
  s: Strings;
  onBack: () => void;
  onReview: (destination: PathSelection) => void;
  acquireApply?: () => boolean;
  releaseApply?: () => void;
  onPendingChange?: (pending: boolean, busy: boolean) => void;
}) {
  const defaults = Object.fromEntries(
    operation.schema.map((item) => [item.name, item.default]),
  );
  const [values, setValues] = useState<Record<string, unknown>>({
    ...defaults,
    ...(initialValues ?? {}),
  });
  const [draftEdited, setDraftEdited] = useState(false);
  const [stage, setStage] = useState<
    "form" | "previewing" | "preview" | "applying" | "result"
  >(initialPlan ? "preview" : "form");
  const [plan, setPlan] = useState<Plan | null>(initialPlan ?? null);
  const [result, setResult] = useState<OperationResult | null>(null);
  const { progress, progressTrail, receiveProgress, startProgress } =
    useProgressTrail();
  const [error, setError] = useState("");
  const [needsFreshPreview, setNeedsFreshPreview] = useState(false);
  const [exceptionBusy, setExceptionBusy] = useState(false);
  const [exceptionMessage, setExceptionMessage] = useState("");
  const [addedExceptionCodes, setAddedExceptionCodes] = useState<Set<string>>(() => new Set());
  const exceptionRequestPending = useRef(false);
  const [invalidField, setInvalidField] = useState<string | null>(null);
  const schemaFormRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!invalidField) return;
    const control = schemaFormRef.current?.querySelector<HTMLElement>(
      '[aria-invalid="true"]',
    );
    if (!control) return;
    control.scrollIntoView?.({ block: "center" });
    const target = control.matches("input[readonly]")
      ? control.parentElement?.querySelector<HTMLElement>("button")
      : control;
    (target ?? control).focus();
  }, [invalidField]);
  const [editorRows, setEditorRows] = useState<Record<string, unknown>[]>([]);
  const [editorDirty, setEditorDirty] = useState(false);
  const rfiInputs = operation.id === "files.batch_print" ? parseRfiInputs(values.rfi_numbers) : [];
  const rfiFinder = useRfiPrintFinder({ bridge, s, values, rfiInputs });
  const { invalidateRfiFinder, setExcludedRfiInputs } = rfiFinder;
  const [scanPreviewUpdated, setScanPreviewUpdated] = useState(false);
  const mergeValues = (patch: Record<string, unknown>) => {
    setDraftEdited(true);
    valuesRevision.current += 1;
    setValues((current) => ({ ...current, ...patch }));
  };
  const {
    valuesRevision,
    lastSaved,
    previousValues,
    setPreviousValues,
    saveError,
  } = useSavedParams({
      bridge,
      s,
      operation,
      initialValues,
      values,
      defaults,
      setValues,
    });


  const installPlan = (next: Plan) => {
    if (operation.id === "rfi.follow_up_sync") {
      const offline = next.warnings.some(({ key }) => key === "warn.rfi.followUp.exceptionCloudUnavailable");
      if (!offline) {
        setNeedsFreshPreview(false);
        setAddedExceptionCodes(new Set());
        setExceptionMessage("");
      }
    }
    setPlan(next);
    setEditorRows(editorRowsOf(next).map((row) => ({ ...row })));
    setEditorDirty(false);
    setScanPreviewUpdated(false);
    setStage("preview");
  };

  const { preview } = usePreviewRun({
    bridge,
    operation,
    values,
    lastSaved,
    finder: { ran: rfiFinder.rfiFinderWasRun, candidates: rfiFinder.rfiPrintCandidates },
    s,
    screen: { setError, setStage, setPreviousValues, installPlan, setInvalidField },
    progress: { startProgress, receiveProgress },
  });
  const stageFocusRef = useRef<HTMLDivElement>(null);
  const previousStage = useRef(stage);
  useEffect(() => {
    const enteredStage = previousStage.current !== stage;
    previousStage.current = stage;
    if (enteredStage && (stage === "preview" || stage === "result")) {
      stageFocusRef.current?.focus();
    }
  }, [stage]);
  const { cancelling, setCancelling, pausing, setPausing, cancelPreview, cancelApply } =
    useRunCancel({
      bridge,
      operationId: operation.id,
      plan,
      s,
      setError,
      onPreviewCancelled: () => setStage("form"),
      twoStageCancel: operation.id === "files.batch_print",
    });
  const { latestPrintQueue, resumePrintQueue, discardPrintQueue } =
    usePrintQueue({
      bridge,
      operationId: operation.id,
      s,
      setError,
      setStage,
      installPlan,
    });
  const { isUpdatingScanPreview, updateScanPreview } = useScanPreviewUpdate({
    bridge,
    plan,
    editorDirty,
    editorRows,
    s,
    setError,
    onRevised: (revised) => {
      installPlan(revised);
      setScanPreviewUpdated(true);
    },
  });
  const { apply: applyPlan } = useApplyRun({
    bridge,
    operationId: operation.id,
    plan,
    editorDirty,
    editorRows,
    s,
    screen: {
      setError,
      setPlan,
      setEditorRows,
      setEditorDirty,
      setStage,
      setResult,
      setCancelling,
      setPausing,
    },
    progress: { startProgress, receiveProgress },
    updateScanPreview,
    acquireApply,
    releaseApply,
  });
  const apply = () => {
    if (!needsFreshPreview && !exceptionRequestPending.current) return applyPlan();
  };
  const addFollowUpException = async (code: string) => {
    if (exceptionRequestPending.current || addedExceptionCodes.has(code)) return;
    if (!window.confirm(s.t("prefs.followUpExceptions.confirmRowAdd", { code }))) return;
    if (acquireApply && !acquireApply()) return;
    exceptionRequestPending.current = true;
    setExceptionBusy(true);
    // A failed read-back does not prove the shared write failed. Never apply that old plan.
    setNeedsFreshPreview(true);
    setError("");
    setExceptionMessage("");
    try {
      const result = await bridge.call("settings/changeFollowUpException", { change: "addShared", code });
      if (!result.ok) {
        setError(s.t("error.rfi.followUp.exceptionSaveUnconfirmed"));
        return;
      }
      setAddedExceptionCodes((current) => new Set(current).add(code));
      setExceptionMessage(s.t("prefs.followUpExceptions.rowSaved", { code }));
    } catch (reason) {
      setError(humanError(reason, s));
    } finally {
      exceptionRequestPending.current = false;
      setExceptionBusy(false);
      releaseApply?.();
    }
  };
  const { copyingSheet, copyTable } = useCopyTable({ bridge, plan, s, setError });
  const { undo } = useResultActions({
    bridge,
    result,
    s,
    setError,
    onBack,
  });

  useOperationShortcuts({
    stage: exceptionBusy ? "applying" : stage,
    cancelling,
    preview,
    apply,
    cancelPreview,
    setStage,
    onBack,
  });

  useEffect(() => {
    onPendingChange?.(
      stage === "preview" || editorDirty || (draftEdited && stage !== "result"),
      stage === "previewing" || stage === "applying" || isUpdatingScanPreview || exceptionBusy,
    );
  }, [stage, editorDirty, draftEdited, isUpdatingScanPreview, exceptionBusy, onPendingChange]);

  const currentStep =
    stage === "form"
      ? 0
      : stage === "previewing" || stage === "preview"
        ? 1
        : 2;

  return (
    <div className="screen">
      <Header
        title={s.t(operation.titleKey)}
        titleAs="h1"
        onBack={exceptionBusy ? undefined : onBack}
        backLabel={s.t("action.back")}
      >
        <StepIndicator
          current={currentStep}
          labels={[s.t("step.form"), s.t("step.preview"), s.t("step.apply")]}
        />
      </Header>
      <div
        className={`work-pane ${
          stage === "preview" && plan?.meta?.editor ? "editor-pane" : ""
        }`}
      >
        {stage === "form" && (
          <div className="flow-layout">
            <div className="flow-scroll">
              <div className="operation-setup">
              <section className="content-card">
                <div className="card-title">
                  <SlidersHorizontal />
                  <div>
                    <h2>{s.t("step.form")}</h2>
                    <p>{s.t(operation.descriptionKey)}</p>
                  </div>
                </div>
                {hasProfileValues(operation) && (
                  <PresetToolbar
                    bridge={bridge}
                    operation={operation}
                    values={values}
                    s={s}
                    onApply={(preset) => mergeValues(preset.values)}
                    onError={setError}
                  />
                )}
                {operation.supportsPresets && previousValues && (
                  <PreviousValuesCard
                    s={s}
                    onApply={() => mergeValues(previousValues)}
                  />
                )}
                <div className="form-stack schema-form" ref={schemaFormRef}>
                  {operation.schema
                    .filter((param) => isParamVisible(param, values))
                    .map((param) => (
                      <SchemaField
                        key={param.name}
                        bridge={bridge}
                        operationId={operation.id}
                        param={param}
                        invalid={invalidField === param.name}
                        value={values[param.name]}
                        values={values}
                        s={s}
                        onChange={(value) => {
                          if (invalidField === param.name) setInvalidField(null);
                          mergeValues({ [param.name]: value });
                          if (
                            operation.id === "files.batch_print" &&
                            RFI_FINDER_PARAMS.includes(param.name)
                          ) {
                            invalidateRfiFinder();
                          }
                          if (param.name === "rfi_numbers") setExcludedRfiInputs([]);
                        }}
                      />
                    ))}
                </div>
                {operation.id === "files.batch_print" && (
                  <RfiPrintFinderPanel s={s} inputs={rfiInputs} finder={rfiFinder} />
                )}
                {latestPrintQueue && (
                  <PrintQueueResumeCard
                    queue={latestPrintQueue}
                    s={s}
                    onDiscard={(queueId) => discardPrintQueue(queueId)}
                    onResume={(queueId) => resumePrintQueue(queueId)}
                  />
                )}
              </section>
              <OperationScene operationId={operation.id} values={values} mode="idle" s={s} />
              </div>
              {operation.id === "rfi.follow_up_sync" && (
                <FollowUpExceptionsSettings bridge={bridge} s={s} autoLoad />
              )}
              {error && <Notice id="operation-error" kind="error">{error}</Notice>}
              {saveError && <Notice kind="error">{saveError}</Notice>}
            </div>
            <ActionBar
              left={
                operation.schema.some((param) => param.name === "dest") ? (
                  <Button
                    variant="ghost"
                    icon={<FolderOpen />}
                    onClick={() =>
                      void chooseFolder(
                        bridge,
                        "rfi.review",
                        "destination",
                      ).then((destination) => {
                        if (destination) onReview(destination);
                      })
                    }
                  >
                    {s.t("action.review")}
                  </Button>
                ) : undefined
              }
              right={
                <Button icon={<Eye />} onClick={() => void preview()}>
                  {s.t("action.preview")}
                </Button>
              }
            />
          </div>
        )}
        {stage === "previewing" && (
          <BusyStage
            scene={<OperationScene operationId={operation.id} values={values} mode="reading" s={s} />}
            label={s.t("action.preview")}
            progress={progress}
            progressTrail={progressTrail}
            s={s}
            cancelling={cancelling}
            cancelLabel={s.t(cancelling ? "operation.cancelling" : "action.cancel")}
            onCancel={() => void cancelPreview()}
          />
        )}
        {stage === "preview" && plan && (
          <PlanView
            focusRef={stageFocusRef}
            plan={plan}
            s={s}
            error={error}
            onCancel={() => setStage("form")}
            onApply={() => void apply()}
            onAddFollowUpException={addFollowUpException}
            addedFollowUpExceptionCodes={addedExceptionCodes}
            applyBlocked={needsFreshPreview}
            exceptionBusy={exceptionBusy}
            exceptionMessage={exceptionMessage}
            editorRows={editorRows}
            onEditorRowsChange={(rows) => {
              setEditorRows(rows);
              setEditorDirty(true);
            }}
            editorDirty={editorDirty}
            onUpdatePreview={() => void updateScanPreview()}
            isUpdatingPreview={isUpdatingScanPreview}
            scanPreviewUpdated={scanPreviewUpdated}
            loadSignedComparison={(planId, rowId, archiveChoice) =>
              bridge.call("engine/signedPageComparison", { planId, rowId, archiveChoice })
            }
          />
        )}
        {stage === "applying" && (
          <BusyStage
            scene={
              <OperationScene
                operationId={operation.id}
                values={values}
                mode="applying"
                fraction={progress && progress.total > 0 ? progress.done / progress.total : 0}
                s={s}
              />
            }
            label={s.t(pausing ? "print.pausing" : "plan.applying")}
            progress={progress}
            progressTrail={progressTrail}
            s={s}
            cancelling={cancelling}
            cancelLabel={s.t(
              cancelling
                ? "operation.cancelling"
                : pausing
                  ? "print.cancelCurrent"
                  : operation.id === "files.batch_print"
                  ? "print.cancelQueue"
                  : "operation.cancel",
            )}
            onCancel={() => void cancelApply()}
          />
        )}
        {stage === "result" && result && (
          <div className="run-layout">
          {result.failed === 0 && result.meta?.resumeAvailable !== true &&
            (result.meta?.effectState ?? "committed") === "committed" && (
            <OperationScene operationId={operation.id} values={values} mode="done" s={s} />
          )}
          <ResultView
            result={result}
            focusRef={stageFocusRef}
            s={s}
            error={error}
            onDone={() => {
              setPlan(null);
              setResult(null);
              setEditorRows([]);
              setEditorDirty(false);
              setDraftEdited(false);
              setError("");
              setStage("form");
              onBack();
            }}
            onUndo={() => void undo()}
            onResumePrint={
              operation.id === "files.batch_print" &&
              result.meta?.resumeAvailable === true
                ? () =>
                    void resumePrintQueue(String(result.meta?.queueId ?? ""))
                : undefined
            }
            copySheets={copySheetsFromPlan(plan)}
            copyEnabled={Boolean(
              (plan?.meta?.editor as Record<string, unknown> | undefined)
                ?.copyEnabled,
            )}
            copyingSheet={copyingSheet}
            onCopy={(sheet) => void copyTable(sheet)}
            onOpenDestination={destinationRevealAction(bridge, values)}
          />
          </div>
        )}
      </div>
    </div>
  );
}

function destinationRevealAction(bridge: Bridge, values: Record<string, unknown>) {
  const dest =
    (isPathSelection(values.destination) && values.destination) ||
    (isPathSelection(values.dest) && values.dest) ||
    (isPathSelection(values.target) && values.target) ||
    (isPathSelection(values.output_directory) && values.output_directory) ||
    (isPathSelection(values.rfi_system) && values.rfi_system);
  return dest ? () => void revealPath(bridge, dest.selectionId) : undefined;
}
