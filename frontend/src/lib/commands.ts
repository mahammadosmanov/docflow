import type {
  AppPrefs,
  AppUser,
  AuthState,
  Bootstrap,
  HistoryPayload,
  OperationResult,
  PdfInspectionResult,
  OperationPreset,
  PathSelection,
  Plan,
  PrintQueueSummary,
  ProgressEventHandler,
  RecoveryPayload,
  ReviewDecision,
  ReviewItem,
  RfiDashboardResult,
  RfiPrintFindResult,
  SelfTestReport,
  SelfTestState,
  ActivityLogExport,
  SupportBundlePreview,
  TemplateArchiveRequest,
  TemplateDraft,
  TemplateStructure,
  CopySuggestion,
  VersionSummary,
  TemplateEditorState,
  TemplateFieldMap,
  TemplateReplacementResolution,
  TemplateStatus,
  UpdateCheckResult,
} from "../types";

interface CommandSpec<Params, Result> {
  params: Params;
  result: Result;
}

type NoParams = undefined;
type Ok = { ok: true };

export interface FrontendCommandMap {
  "app/bootstrap": CommandSpec<NoParams, Bootstrap>;
  "update/check": CommandSpec<NoParams, UpdateCheckResult>;
  "update/install": CommandSpec<NoParams, { ok: true }>;
  "auth/usernameAvailable": CommandSpec<{ username: string }, boolean>;
  "auth/signIn": CommandSpec<
    { identifier: string; password: string },
    AuthState
  >;
  "auth/signUp": CommandSpec<
    { email: string; password: string; username: string },
    Ok
  >;
  "auth/signOut": CommandSpec<NoParams, AuthState>;
  "auth/loadMe": CommandSpec<NoParams, AuthState>;
  "auth/setUsername": CommandSpec<{ username: string }, AuthState>;
  "auth/listUsers": CommandSpec<NoParams, AppUser[]>;
  "auth/setFlags": CommandSpec<
    {
      userId: string;
      allowed?: boolean;
      isAdmin?: boolean;
      canEditTemplates?: boolean;
    },
    Ok
  >;
  "settings/update": CommandSpec<Partial<AppPrefs>, AppPrefs>;
  "settings/reset": CommandSpec<NoParams, AppPrefs>;
  "settings/followUpExceptions": CommandSpec<
    NoParams,
    { shared: string[] | null; local: string[] }
  >;
  "settings/changeFollowUpException": CommandSpec<
    { code: string; change: "addShared" | "removeShared" | "removeLocal" },
    Ok
  >;
  "settings/params": CommandSpec<
    { opId: string },
    Record<string, unknown>
  >;
  "settings/saveParams": CommandSpec<
    { opId: string; values: Record<string, unknown> },
    Ok
  >;
  "settings/presets": CommandSpec<{ opId: string }, OperationPreset[]>;
  "settings/savePreset": CommandSpec<
    {
      opId: string;
      name: string;
      values: Record<string, unknown>;
      replace?: boolean;
    },
    OperationPreset
  >;
  "settings/deletePreset": CommandSpec<
    { opId: string; presetId: string },
    Ok
  >;
  "support/diagnostics": CommandSpec<NoParams, SupportBundlePreview>;
  "support/copyDiagnostics": CommandSpec<{ content: string }, Ok>;
  "support/activityLog": CommandSpec<NoParams, ActivityLogExport>;
  "selfTest/status": CommandSpec<NoParams, SelfTestState>;
  "selfTest/run": CommandSpec<
    NoParams,
    { report: SelfTestReport; identityImage: string | null }
  >;
  "selfTest/submit": CommandSpec<
    {
      runId: string;
      screen: { imageShown: boolean; width: number; height: number; scale: number };
    },
    SelfTestState
  >;
  "engine/preview": CommandSpec<
    { opId: string; values: Record<string, unknown> },
    Plan
  >;
  "engine/apply": CommandSpec<
    { opId: string; planId: string },
    OperationResult
  >;
  "engine/cancel": CommandSpec<
    { planId?: string; opId?: string },
    { accepted: boolean }
  >;
  "engine/printQueueLatest": CommandSpec<NoParams, PrintQueueSummary | null>;
  "engine/printQueueDiscard": CommandSpec<
    { queueId: string },
    PrintQueueSummary
  >;
  "engine/printQueueResume": CommandSpec<{ queueId: string }, Plan>;
  "engine/revise": CommandSpec<
    { planId: string; rows: Record<string, unknown>[] },
    Plan
  >;
  "engine/copyTable": CommandSpec<
    { planId: string; sheet?: string },
    { count: number }
  >;
  "engine/signedPageComparison": CommandSpec<
    { planId: string; rowId: string; archiveChoice: string },
    { archive: string | null; signed: string | null }
  >;
  "engine/reviewScan": CommandSpec<
    { destination: PathSelection },
    ReviewItem[]
  >;
  "engine/reviewPagePreview": CommandSpec<{ itemId: string }, { image: string }>;
  "engine/reviewPreview": CommandSpec<
    { destination: PathSelection; decisions: ReviewDecision[] },
    Plan
  >;
  "engine/undo": CommandSpec<
    {
      journalId: string;
      cloudId?: string | null;
      destination?: PathSelection;
    },
    OperationResult
  >;
  "history/list": CommandSpec<{ limit?: number }, HistoryPayload>;
  "paths/select": CommandSpec<
    { opId: string; paramName: string; fromDrop?: boolean },
    PathSelection[]
  >;
  "pdf/inspect": CommandSpec<{ selectionId: string; range: string }, PdfInspectionResult>;
  "paths/reveal": CommandSpec<{ selectionId: string }, Ok>;
  "recovery/list": CommandSpec<NoParams, RecoveryPayload>;
  "rfi/dashboard": CommandSpec<{ selectionId: string }, RfiDashboardResult>;
  "rfi/printFind": CommandSpec<
    {
      root: PathSelection;
      numbers: string[];
      firstPage: boolean;
      sketch: boolean;
    },
    RfiPrintFindResult
  >;
  "templates/status": CommandSpec<NoParams, TemplateStatus>;
  "templates/sync": CommandSpec<NoParams, TemplateStatus>;
  "templates/editable": CommandSpec<NoParams, TemplateEditorState>;
  "templates/openDraft": CommandSpec<{ code: string }, TemplateDraft>;
  "templates/create": CommandSpec<
    { code: string; title: string; discipline: string; category: string },
    TemplateDraft | null
  >;
  "templates/replaceFile": CommandSpec<{ versionId: string; revision: number }, TemplateDraft | null>;
  "templates/saveDraft": CommandSpec<
    {
      versionId: string;
      revision: number;
      code: string;
      title: string;
      discipline: string;
      category: string;
      fieldMap: TemplateFieldMap;
      fileSha256: string;
      replacementResolutions: TemplateReplacementResolution[];
    },
    TemplateDraft
  >;
  "templates/publish": CommandSpec<{ versionId: string; revision: number }, TemplateStatus>;
  "templates/archive": CommandSpec<TemplateArchiveRequest, TemplateStatus>;
  "templates/blocks": CommandSpec<
    { versionId: string },
    { blocks: { part: string; index: number; text: string }[] }
  >;
  "templates/cells": CommandSpec<{ versionId: string }, TemplateStructure>;
  "templates/suggestFromCopies": CommandSpec<
    { versionId: string },
    { suggestions: CopySuggestion[] } | null
  >;
  "templates/versions": CommandSpec<{ code: string }, { versions: VersionSummary[] }>;
  "templates/restoreVersion": CommandSpec<
    { code: string; versionId: string; draftVersionId: string; revision: number },
    TemplateDraft
  >;
  "templates/editText": CommandSpec<
    {
      versionId: string;
      revision: number;
      part: string;
      index: number;
      start: number;
      end: number;
      expected: string;
      replacement: string;
      field?: { key: string; label: string; value: string };
    },
    TemplateDraft
  >;
}

// BEGIN RUST-VERIFIED FRONTEND METHODS
export const FRONTEND_METHODS = [
  "app/bootstrap",
  "update/check",
  "update/install",
  "auth/usernameAvailable",
  "auth/signIn",
  "auth/signUp",
  "auth/signOut",
  "auth/loadMe",
  "auth/setUsername",
  "auth/listUsers",
  "auth/setFlags",
  "settings/update",
  "settings/reset",
  "settings/followUpExceptions",
  "settings/changeFollowUpException",
  "settings/params",
  "settings/saveParams",
  "settings/presets",
  "settings/savePreset",
  "settings/deletePreset",
  "support/diagnostics",
  "support/copyDiagnostics",
  "support/activityLog",
  "selfTest/status",
  "selfTest/run",
  "selfTest/submit",
  "engine/preview",
  "engine/apply",
  "engine/cancel",
  "engine/printQueueLatest",
  "engine/printQueueDiscard",
  "engine/printQueueResume",
  "engine/revise",
  "engine/copyTable",
  "engine/signedPageComparison",
  "engine/reviewScan",
  "engine/reviewPagePreview",
  "engine/reviewPreview",
  "engine/undo",
  "history/list",
  "paths/select",
  "pdf/inspect",
  "paths/reveal",
  "rfi/dashboard",
  "rfi/printFind",
  "recovery/list",
  "templates/status",
  "templates/sync",
  "templates/editable",
  "templates/openDraft",
  "templates/create",
  "templates/replaceFile",
  "templates/saveDraft",
  "templates/publish",
  "templates/archive",
  "templates/blocks",
  "templates/editText",
  "templates/cells",
  "templates/suggestFromCopies",
  "templates/versions",
  "templates/restoreVersion",
] as const satisfies readonly (keyof FrontendCommandMap)[];
// END RUST-VERIFIED FRONTEND METHODS

export type FrontendMethod = (typeof FRONTEND_METHODS)[number];
export type CommandParams<Method extends FrontendMethod> =
  FrontendCommandMap[Method]["params"];
export type CommandResult<Method extends FrontendMethod> =
  FrontendCommandMap[Method]["result"];
export type CommandArgs<Method extends FrontendMethod> =
  CommandParams<Method> extends undefined
    ? [params?: undefined, onProgress?: ProgressEventHandler]
    : [params: CommandParams<Method>, onProgress?: ProgressEventHandler];

type MissingMethods = Exclude<keyof FrontendCommandMap, FrontendMethod>;
const noMissingMethods: MissingMethods extends never ? true : never = true;
void noMissingMethods;
