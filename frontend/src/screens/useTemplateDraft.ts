import { useEffect, useState } from "react";
import { humanError } from "../helpers";
import type { Strings } from "../i18n";
import type { Bridge } from "../lib/bridge";
import { withDisciplinePrefix } from "../lib/templateDiscipline";
import type { AnchorCheck, TemplateDraft, TemplateFieldMap, TemplateReplacementResolution } from "../types";

type Edits = Pick<TemplateDraft, "code" | "title" | "discipline" | "category"> & {
  map: TemplateFieldMap;
  optionText: Record<string, string>;
  resolutions: TemplateReplacementResolution[];
};

function loadDraft(draft: TemplateDraft, saved = false) {
  const { code, title, discipline, category, fieldMap: map } = draft;
  const edits: Edits = {
    code, title, discipline, category, map, resolutions: [],
    optionText: Object.fromEntries(map.fields.map((field) => [field.key, field.options.join("\n")])),
  };
  return { draft, edits, saved, presetIndex: 0 };
}

const lines = (text: string) =>
  text
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);

export function useTemplateDraft(initial: TemplateDraft, bridge: Bridge, s: Strings) {
  const [state, setState] = useState(() => loadDraft(initial));
  const { draft, edits, saved, presetIndex } = state;
  const { code, title, discipline, category, map, optionText, resolutions } = edits;
  const [busy, setBusy] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const dirty = code !== draft.code || title !== draft.title || category !== draft.category ||
    discipline !== draft.discipline || resolutions.length > 0 || map !== draft.fieldMap ||
    map.fields.some((field) => optionText[field.key] !== field.options.join("\n"));

  const load = (next: TemplateDraft) => setState(loadDraft(next));
  const acceptSave = (next: TemplateDraft) => setState(loadDraft(next, true));
  const edit = (change: Partial<Edits> | ((current: Edits) => Partial<Edits>)) =>
    setState((current) => {
      const patch = typeof change === "function" ? change(current.edits) : change;
      return { ...current, saved: false, edits: { ...current.edits, ...patch } };
    });
  const setDiscipline = (next: string) => edit({
    discipline: next,
    code: withDisciplinePrefix(code, next),
    title: withDisciplinePrefix(title, next),
  });
  const setMap = (update: (current: TemplateFieldMap) => TemplateFieldMap) =>
    edit((current) => ({ map: update(current.map) }));
  const setPresetIndex = (index: number) => setState((current) => ({ ...current, presetIndex: index }));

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
    setState((current) => ({ ...current, saved: false }));
    try {
      await action();
    } catch (reason) {
      setError(humanError(reason, s));
    } finally {
      setBusy(false);
    }
  };

  const save = async () => {
    setSaving(true);
    try {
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
      acceptSave(next);
      return next;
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
    edit((current) => ({
      resolutions: [...current.resolutions.filter((item) => item.key !== key), { key, action }],
    }));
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
  const markCell = (field: TemplateFieldMap["fields"][number]) => {
    setMap((current) => ({ ...current, fields: [...current.fields, field] }));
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

  return {
    draft, edits, dirty, busy, saving, saved, error,
    load, acceptSave, run, save, setBusy, edit, setDiscipline,
    checks, unresolved, fieldLabel, moveCheck, settle, removeField, updateField, markCell, toggleSheet,
    preset, presetIndex, setPresetIndex, setPresets, uniqueName,
  };
}