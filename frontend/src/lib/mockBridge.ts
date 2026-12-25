import type { Bridge, ProgressHandler } from "./bridge";
import { demoFastCoverOperation } from "./demoOperations";
import {
  diagnosticsOperation,
  printFindOperation,
} from "./mockHandlers";
import {
  type MockPlanState,
  previewOperation,
} from "./mockPlanHandlers";
import { reviseOperation } from "./mockReviseHandler";
import {
  defaultPrefs,
  demoAdmin,
  demoOperationList,
  signedOut,
} from "./mockFixtures";
import type {
  CommandArgs,
  CommandParams,
  CommandResult,
  FrontendMethod,
} from "./commands";
import type {
  AppPrefs,
  AppUser,
  AuthState,
  Bootstrap,
  HistoryPayload,
  TemplateDraft,
  TemplateStatus,
  OperationPreset,
  OperationResult,
  PathSelection,
  Plan,
  RecoveryPayload,
  ReviewItem,
  RfiDashboardResult,
  SelfTestReport,
} from "../types";

/** Browser-only bridge used by component tests and visual development. */
export class MockBridge implements Bridge {
  private auth: AuthState = signedOut;
  private prefs: AppPrefs = { ...defaultPrefs };
  private params: Record<string, unknown> = {};
  private presets: Record<string, OperationPreset[]> = {};
  private selfTest: SelfTestReport | null = null;
  private readonly plans: MockPlanState = {
    printPlan: null,
    fileGroupPlan: null,
    completeStatusPlan: null,
    fastScanPlan: null,
  };

  private revision = 1;

  private advanceDraft(params: Record<string, unknown>) {
    if (params.revision !== this.revision || (params.draftVersionId ?? params.versionId) !== "demo-version") {
      throw new Error("error.templates.draftChanged");
    }
    this.revision++;
  }

  private templateDraft(params: Record<string, unknown>): TemplateDraft {
    const saved = (params.fieldMap ?? null) as TemplateDraft["fieldMap"] | null;
    return {
      templateId: "demo-template",
      versionId: "demo-version",
      revision: this.revision,
      version: 2,
      code: "RFI-COVER-ELE",
      title: "RFI Cover (ELE)",
      discipline: "ELE",
      category: typeof params.category === "string" ? params.category : "",
      fileKind: "docx",
      fileSha256: "demo-template",
      placeholders: ["rfiNo", "dateOfIssue", "stage", "activity", "issuer"],
      fieldMap: saved ?? {
        schema: 1,
        fileName: "{{rfiNo}}",
        fields: [
          { key: "rfiNo", label: "RFI No", value: "{rfiNo}", options: [], multiline: false },
          { key: "dateOfIssue", label: "Date", value: "{dateOfIssue}", options: [], multiline: false },
          { key: "stage", label: "Stage", value: "", options: [], multiline: false },
          { key: "activity", label: "Activity", value: "", options: [], multiline: true },
          {
            key: "issuer",
            label: "Issuer",
            value: "Mahammad Osmanov",
            options: ["Mahammad Osmanov", "Emin Dashdamirov"],
            multiline: false,
          },
        ],
        presets: [
          {
            name: "ITP 5 · 2.5, 2.6",
            values: {
              stage: "2.5, 2.6",
              activity: "Perform underground cable laying partial inspection",
            },
          },
        ],
      },
    };
  }

  private readonly followUpExceptions = new Set<string>();

  async start(): Promise<void> {}
  async stop(): Promise<void> {}

  async call<Method extends FrontendMethod>(
    method: Method,
    ...args: CommandArgs<Method>
  ): Promise<CommandResult<Method>> {
    const [rawParams, onProgress] = args as [
      CommandParams<Method> | undefined,
      ProgressHandler | undefined,
    ];
    const params = (rawParams ?? {}) as Record<string, unknown>;
    await new Promise((resolve) => window.setTimeout(resolve, 30));
    let result: unknown;
    switch (method) {
      case "app/bootstrap":
        result = {
          protocol: 1,
          version: `${__DOCFLOW_VERSION__}-demo`,
          auth: this.auth,
          prefs: this.prefs,
          operations: demoOperationList,
        } satisfies Bootstrap;
        break;
      case "update/check":
        result = { configured: false, available: false };
        break;
      case "update/install":
        result = { ok: true };
        break;
      case "auth/signIn":
        this.auth = {
          signedIn: true,
          allowed: true,
          isAdmin: true,
          session: {
            userId: demoAdmin.id,
            email: demoAdmin.email,
            expiresAt: Date.now() / 1000 + 3600,
          },
          user: demoAdmin,
        };
        result = this.auth;
        break;
      case "auth/signUp":
        result = { ok: true };
        break;
      case "auth/signOut":
        this.auth = signedOut;
        result = this.auth;
        break;
      case "auth/loadMe":
      case "auth/setUsername":
        result = this.auth;
        break;
      case "auth/usernameAvailable":
        result = true;
        break;
      case "auth/listUsers":
        result = [
          demoAdmin,
          {
            ...demoAdmin,
            id: "demo-user-2",
            email: "operator@docflow.local",
            username: "operator",
            display: "operator",
            isAdmin: false,
          },
        ] satisfies AppUser[];
        break;
      case "auth/setFlags":
        result = { ok: true };
        break;
      case "settings/update":
        this.prefs = { ...this.prefs, ...params } as AppPrefs;
        result = this.prefs;
        break;
      case "settings/reset":
        this.prefs = { ...defaultPrefs };
        result = this.prefs;
        break;
      case "settings/followUpExceptions":
        result = { shared: [...this.followUpExceptions].sort(), local: [] };
        break;
      case "settings/changeFollowUpException": {
        const code = String(params.code).trim().toUpperCase();
        if (params.change === "addShared") this.followUpExceptions.add(code);
        if (params.change === "removeShared") this.followUpExceptions.delete(code);
        result = { ok: true };
        break;
      }
      case "settings/params":
        result = this.params;
        break;
      case "settings/saveParams":
        this.params = (params.values as Record<string, unknown>) ?? {};
        result = { ok: true };
        break;
      case "settings/presets":
        result = this.presets[String(params.opId)] ?? [];
        break;
      case "settings/savePreset": {
        const opId = String(params.opId);
        const name = String(params.name);
        const list = this.presets[opId] ?? [];
        const saved: OperationPreset = {
          id: `preset-${list.length + 1}-${name}`,
          name,
          values: (params.values as Record<string, unknown>) ?? {},
        };
        this.presets[opId] = params.replace
          ? [...list.filter((preset) => preset.name !== name), saved]
          : [...list, saved];
        result = saved;
        break;
      }
      case "settings/deletePreset":
        this.presets[String(params.opId)] = (
          this.presets[String(params.opId)] ?? []
        ).filter((preset) => preset.id !== params.presetId);
        result = { ok: true };
        break;
      case "support/diagnostics":
        result = diagnosticsOperation(params, onProgress);
        break;
      case "support/copyDiagnostics":
        result = { ok: true };
        break;
      case "support/activityLog":
        result = {
          fileName: "docflow-activity-log.jsonl",
          mediaType: "application/x-ndjson",
          content: "",
        };
        break;
      case "selfTest/status":
        result = { version: "demo", running: false, report: this.selfTest };
        break;
      case "selfTest/run":
        onProgress?.({ phase: "self_test", done: 0, total: 2, subject: "settings" });
        this.selfTest = {
          schema: 1,
          runId: "demo-run",
          version: "demo",
          os: "demo",
          arch: "demo",
          startedAt: "2026-12-25T00:00:00Z",
          checks: [
            { id: "settings", status: "passed", millis: 12, detail: "operations=9" },
            { id: "excel", status: "skipped", millis: 0, detail: "windows_only" },
          ],
          uploaded: false,
        };
        result = { report: this.selfTest, identityImage: null };
        break;
      case "selfTest/submit":
        if (this.selfTest) this.selfTest = { ...this.selfTest, uploaded: true };
        result = { version: "demo", running: false, report: this.selfTest };
        break;
      case "engine/preview":
        result = previewOperation(this.plans, params, onProgress);
        break;
      case "engine/revise":
        result = reviseOperation(this.plans, params, onProgress);
        break;
      case "engine/apply":
        onProgress?.({ phase: "apply", done: 1, total: 1 });
        result = {
          applied: 1,
          failed: 0,
          journalId: "demo-journal",
          errors: [],
          cloudSynced: true,
        } satisfies OperationResult;
        break;
      case "engine/printQueueLatest":
        result = null;
        break;
      case "engine/printQueueDiscard":
        result = { status: "abandoned" };
        break;
      case "engine/cancel":
        result = { accepted: true };
        break;
      case "engine/reviewScan":
        result = [
          {
            selectionId: "demo-review-item-1",
            path: "/RFI/_review/scan-01.pdf",
            name: "scan-01.pdf",
            code: "RFI-CIV-0064",
            confidence: 0.9,
            targetExists: false,
          },
          {
            selectionId: "demo-review-item-2",
            path: "/RFI/_review/scan-02.pdf",
            name: "scan-02.pdf",
            code: "",
            confidence: 0,
            targetExists: false,
          },
        ] satisfies ReviewItem[];
        break;
      case "engine/reviewPagePreview":
        result = { image: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGP4DwABAQEAsTj2FAAAAABJRU5ErkJggg==" };
        break;
      case "engine/reviewPreview":
        result = {
          planId: "demo-review-plan",
          opId: "rfi.review",
          warnings: [],
          meta: {},
          steps: [
            {
              kind: "move",
              src: "/RFI/_review/scan-01.pdf",
              dst: "/RFI/RFI-CIV-0064/RFI-CIV-0064-R0.pdf",
              noteKey: "note.renamed",
              meta: {},
            },
          ],
        } satisfies Plan;
        break;
      case "engine/undo":
        result = {
          applied: 1,
          failed: 0,
          journalId: "",
          errors: [],
        } satisfies OperationResult;
        break;
      case "rfi/dashboard":
        result = {
          visited: 8,
          partial: false,
          rows: [
            {
              code: "AZE-SUN-INT-QMS-RFI-CIV-0123",
              incomplete: true,
              conflict: true,
              files: [
                { path: "Original.pdf", stage: "original", checked: true, duplicateGroup: 1 },
                { path: "older/Original.pdf", stage: "original", checked: true, duplicateGroup: null },
              ],
            },
            {
              code: "AZE-SUN-INT-QMS-RFI-MEC-0001",
              incomplete: false,
              conflict: false,
              files: [
                { path: "Original.docx", stage: "original", checked: true, duplicateGroup: null },
                { path: "Signed.pdf", stage: "signed", checked: true, duplicateGroup: null },
                { path: "Mail.eml", stage: "mail", checked: true, duplicateGroup: null },
                { path: "Sketch.pdf", stage: "supporting", checked: true, duplicateGroup: 1 },
              ],
            },
          ],
        } satisfies RfiDashboardResult;
        break;
      case "pdf/inspect":
        result = {
          pageCount: 12,
          encrypted: false,
          pages: Array.from({ length: 12 }, (_, index) => ({
            number: index + 1,
            rotation: index === 0 ? 90 : 0,
          })),
          truncated: false,
          selectedCount: params.range ? 4 : null,
          rangeValid: params.range ? true : null,
        };
        break;
      case "rfi/printFind":
        result = printFindOperation(params, onProgress);
        break;
      case "history/list":
        result = {
          online: true,
          rows: [
            {
              when: "2026-08-24T00:00:00Z",
              opId: demoFastCoverOperation.id,
              moves: 4,
              failed: 0,
              journalId: "local-1",
              steps: null,
              cloudId: "cloud-1",
              undone: false,
              undoAvailable: true,
              fromCloud: true,
              userEmail: demoAdmin.email,
            },
            {
              when: "2026-08-23T00:00:00Z",
              opId: demoFastCoverOperation.id,
              moves: 1,
              failed: 0,
              journalId: "remote-only",
              steps: null,
              cloudId: "cloud-2",
              undone: false,
              undoAvailable: false,
              fromCloud: true,
              userEmail: "other@docflow.local",
            },
          ],
        } satisfies HistoryPayload;
        break;
      case "paths/select": {
        const multiple = params.paramName === "files";
        const paths = multiple
          ? [
              "/Users/demo/Documents/first.pdf",
              "/Users/demo/Documents/second.docx",
            ]
          : [
              params.paramName === "workbook"
                ? "/Users/demo/Documents/RFI Log.xlsx"
                : params.opId === "pdf.inspect"
                  ? "/Users/demo/Documents/sample.pdf"
                : "/Users/demo/Documents/DocFlow",
            ];
        result = paths.map((displayPath, index) => ({
          selectionId: `demo-selection-${String(params.paramName)}-${index}`,
          displayPath,
          name: displayPath.split(/[\\/]/).pop() ?? displayPath,
        })) satisfies PathSelection[];
        break;
      }
      case "paths/reveal":
        result = { ok: true };
        break;
      case "recovery/list":
        result = {
          journals: [
            {
              journalId: "demo-recovery-journal",
              disposition: "outcome_unknown",
            },
          ],
          printQueue: {
            queueId: "demo-recovery-queue",
            status: "paused",
            createdAt: "2026-08-24T00:00:00Z",
            updatedAt: "2026-08-24T00:01:00Z",
            counts: { uncertain: 1 },
            resumable: 1,
            fileCount: 1,
          },
        } satisfies RecoveryPayload;
        break;
      case "templates/status":
      case "templates/sync":
        result = {
          online: method === "templates/sync",
          syncing: false,
          lastSyncedAt: 1_793_990_000,
          lastError: method === "templates/sync" ? null : "offline",
          failedCodes: [],
          templates: [
            {
              code: "QM-FRM-001",
              title: "RFI Form",
              discipline: "GEN",
              category: "",
              fileKind: "xlsx",
              version: 3,
              publishedAt: "2026-11-07T08:00:00Z",
              fieldCount: 18,
              cached: true,
            },
            {
              code: "CON-CIV-010",
              title: "Inspection Report for Concrete Pouring and Traceability",
              discipline: "CIV",
              category: "Concrete/Civil",
              fileKind: "xlsx",
              version: 1,
              publishedAt: "2026-11-07T08:00:00Z",
              fieldCount: 0,
              cached: true,
            },
            {
              code: "CON-ELE-004",
              title: "Earthing System Resistance Test Report",
              discipline: "ELE",
              category: "",
              fileKind: "docx",
              version: 2,
              publishedAt: "2026-11-07T08:00:00Z",
              fieldCount: 9,
              cached: false,
            },
          ],
        } satisfies TemplateStatus;
        break;
      case "templates/editable":
        result = {
          canEdit: true,
          templates: [
            {
              templateId: "demo-template",
              code: "RFI-COVER-ELE",
              title: "RFI Cover (ELE)",
              discipline: "ELE",
              category: "",
              fileKind: "docx",
              currentVersion: 1,
              draftVersion: null,
            },
          ],
        };
        break;
      case "templates/blocks":
        result = {
          blocks: [
            { part: "word/document.xml", index: 0, text: "REQUEST FOR INSPECTION (RFI)" },
            { part: "word/document.xml", index: 1, text: "Date: {{dateOfIssue}}" },
            { part: "word/document.xml", index: 2, text: "Item (s) Underground LV cable" },
            { part: "word/document.xml", index: 3, text: "Name: Mahammad Osmanov" },
          ],
        };
        break;
      case "templates/cells":
        result = {
          kind: "docx",
          suggestions: [],
          tables: [
            {
              truncated: false,
              rows: [
                {
                  cells: [
                    { text: "RFI No", colSpan: 1, problem: null },
                    { text: "", colSpan: 1, problem: null },
                  ],
                },
              ],
            },
          ],
        };
        break;
      case "templates/versions":
        result = {
          versions: [
            { versionId: "demo-v3", version: 3, status: "draft", publishedAt: null, note: "" },
            { versionId: "demo-v2", version: 2, status: "published", publishedAt: "2026-11-20T09:00:00Z", note: "" },
            { versionId: "demo-v1", version: 1, status: "retired", publishedAt: "2026-11-01T09:00:00Z", note: "" },
          ],
        };
        break;
      case "templates/openDraft":
      case "templates/create":
        result = this.templateDraft(params);
        break;
      case "templates/suggestFromCopies":
        result = {
          suggestions: [
            {
              anchor: { table: 0, row: 0, cell: 1 },
              label: "RFI No",
              value: "{rfiNo}",
              samples: ["ELE-0049", "ELE-0050"],
              rfi: true,
            },
          ],
        };
        break;
      case "templates/editText":
      case "templates/restoreVersion":
      case "templates/replaceFile":
      case "templates/saveDraft":
        this.advanceDraft(params);
        result = this.templateDraft(params);
        break;
      case "templates/archive":
      case "templates/publish":
        if (method === "templates/archive" && params.templateId !== "demo-template") {
          throw new Error("error.templates.draftChanged");
        }
        this.advanceDraft(params);
        result = await this.call("templates/sync");
        break;
      default:
        throw new Error(`Mock method not implemented: ${String(method)}`);
    }
    return result as CommandResult<Method>;
  }
}
