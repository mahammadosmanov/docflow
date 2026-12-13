import { keyed } from "../lib/keyed";
import { Copy, FileUp, History, Plus, Save, Send, Trash2 } from "lucide-react";
import { type Ref, useEffect, useImperativeHandle, useState } from "react";
import { Button, Header } from "../components/ui";
import { Notice } from "../components/feedback";
import { type Strings } from "../i18n";
import { type Bridge } from "../lib/bridge";
import { humanError } from "../helpers";
import { Modal } from "../components/Modal";
import { TEMPLATE_DISCIPLINES, withDisciplinePrefix } from "../lib/templateDiscipline";
import { TemplateCompute } from "./TemplateCompute";
import { TemplateCells, cellLocation } from "./TemplateCells";
import { TemplateDocument } from "./TemplateDocument";
import {
  type AnchorCheck,
  type TemplateDraft,
  type TemplateFieldMap,
  type TemplateReplacementResolution,
  type TemplateStatus,
  type VersionSummary,
} from "../types";

/** RFI Log values a starting value can use, shown as help. */
const LOG_TOKENS = [
  "rfiNo",
  "itpNo",
  "itemNo",
  "description",
  "forms",
  "tagNo",
  "area",
  "location",
  "dateOfIssue",
  "inspectionDate",
  "startTime",
  "azfenType",
  "intecType",
  "subcontractor",
  "today",
];

/** Concrete Specimen Test Follow-Up values (one line per batch in a repeating row). */
const FOLLOW_UP_TOKENS = [
  "fuBatchTicket",
  "fuTruck",
  "fuConcreteClass",
  "fuSupplier",
  "fuBatchTime",
  "fuStartTime",
  "fuEndTime",
  "fuQuantity",
  "fuTotalQuantity",
  "fuPlantSlump",
  "fuInSituSlump",
  "fuPlantTemp",
  "fuInSituTemp",
  "fuSamples",
  "fuDrawing",
  "fuPourDate",
  "fuBatchNo",
  "fuBatchCount",
];

const lines = (text: string) =>
  text
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);

export type LeaveGuard = (go: () => void) => void;

/** Edits one template draft. Only Rust writes it; publishing shares it with everyone. */
export function TemplateEditor({
  bridge,
  s,
  draft: initial,
  leaveGuard,
  onClose,
}: {
  bridge: Bridge;
  s: Strings;
  draft: TemplateDraft;
  leaveGuard?: Ref<LeaveGuard>;
  onClose: (status: TemplateStatus | null) => void;
}) {
  const [draft, setDraft] = useState(initial);
  const [code, setCode] = useState(initial.code);
  const [title, setTitle] = useState(initial.title);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [discipline, setDiscipline] = useState(initial.discipline);
  const [category, setCategory] = useState(initial.category);
  const [map, setMap] = useState<TemplateFieldMap>(initial.fieldMap);
  const [optionText, setOptionText] = useState<Record<string, string>>(() =>
    Object.fromEntries(
      initial.fieldMap.fields.map((field) => [field.key, field.options.join("\n")]),
    ),
  );
  const [presetIndex, setPresetIndex] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);
  const [saving, setSaving] = useState(false);
  const [resolutions, setResolutions] = useState<TemplateReplacementResolution[]>([]);
  const [versions, setVersions] = useState<VersionSummary[] | null>(null);
  const [versionsOpen, setVersionsOpen] = useState(false);
  const dirty = code !== draft.code || title !== draft.title || category !== draft.category ||
    discipline !== draft.discipline || resolutions.length > 0 || map !== draft.fieldMap ||
    map.fields.some((field) => optionText[field.key] !== field.options.join("\n"));

  const [pendingLeave, setPendingLeave] = useState<(() => void) | null>(null);
  const requestLeave: LeaveGuard = (go) => {
    if (busy || pendingLeave || versionsOpen || confirmDelete) return;
    if (dirty) setPendingLeave(() => go);
    else go();
  };
  useImperativeHandle(leaveGuard, () => requestLeave);

  const load = (next: TemplateDraft) => {
    setDraft(next);
    setPresetIndex(0);
    setResolutions([]);
    setCode(next.code);
    setTitle(next.title);
    setDiscipline(next.discipline);
    setCategory(next.category);
    setMap(next.fieldMap);
    setOptionText(
      Object.fromEntries(
        next.fieldMap.fields.map((field) => [field.key, field.options.join("\n")]),
      ),
    );
  };

  const currentMap = (): TemplateFieldMap => ({
    ...map,
    fields: map.fields.map((field) => ({
      ...field,
      options: lines(optionText[field.key] ?? ""),
    })),
    presets: map.presets.map((preset) => ({
      name: preset.name.trim(),
      values: Object.fromEntries(
        Object.entries(preset.values).filter(([, value]) => value !== ""),
      ),
    })),
  });

  const run = async (action: () => Promise<unknown>) => {
    setBusy(true);
    setError("");
    setSaved(false);
    try {
      await action();
    } catch (reason) {
      setError(humanError(reason, s));
    } finally {
      setBusy(false);
    }
  };

  const writeDraft = async () => {
    const next = await bridge.call("templates/saveDraft", {
      versionId: draft.versionId,
      revision: draft.revision,
      code: code.trim(),
      title: title.trim(),
      discipline: discipline.trim().toUpperCase(),
      category: category.trim(),
      fieldMap: currentMap(),
      fileSha256: draft.fileSha256,
      replacementResolutions: resolutions,
    });
    load(next);
    setSaved(true);
    return next;
  };

  const save = async () => {
    setSaving(true);
    try {
      return await writeDraft();
    } finally {
      setSaving(false);
    }
  };

  useEffect(() => {
    const shortcut = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || event.altKey || event.shiftKey ||
        !(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== "s") return;
      event.preventDefault();
      if (event.repeat || busy || !dirty || document.querySelector('[aria-modal="true"]')) return;
      void run(save);
    };
    document.addEventListener("keydown", shortcut);
    return () => document.removeEventListener("keydown", shortcut);
  });

  const updateField = (index: number, patch: Partial<TemplateFieldMap["fields"][number]>) =>
    setMap((current) => ({
      ...current,
      fields: current.fields.map((field, at) => (at === index ? { ...field, ...patch } : field)),
    }));

  const checks = draft.checks ?? [];
  const unresolved = checks.filter(
    (check) => check.status !== "found" && !resolutions.some((resolution) => resolution.key === check.key),
  );
  const settle = (key: string, action: TemplateReplacementResolution["action"]) => {
    setResolutions((current) => [...current.filter((item) => item.key !== key), { key, action }]);
    setSaved(false);
  };
  const removeField = (key: string) => {
    if (checks.some((check) => check.key === key && check.status !== "found")) settle(key, "remove");
    setMap((current) => ({
      ...current,
      fields: current.fields.filter((field) => field.key !== key),
      presets: current.presets.map((preset) => {
        const { [key]: _removed, ...values } = preset.values;
        return { ...preset, values };
      }),
    }));
    setSaved(false);
  };

  const toggleSheet = (name: string, optional: boolean) =>
    setMap((current) => {
      const rest = (current.optionalSheets ?? []).filter((item) => item !== name);
      return { ...current, optionalSheets: optional ? [...rest, name] : rest };
    });
  const fieldLabel = (key: string) => {
    const field = map.fields.find((item) => item.key === key);
    return field?.label || key;
  };
  const moveCheck = (check: AnchorCheck) => {
    if (!check.movedTo) return;
    const anchor = check.movedTo;
    setMap((current) => ({
      ...current,
      fields: current.fields.map((field) => (field.key === check.key ? { ...field, anchor } : field)),
    }));
    settle(check.key, "move");
  };
  const openVersions = () =>
    void run(async () => {
      const result = await bridge.call("templates/versions", { code: draft.code });
      setVersions(result.versions);
      setVersionsOpen(true);
    });
  const restoreVersion = (versionId: string) =>
    void run(async () => {
      const next = await bridge.call("templates/restoreVersion", {
        code: draft.code, versionId, draftVersionId: draft.versionId, revision: draft.revision,
      });
      load(next);
      setVersionsOpen(false);
    });

  const markCell = (field: TemplateFieldMap["fields"][number]) => {
    setMap((current) => ({ ...current, fields: [...current.fields, field] }));
    setSaved(false);
  };

  const preset = map.presets[presetIndex];
  const setPresets = (presets: TemplateFieldMap["presets"], index: number) => {
    setMap((current) => ({ ...current, presets }));
    setPresetIndex(Math.max(0, Math.min(index, presets.length - 1)));
  };
  const uniqueName = (base: string) => {
    const names = new Set(map.presets.map((item) => item.name.toLowerCase()));
    let name = base;
    for (let n = 2; names.has(name.toLowerCase()); n += 1) name = `${base} ${n}`;
    return name;
  };

  return (
    <div className="screen">
      <Header
        title={s.t("templates.editor.title", { code: draft.code })}
        onBack={() => requestLeave(() => onClose(null))}
        backLabel={s.t("action.back")}
      />
      <main className="pane template-editor" aria-busy={busy}>
        <fieldset className="template-controls" disabled={busy}>
        <div className="page-heading compact-heading">
          <div>
            <h1>{code || draft.code}</h1>
            <p>{s.t("templates.editor.draftOf", { version: draft.version })}</p>
          </div>
        </div>

        <section className="content-card template-editor-section">
          <div className="template-editor-grid">
            <label className="field">
              <span>{s.t("templates.editor.discipline")}</span>
              <select
                value={discipline}
                onChange={(event) => {
                  const next = event.target.value;
                  setDiscipline(next);
                  setCode((value) => withDisciplinePrefix(value, next));
                  setTitle((value) => withDisciplinePrefix(value, next));
                }}
              >
                {!TEMPLATE_DISCIPLINES.includes(
                  discipline as (typeof TEMPLATE_DISCIPLINES)[number],
                ) && <option value={discipline}>{discipline}</option>}
                {TEMPLATE_DISCIPLINES.map((item) => (
                  <option key={item} value={item}>
                    {item}
                  </option>
                ))}
              </select>
            </label>
            <label className="field">
              <span>{s.t("templates.editor.category")}</span>
              <input
                value={category}
                placeholder="Concrete/Civil"
                maxLength={122}
                onChange={(event) => setCategory(event.target.value)}
              />
              <small>{s.t("templates.editor.category.help")}</small>
            </label>
            <label className="field">
              <span>{s.t("templates.editor.code")}</span>
              <input value={code} maxLength={64} onChange={(event) => setCode(event.target.value)} />
            </label>
            <label className="field">
              <span>{s.t("templates.editor.name")}</span>
              <input value={title} onChange={(event) => setTitle(event.target.value)} />
            </label>
            <label className="field">
              <span>{s.t("templates.editor.fileName")}</span>
              <input
                value={map.fileName}
                onChange={(event) => setMap({ ...map, fileName: event.target.value })}
              />
              <small>{s.t("templates.editor.fileName.help")}</small>
            </label>
          </div>
          <div className="template-editor-actions">
            <Button
              variant="secondary"
              icon={<FileUp />}
              disabled={busy || dirty || checks.some((check) => check.status !== "found")}
              onClick={() =>
                void run(async () => {
                  const next = await bridge.call("templates/replaceFile", {
                    versionId: draft.versionId,
                    revision: draft.revision,
                  });
                  if (next) load(next);
                })
              }
            >
              {s.t("templates.editor.replaceFile")}
            </Button>
            <Button variant="secondary" icon={<History />} disabled={busy || dirty} onClick={openVersions}>
              {s.t("templates.versions.open")}
            </Button>
            <Button variant="secondary" icon={<Save />} aria-keyshortcuts="Control+S Meta+S" disabled={busy} onClick={() => void run(save)}>
              {s.t(saving ? "templates.editor.saving" : "templates.editor.save")}
            </Button>
            <Button
              icon={<Send />}
              disabled={busy || unresolved.length > 0}
              onClick={() =>
                void run(async () => {
                  const next = await save();
                  onClose(await bridge.call("templates/publish", { versionId: next.versionId, revision: next.revision }));
                })
              }
            >
              {s.t("templates.editor.publish")}
            </Button>
            <Button
              variant="danger"
              icon={<Trash2 />}
              disabled={busy}
              onClick={() => setConfirmDelete(true)}
            >
              {s.t("templates.editor.delete")}
            </Button>
          </div>
          {unresolved.length > 0 && (
            <Notice kind="info">{s.t("templates.check.blocked")}</Notice>
          )}
          {dirty && !saving && <Notice kind="info">{s.t("templates.editor.unsaved")}</Notice>}
          {saved && !dirty && <Notice kind="info">{s.t("templates.editor.saved")}</Notice>}
          {error && <Notice kind="error">{error}</Notice>}
        </section>

        {(unresolved.length > 0 || checks.some((item) => item.status === "found")) && (
          <section className="content-card template-editor-section">
            <h2>{s.t("templates.check.title")}</h2>
            <p className="muted">{s.t("templates.check.help")}</p>
            {checks.some((item) => item.status === "found") && (
              <p className="muted">
                {s.t("templates.check.found", {
                  count: checks.filter((item) => item.status === "found").length,
                })}
              </p>
            )}
            {unresolved.map((check) => (
              <div className="template-field" key={check.key}>
                <p>
                  {check.status === "moved" && check.movedTo
                    ? s.t("templates.check.moved", {
                        label: fieldLabel(check.key),
                        where: cellLocation(s, check.movedTo),
                      })
                    : s.t("templates.check.missing", { label: fieldLabel(check.key) })}
                </p>
                <div className="template-editor-actions">
                  {check.status === "moved" && check.movedTo && (
                    <Button onClick={() => moveCheck(check)}>{s.t("templates.check.move")}</Button>
                  )}
                  <Button variant="secondary" onClick={() => settle(check.key, "keep")}>
                    {s.t("templates.check.keep")}
                  </Button>
                  <Button
                    variant="ghost"
                    icon={<Trash2 />}
                    onClick={() => removeField(check.key)}
                  >
                    {s.t("templates.editor.removeField")}
                  </Button>
                </div>
              </div>
            ))}
          </section>
        )}

        <TemplateDocument
          key={`text-${draft.fileSha256}`}
          bridge={bridge}
          s={s}
          draft={draft}
          fields={map.fields}
          beforeEdit={save}
          onWriting={setBusy}
          onEdited={(next) => {
            load(next);
            setSaved(true);
          }}
        />

        <TemplateCells
          key={`cells-${draft.fileSha256}`}
          bridge={bridge}
          s={s}
          versionId={draft.versionId}
          fields={map.fields}
          onMark={markCell}
          onRemove={removeField}
          optionalSheets={map.optionalSheets ?? []}
          onToggleSheet={toggleSheet}
        />

        <section className="content-card template-editor-section">
          <h2>{s.t("templates.editor.fields")}</h2>
          <p className="muted">
            {s.t("templates.editor.fields.help", {
              tokens: LOG_TOKENS.map((token) => `{${token}}`).join(" "),
            })}
          </p>
          <p className="muted">
            {s.t("templates.editor.fields.followUpHelp", {
              tokens: FOLLOW_UP_TOKENS.map((token) => `{${token}}`).join(" "),
            })}
          </p>
          {map.fields.length === 0 && (
            <p className="muted">{s.t("templates.editor.noFields")}</p>
          )}
          {map.fields.map((field, index) => {
            const inFile = field.anchor !== undefined || draft.placeholders.includes(field.key);
            return (
              <div className="template-field" key={field.key}>
                <div className="template-field-head">
                  {field.anchor ? (
                    <>
                      <strong>{cellLocation(s, field.anchor)}</strong>
                      <Button
                        variant="ghost"
                        icon={<Trash2 />}
                        onClick={() => removeField(field.key)}
                      >
                        {s.t("templates.editor.removeField")}
                      </Button>
                    </>
                  ) : (
                    <code>{`{{${field.key}}}`}</code>
                  )}
                  {!inFile && (
                    <>
                      <span className="status-label warning">
                        {s.t("templates.editor.notInFile")}
                      </span>
                      <Button
                        variant="ghost"
                        icon={<Trash2 />}
                        onClick={() => removeField(field.key)}
                      >
                        {s.t("templates.editor.removeField")}
                      </Button>
                    </>
                  )}
                </div>
                <div className="template-editor-grid">
                  <label className="field">
                    <span>{s.t("templates.editor.label")}</span>
                    <input
                      value={field.label}
                      onChange={(event) => updateField(index, { label: event.target.value })}
                    />
                  </label>
                  <label className="field" htmlFor={`template-field-value-${index}`}>
                    <span>{s.t("templates.editor.value")}</span>
                    {field.multiline ? (
                      <textarea
                        id={`template-field-value-${index}`}
                        rows={3}
                        value={field.value}
                        onChange={(event) => updateField(index, { value: event.target.value })}
                      />
                    ) : (
                      <input
                        id={`template-field-value-${index}`}
                        value={field.value}
                        onChange={(event) => updateField(index, { value: event.target.value })}
                      />
                    )}
                  </label>
                  <label className="field">
                    <span>{s.t("templates.editor.type")}</span>
                    <select
                      value={field.kind ?? "text"}
                      onChange={(event) => {
                        const kind = event.target.value as NonNullable<TemplateFieldMap["fields"][number]["kind"]>;
                        if (kind !== "text") {
                          setOptionText({ ...optionText, [field.key]: "" });
                        }
                        updateField(
                          index,
                          kind === "text"
                            ? { kind, format: "", compute: undefined }
                            : {
                                kind,
                                format: "",
                                multiline: false,
                                value: kind === "computed" ? "" : field.value,
                                compute:
                                  kind === "computed"
                                    ? (field.compute ?? { op: "sum", inputs: [] })
                                    : undefined,
                              },
                        );
                      }}
                    >
                      {(["text", "number", "date", "time", "checkbox", "computed"] as const).map((kind) => (
                        <option key={kind} value={kind}>
                          {s.t(`templates.editor.type.${kind}`)}
                        </option>
                      ))}
                    </select>
                  </label>
                  {(field.kind === "date" || field.kind === "checkbox") && (
                    <label className="field">
                      <span>{s.t("templates.editor.format")}</span>
                      <input
                        value={field.format ?? ""}
                        placeholder={field.kind === "date" ? "dd.MM.yyyy" : "☒|☐"}
                        onChange={(event) => updateField(index, { format: event.target.value })}
                      />
                      <small>{s.t(`templates.editor.format.${field.kind}`)}</small>
                    </label>
                  )}
                  {(field.kind ?? "text") === "text" && (
                    <label className="field">
                      <span>{s.t("templates.editor.options")}</span>
                      <textarea
                        rows={2}
                        value={optionText[field.key] ?? ""}
                        onChange={(event) =>
                          setOptionText({ ...optionText, [field.key]: event.target.value })
                        }
                      />
                    </label>
                  )}
                </div>
                {field.kind === "computed" && (
                  <TemplateCompute
                    s={s}
                    field={field}
                    others={map.fields.filter(
                      (other) => other.key !== field.key && other.kind !== "computed",
                    )}
                    onChange={(compute) => updateField(index, { compute })}
                  />
                )}
                {(field.kind ?? "text") === "text" && (
                  <label className="toggle-inline">
                    <input
                      type="checkbox"
                      checked={field.multiline}
                      onChange={(event) => updateField(index, { multiline: event.target.checked })}
                    />
                    {s.t("templates.editor.multiline")}
                  </label>
                )}
              </div>
            );
          })}
        </section>

        <section className="content-card template-editor-section">
          <h2>{s.t("templates.editor.presets")}</h2>
          <p className="muted">{s.t("templates.editor.presets.help")}</p>
          <div className="category-filter-chips">
            {keyed(map.presets, (item) => [item.name]).map(({ item, key }, index) => (
              <button
                key={key}
                type="button"
                className={`category-chip ${index === presetIndex ? "active" : ""}`}
                aria-pressed={index === presetIndex}
                onClick={() => setPresetIndex(index)}
              >
                {item.name || "—"}
              </button>
            ))}
            <Button
              variant="ghost"
              icon={<Plus />}
              onClick={() =>
                setPresets(
                  [...map.presets, { name: uniqueName(s.t("templates.editor.newPreset")), values: {} }],
                  map.presets.length,
                )
              }
            >
              {s.t("templates.editor.addPreset")}
            </Button>
          </div>
          {preset && (
            <div className="template-preset">
              <div className="template-editor-grid">
                <label className="field">
                  <span>{s.t("templates.editor.presetName")}</span>
                  <input
                    value={preset.name}
                    onChange={(event) =>
                      setPresets(
                        map.presets.map((item, index) =>
                          index === presetIndex ? { ...item, name: event.target.value } : item,
                        ),
                        presetIndex,
                      )
                    }
                  />
                </label>
              </div>
              <div className="template-editor-actions">
                <Button
                  variant="ghost"
                  icon={<Copy />}
                  onClick={() =>
                    setPresets(
                      [...map.presets, { name: uniqueName(preset.name), values: { ...preset.values } }],
                      map.presets.length,
                    )
                  }
                >
                  {s.t("templates.editor.duplicatePreset")}
                </Button>
                <Button
                  variant="danger"
                  icon={<Trash2 />}
                  onClick={() =>
                    setPresets(
                      map.presets.filter((_, index) => index !== presetIndex),
                      presetIndex - 1,
                    )
                  }
                >
                  {s.t("templates.editor.deletePreset")}
                </Button>
              </div>
              <div className="template-editor-grid">
                {map.fields.map((field) => (
                  <label className="field" key={field.key}>
                    <span>{field.label || field.key}</span>
                    <textarea
                      rows={field.multiline ? 3 : 1}
                      placeholder={s.t("templates.editor.unchanged")}
                      value={preset.values[field.key] ?? ""}
                      onChange={(event) =>
                        setPresets(
                          map.presets.map((item, index) =>
                            index === presetIndex
                              ? { ...item, values: { ...item.values, [field.key]: event.target.value } }
                              : item,
                          ),
                          presetIndex,
                        )
                      }
                    />
                  </label>
                ))}
              </div>
            </div>
          )}
        </section>
        </fieldset>
      </main>
      {pendingLeave && (
        <Modal title={s.t("templates.editor.unsaved")} closeLabel={s.t("action.cancel")} onClose={() => setPendingLeave(null)}>
          <div className="template-editor-actions">
            <Button variant="secondary" onClick={() => setPendingLeave(null)}>{s.t("action.cancel")}</Button>
            <Button variant="danger" onClick={() => {
              setPendingLeave(null);
              pendingLeave();
            }}>{s.t("templates.editor.discard")}</Button>
          </div>
        </Modal>
      )}
      {versionsOpen && versions && (
        <Modal
          title={s.t("templates.versions.title", { code: draft.code })}
          closeLabel={s.t("action.cancel")}
          onClose={() => setVersionsOpen(false)}
        >
          <div className="template-new">
            {versions[0]?.status === "draft" && (
              <p className="muted">{s.t("templates.versions.replaceWarning")}</p>
            )}
            {versions.map((item) => (
              <div className="template-field-head" key={item.versionId}>
                <strong>{s.t("templates.versions.version", { version: item.version })}</strong>
                <span className="status-label">{s.t(`templates.versions.status.${item.status}`)}</span>
                {item.publishedAt && (
                  <span className="muted">{new Date(item.publishedAt).toLocaleDateString()}</span>
                )}
                {item.status !== "draft" && (
                  <Button
                    variant="secondary"
                    disabled={busy}
                    onClick={() => restoreVersion(item.versionId)}
                  >
                    {s.t("templates.versions.restore")}
                  </Button>
                )}
              </div>
            ))}
          </div>
        </Modal>
      )}
      {confirmDelete && (
        <Modal
          title={s.t("templates.editor.delete.title", { code: draft.code })}
          closeLabel={s.t("action.cancel")}
          onClose={() => setConfirmDelete(false)}
        >
          <div className="template-new">
            <p>{s.t("templates.editor.delete.help")}</p>
            <div className="template-editor-actions">
              <Button variant="secondary" onClick={() => setConfirmDelete(false)}>
                {s.t("action.cancel")}
              </Button>
              <Button
                variant="danger"
                icon={<Trash2 />}
                disabled={busy}
                onClick={() =>
                  void run(async () => {
                    setConfirmDelete(false);
                    const { templateId, versionId, revision } = draft;
                    onClose(await bridge.call("templates/archive", { templateId, versionId, revision }));
                  })
                }
              >
                {s.t("templates.editor.delete")}
              </Button>
            </div>
          </div>
        </Modal>
      )}
    </div>
  );
}
