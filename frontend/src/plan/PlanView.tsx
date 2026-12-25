import { keyed } from "../lib/keyed";
import {
  Eye,
  FileCheck2,
  Play,
  RefreshCw,
} from "lucide-react";
import {
  type RefObject,
  useRef,
  useState,
} from "react";
import {
  Button,
} from "../components/ui";
import {
  EmptyState,
  Notice,
} from "../components/feedback";
import { ActionBar } from "../components/ActionBar";
import {
  type Strings,
} from "../i18n";
import {
  type Plan,
} from "../types";
import {
  EditablePlanTable,
  isPlanEditorReady,
} from "./EditablePlanTable";
import {
  OutlookReplyPreview,
} from "./OutlookReplyPreview";
import {
  PlanExactEffects,
  PlanImpactSummary,
  BatchPerformanceSummary,
  ScanIndexSummary,
} from "./PlanSummaries";
import { PlanDisciplines } from "./PlanDisciplines";
import { PlanIssues } from "./PlanIssues";
import {
  SignedStageNavigator,
  SignedWarningReviewSummary,
} from "./PlanSignedSummaries";
import {
  WorkbookChangePreview,
} from "./WorkbookChangePreview";
import {
  SignedPageComparison,
  type SignedComparisonLoader,
} from "./SignedPageComparison";
import { CoverCropStrip } from "./CoverCropStrip";
import {
  StepRow,
  outlookReplyPreview,
} from "../screens/ResultView";

export function PlanView({
  plan,
  s,
  error,
  onCancel,
  onApply,
  onAddFollowUpException,
  addedFollowUpExceptionCodes,
  applyBlocked = false,
  exceptionBusy = false,
  exceptionMessage = "",
  editorRows,
  onEditorRowsChange,
  editorDirty = false,
  onUpdatePreview,
  isUpdatingPreview = false,
  scanPreviewUpdated = false,
  loadSignedComparison,
  focusRef,
}: {
  plan: Plan;
  s: Strings;
  error: string;
  onCancel: () => void;
  onApply: () => void;
  onAddFollowUpException?: (code: string) => void;
  addedFollowUpExceptionCodes?: ReadonlySet<string>;
  applyBlocked?: boolean;
  exceptionBusy?: boolean;
  exceptionMessage?: string;
  editorRows?: Record<string, unknown>[];
  onEditorRowsChange?: (rows: Record<string, unknown>[]) => void;
  editorDirty?: boolean;
  onUpdatePreview?: () => void;
  isUpdatingPreview?: boolean;
  scanPreviewUpdated?: boolean;
  loadSignedComparison?: SignedComparisonLoader;
  focusRef?: RefObject<HTMLDivElement | null>;
}) {
  const [warningFocusCode, setWarningFocusCode] = useState("");
  const jumpToEditorRow = useRef<(index: number) => boolean>(() => false);
  const moves = plan.steps.filter((step) => step.kind !== "mkdir").length;
  const editor =
    plan.meta?.editor && typeof plan.meta.editor === "object"
      ? (plan.meta.editor as Record<string, unknown>)
      : null;
  const editorReady =
    !editor || !editorRows || isPlanEditorReady(editor, editorRows);
  const editorCanMaterializeStep = Boolean(
    editorRows?.some((row) => row.enabled !== false) &&
    ((Array.isArray(editor?.requiredFields) &&
      editor.requiredFields.length > 0) ||
      (plan.opId === "files.batch_print" && editor?.kind === "recordTable")),
  );
  const canApply =
    !applyBlocked && !exceptionBusy &&
    editorReady && (plan.steps.length > 0 || editorCanMaterializeStep);
  const isScanEditor = editor?.kind === "rfiScan";
  const shouldUpdatePreview = isScanEditor && editorDirty;
  const replyPreview = outlookReplyPreview(plan.meta?.replyPreview);
  const signedStage = plan.opId === "rfi.stage_signed_first_pages";
  return (
    <div className="flow-layout" ref={focusRef} tabIndex={-1}>
      <div className="flow-scroll plan-flow-scroll">
        <PlanDisciplines plan={plan} rows={editorRows} s={s} />
        <PlanImpactSummary plan={plan} s={s} />
        {editorRows && (isScanEditor || signedStage) && (
          <CoverCropStrip rows={editorRows} s={s} />
        )}
        {applyBlocked && !exceptionBusy && (
          <div role="status">
            <Notice kind="info">{exceptionMessage || s.t("prefs.followUpExceptions.previewRequired")}</Notice>
          </div>
        )}
        {scanPreviewUpdated && !editorDirty && (
          <div role="status" aria-live="polite">
            <Notice kind="info">
              {s.t("rfi.fastScan.editor.previewUpdated")}
            </Notice>
          </div>
        )}
        <ScanIndexSummary plan={plan} s={s} />
        <BatchPerformanceSummary plan={plan} s={s} />
        <PlanIssues
          key={plan.planId}
          plan={plan}
          editor={editor}
          rows={editorRows}
          canFocus={Boolean(onEditorRowsChange)}
          onCompare={setWarningFocusCode}
          onJumpRow={(index) => jumpToEditorRow.current(index)}
          s={s}
        />
        {editor && editorRows && onEditorRowsChange ? (
          <>
            {signedStage && (
              <SignedStageNavigator plan={plan} rows={editorRows} s={s} />
            )}
            <WorkbookChangePreview plan={plan} s={s} />
            {replyPreview && <OutlookReplyPreview preview={replyPreview} s={s} />}
            {signedStage ? (
              <>
                <div id="signed-approved-records">
                  <EditablePlanTable
                    editor={editor}
                    rows={editorRows}
                    s={s}
                    onChange={onEditorRowsChange}
                    onRegisterJump={(jump) => { jumpToEditorRow.current = jump; }}
                  />
                </div>
                <SignedPageComparison
                  plan={plan}
                  editorRows={editorRows}
                  focusCode={warningFocusCode}
                  loadComparison={loadSignedComparison}
                  s={s}
                />
                <SignedWarningReviewSummary plan={plan} s={s} />
              </>
            ) : (
              <EditablePlanTable
                editor={editor}
                rows={editorRows}
                s={s}
                onChange={onEditorRowsChange}
                onRegisterJump={(jump) => { jumpToEditorRow.current = jump; }}
                onAddFollowUpException={plan.opId === "rfi.follow_up_sync" ? onAddFollowUpException : undefined}
                addedFollowUpExceptionCodes={addedFollowUpExceptionCodes}
                exceptionBusy={exceptionBusy}
              />
            )}
            {plan.steps.length > 0 && <PlanExactEffects plan={plan} s={s} />}
          </>
        ) : (
          <>
            <WorkbookChangePreview plan={plan} s={s} />
            {replyPreview && <OutlookReplyPreview preview={replyPreview} s={s} />}
            <section className="plan-section">
              <div className="plan-heading">
                <strong>{s.t("plan.summary", { count: moves })}</strong>
                <span>
                  <Eye /> {s.t("plan.readOnly")}
                </span>
              </div>
              {plan.steps.length ? (
                <div className="step-list">
                  {keyed(plan.steps, (step) => [step.kind, step.src, step.dst, step.noteKey]).map(({ item: step, key }) => (
                    <StepRow key={key} step={step} s={s} />
                  ))}
                </div>
              ) : (
                <EmptyState icon={<FileCheck2 />} title={s.t("plan.empty")} />
              )}
            </section>
          </>
        )}
        {error && <Notice kind="error">{error}</Notice>}
      </div>
      <ActionBar
        left={
          <Button
            variant="ghost"
            disabled={isUpdatingPreview || exceptionBusy}
            onClick={onCancel}
          >
            {s.t(applyBlocked && !exceptionBusy ? "prefs.followUpExceptions.returnToForm" : "action.cancel")}
          </Button>
        }
        right={
          <Button
            icon={shouldUpdatePreview ? <RefreshCw /> : <Play />}
            disabled={!canApply || isUpdatingPreview}
            onClick={shouldUpdatePreview ? (onUpdatePreview ?? onApply) : onApply}
          >
            {isUpdatingPreview
              ? s.t("rfi.fastScan.editor.updatingPreview")
              : shouldUpdatePreview
                ? s.t("rfi.fastScan.editor.updatePreview")
                : s.t("action.apply")}
          </Button>
        }
      />
    </div>
  );
}
