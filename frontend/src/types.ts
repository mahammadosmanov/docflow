export type ParamKind =
  | "folder"
  | "file"
  | "files"
  | "text"
  | "bool"
  | "choice"
  | "int"
  | "longText"
  | "secret"
  | "sheetCounts";

export interface ParamDef {
  name: string;
  kind: ParamKind;
  labelKey: string;
  default: unknown;
  required: boolean;
  choices: string[];
  choiceLabels: Record<string, string>;
  visibleWhen: Record<string, unknown>;
  helpKey: string | null;
  remember?: boolean;
  min?: number;
  max?: number;
}

export interface OperationDef {
  id: string;
  titleKey: string;
  descriptionKey: string;
  schema: ParamDef[];
  supportsPresets: boolean;
}

export interface OperationPreset {
  id: string;
  name: string;
  values: Record<string, unknown>;
  unavailable?: string[];
}

export interface Step {
  kind:
    | "mkdir"
    | "move"
    | "copy"
    | "rename"
    | "write"
    | "workbook_update"
    | "restore_backup"
    | "print"
    | "pdf_first_page_replace"
    | "pdf_page_rotate"
    | "pdf_pages_extract"
    | "replica_publish"
    | "cleanup_temp"
    | "outlook_reply_draft";
  src: string | null;
  dst: string | null;
  noteKey: string | null;
  meta: Record<string, unknown>;
}

export interface Warning {
  key: string;
  subject: string;
}

export interface Plan {
  planId: string;
  opId: string;
  steps: Step[];
  warnings: Warning[];
  meta: Record<string, unknown>;
}

export interface EditorMetadata extends Record<string, unknown> {
  reorderable?: boolean;
}

export interface OperationResult {
  applied: number;
  failed: number;
  journalId: string;
  errors: Warning[];
  meta?: Record<string, unknown>;
  cloudSynced?: boolean;
}

export interface PrintQueueSummary {
  queueId: string;
  status: string;
  createdAt: string;
  updatedAt: string;
  counts: Record<string, number>;
  resumable: number;
  fileCount: number;
}

export interface AppUser {
  id: string;
  email: string;
  username: string | null;
  display: string;
  allowed: boolean;
  isAdmin: boolean;
  canEditTemplates: boolean;
  createdAt: string;
}

export interface AuthState {
  signedIn: boolean;
  allowed: boolean;
  isAdmin: boolean;
  session: {
    userId: string;
    email: string;
    expiresAt: number;
  } | null;
  user: AppUser | null;
}

export type ThemePreference = "system" | "light" | "dark";
export type FontPreference = "system" | "sans" | "serif" | "mono";

export interface AppPrefs {
  locale: "tr" | "en" | "ru" | "az" | null;
  theme: ThemePreference;
  font: FontPreference;
  fontScale: number;
  compact: boolean;
  startWithWindows: boolean;
  replicaSyncEnabled: boolean;
  pinnedOperations?: string[];
}

export interface Bootstrap {
  protocol: number;
  version: string;
  auth: AuthState;
  prefs: AppPrefs;
  operations: OperationDef[];
}

export interface ActivityLogExport {
  fileName: string;
  mediaType: string;
  content: string;
}

export interface SelfTestCheck {
  id: string;
  status: "passed" | "failed" | "skipped";
  millis: number;
  detail: string;
}

export interface SelfTestReport {
  schema: number;
  runId: string;
  version: string;
  os: string;
  arch: string;
  startedAt: string;
  checks: SelfTestCheck[];
  uploaded: boolean;
}

export interface SelfTestState {
  version: string;
  running: boolean;
  report: SelfTestReport | null;
}

export interface SupportBundlePreview {
  cacheStats?: {
    entries: number | null;
    truncated: boolean;
    reused: number | null;
    analyzed: number | null;
  };
  fileName: string;
  mediaType: "application/json";
  byteLength: number;
  content: string;
}

export interface ProgressEvent {
  phase: string;
  done: number;
  total: number;
  subject?: string;
}

export interface UpdateCheckResult {
  configured: boolean;
  available: boolean;
  version?: string;
  currentVersion?: string;
  notes?: string | null;
}

export type ProgressEventHandler = (event: ProgressEvent) => void;

export interface PathSelection {
  selectionId: string;
  displayPath: string;
  name: string;
}

export interface RfiPrintCandidate {
  requested: string;
  rfiCode: string;
  documentType: "firstPage" | "sketch";
  displayPath: string;
  selection: PathSelection;
  selected: boolean;
}

export interface RfiPrintResolution {
  requested: string;
  rfiCodes: string[];
  missingFirstPage: boolean;
  missingSketch: boolean;
  ambiguous: boolean;
}

export interface RfiEvidence {
  path: string;
  stage: "original" | "signed" | "mail" | "supporting" | "unknown";
  duplicateGroup: number | null;
  checked: boolean;
}

export interface RfiDashboardResult {
  visited: number;
  partial: boolean;
  rows: {
    code: string;
    files: RfiEvidence[];
    conflict: boolean;
    incomplete: boolean;
  }[];
}

export interface PdfInspectionResult {
  pageCount: number;
  encrypted: boolean;
  pages: { number: number; rotation: number }[];
  truncated: boolean;
  selectedCount: number | null;
  rangeValid: boolean | null;
}

export interface RfiPrintFindResult {
  candidates: RfiPrintCandidate[];
  resolutions: RfiPrintResolution[];
  visited: number;
  truncated: boolean;
}

export interface ReviewItem {
  selectionId: string;
  path: string;
  name: string;
  code: string;
  confidence: number;
  targetExists?: boolean;
}

export type ReviewAction = "keep" | "put" | "delete";

export interface ReviewDecision {
  itemId: string;
  action: Exclude<ReviewAction, "keep">;
  code: string;
}

export interface HistoryRow {
  when: string;
  opId: string;
  moves: number;
  failed: number;
  journalId: string;
  steps: Step[] | null;
  cloudId: string | null;
  undone: boolean;
  undoAvailable: boolean;
  fromCloud: boolean;
  userEmail: string;
}

export interface HistoryPayload {
  online: boolean;
  rows: HistoryRow[];
}

export interface RecoveryEntry {
  journalId: string;
  disposition: "no_effect" | "outcome_unknown";
  warningKey?: string;
  locator?: string;
  restoreOriginalAvailable?: boolean;
}

export interface RecoveryPayload {
  journals: RecoveryEntry[];
  printQueue: PrintQueueSummary | null;
}

export type TemplateSyncError =
  | "offline"
  | "signedOut"
  | "notConfigured"
  | "requestFailed";

export interface TemplateSummary {
  code: string;
  title: string;
  discipline: string;
  /** Folder path such as `Concrete/Civil`; empty when none is set. */
  category: string;
  fileKind: "xlsx" | "docx";
  version: number;
  publishedAt: string | null;
  fieldCount: number;
  cached: boolean;
}

/** Shared templates as Rust last synced them (ADR 0055). Times are Unix seconds. */
export interface TemplateStatus {
  online: boolean;
  syncing: boolean;
  lastSyncedAt: number | null;
  lastError: TemplateSyncError | null;
  failedCodes: string[];
  templates: TemplateSummary[];
}

/** One fillable value of a template; `value` may hold `{rfiNo}`-style RFI Log tokens. */
/** Where an editable part sits: an Excel cell, or a Word table cell (zero-based). */
export interface CellAnchor {
  sheet?: string;
  address?: string;
  table?: number;
  row?: number;
  cell?: number;
  /** Word only: this many cells from `cell` repeat once per line. */
  repeatColumns?: number;
}

export type ComputeOp = "sum" | "difference" | "offset" | "round" | "copy" | "concat";

export interface FieldCompute {
  op: ComputeOp;
  inputs: string[];
  by?: string;
  decimals?: number;
  separator?: string;
}

export interface TemplateField {
  key: string;
  label: string;
  value: string;
  options: string[];
  multiline: boolean;
  /** How the value is checked and written; text when absent. */
  kind?: "text" | "number" | "date" | "time" | "checkbox" | "computed";
  /** Present exactly when `kind` is `computed`. */
  compute?: FieldCompute;
  /** Date pattern such as `dd.MM.yyyy`, or checkbox texts such as `Yes|No`. */
  format?: string;
  /** Set when the field is a cell instead of a `{{placeholder}}`. */
  anchor?: CellAnchor;
}

export interface CellSuggestion {
  key: string;
  label: string;
  value: string;
  anchor: CellAnchor;
}

/** A cell that changes between filled copies of one form. */
export interface CopySuggestion {
  anchor: CellAnchor;
  label: string;
  value: string;
  samples: string[];
  /** Every filled value holds an RFI code; the value already uses `{rfiNo}`. */
  rfi: boolean;
}

export type CellProblem = "verticalMerge" | "content";

export interface TemplateStructure {
  kind: "xlsx" | "docx";
  suggestions: CellSuggestion[];
  sheets?: {
    name: string;
    maxRow: number;
    maxColumn: number;
    truncated: boolean;
    protected: boolean;
    cells: { row: number; column: number; text: string; formula: boolean }[];
    merges: { row: number; column: number; rowSpan: number; colSpan: number }[];
  }[];
  tables?: {
    truncated: boolean;
    rows: { cells: { text: string; colSpan: number; problem: CellProblem | null }[] }[];
  }[];
}

/** A named set of field values applied together, such as one ITP stage group. */
export interface TemplatePreset {
  name: string;
  values: Record<string, string>;
}

/** Where a marked cell is in a replaced file. */
export interface AnchorCheck {
  key: string;
  status: "found" | "moved" | "missing";
  movedTo: CellAnchor | null;
}

export interface TemplateReplacementResolution {
  key: string;
  action: "move" | "keep" | "remove";
}

export interface VersionSummary {
  versionId: string;
  version: number;
  status: "draft" | "published" | "retired";
  publishedAt: string | null;
  note: string;
}

export interface TemplateFieldMap {
  schema: 1;
  fileName: string;
  fields: TemplateField[];
  presets: TemplatePreset[];
  /** Excel sheets a document may leave out. */
  optionalSheets?: string[];
}

export interface EditableTemplate {
  templateId: string;
  code: string;
  title: string;
  discipline: string;
  category: string;
  fileKind: "xlsx" | "docx";
  currentVersion: number | null;
  draftVersion: number | null;
}

export interface TemplateEditorState {
  canEdit: boolean;
  templates: EditableTemplate[];
}

export type TemplateArchiveRequest = Pick<TemplateDraft, "templateId" | "versionId" | "revision">;

export interface TemplateDraft {
  revision: number;
  templateId: string;
  versionId: string;
  version: number;
  code: string;
  title: string;
  discipline: string;
  category: string;
  fileKind: "xlsx" | "docx";
  fileSha256: string;
  fieldMap: TemplateFieldMap;
  placeholders: string[];
  /** Marked-cell checks from the last file replacement. */
  checks?: AnchorCheck[];
}
