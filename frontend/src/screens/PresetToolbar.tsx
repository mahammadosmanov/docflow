import {
  LoaderCircle,
  Save,
  Trash2,
} from "lucide-react";
import {
  useCallback,
  useEffect,
  useState,
} from "react";
import {
  Button,
  IconButton,
} from "../components/ui";
import {
  type Strings,
} from "../i18n";
import {
  type Bridge,
} from "../lib/bridge";
import {
  type OperationDef,
  type OperationPreset,
} from "../types";
import {
  humanError,
  isDuplicatePresetError,
} from "../helpers";

type PresetToolbarProps = {
  bridge: Bridge;
  operation: OperationDef;
  values: Record<string, unknown>;
  s: Strings;
  onApply: (preset: OperationPreset) => void;
  onError: (message: string) => void;
};

export function presetCapableValues(
  operation: OperationDef,
  values: Record<string, unknown>,
): Record<string, unknown> {
  const allowed = new Set(
    operation.schema
      .filter(
        (param) =>
          param.remember !== false &&
          (param.kind === "bool" ||
            param.kind === "choice" ||
            param.kind === "int" ||
            (!operation.supportsPresets && isPathParam(param))),
      )
      .map((param) => param.name),
  );
  return Object.fromEntries(
    Object.entries(values).filter(
      ([name, value]) => allowed.has(name) && value !== null && value !== undefined,
    ),
  );
}

const isPathParam = (param: OperationDef["schema"][number]) =>
  param.kind === "folder" || param.kind === "file";

export const hasProfileValues = (operation: OperationDef) =>
  operation.supportsPresets ||
  operation.schema.some((param) => param.remember !== false && isPathParam(param));

/**
 * Form values for a profile. A folder the profile does not hold is cleared, so the
 * previous site's folder can never stay behind under the new profile's name.
 */
export function profileFormValues(
  operation: OperationDef,
  preset: OperationPreset,
): Record<string, unknown> {
  const cleared = operation.supportsPresets
    ? []
    : operation.schema
        .filter((param) => param.remember !== false && isPathParam(param))
        .map((param) => [param.name, null]);
  return {
    ...Object.fromEntries(cleared),
    ...presetCapableValues(operation, preset.values),
  };
}

export function presetCommandError(error: unknown, s: Strings): string {
  if (
    error &&
    typeof error === "object" &&
    "code" in error &&
    error.code === "settings_write_failed"
  ) {
    return s.t("error.preset.write");
  }
  return humanError(error, s);
}

export function PresetToolbar({
  bridge,
  operation,
  values,
  s,
  onApply,
  onError,
}: PresetToolbarProps) {
  const [presets, setPresets] = useState<OperationPreset[]>([]);
  const [selectedId, setSelectedId] = useState("");
  const [name, setName] = useState("");
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");

  const loadPresets = useCallback(async () => {
    setLoading(true);
    try {
      const next = await bridge.call("settings/presets", {
        opId: operation.id,
      });
      setPresets(next);
      return next;
    } catch (reason) {
      onError(presetCommandError(reason, s));
      return null;
    } finally {
      setLoading(false);
    }
  }, [bridge, onError, operation.id, s]);

  useEffect(() => {
    void loadPresets();
  }, [loadPresets]);

  const selected = presets.find((preset) => preset.id === selectedId);
  const applyPreset = async () => {
    if (!selected || busy) return;
    setStatus("");
    onError("");
    let preset: OperationPreset | undefined = selected;
    if (!operation.supportsPresets) {
      // Folder selections expire, so take fresh ones at the moment of use.
      setBusy(true);
      const next = await loadPresets();
      setBusy(false);
      preset = next?.find((item) => item.id === selected.id);
      if (!preset) return;
    }
    onApply({ ...preset, values: profileFormValues(operation, preset) });
    const missing = operation.schema
      .filter((param) => preset.unavailable?.includes(param.name))
      .map((param) => s.t(param.labelKey));
    if (missing.length > 0) {
      onError(s.t("preset.unavailable", { names: missing.join(", ") }));
    } else if (!operation.supportsPresets) {
      setStatus(s.t("preset.applied", { name: preset.name }));
    }
  };
  const savePreset = async () => {
    const trimmedName = name.trim();
    if (!trimmedName || busy) return;
    setBusy(true);
    setStatus("");
    onError("");
    try {
      const presetValues = presetCapableValues(operation, values);
      let saved: OperationPreset;
      try {
        saved = await bridge.call("settings/savePreset", {
          opId: operation.id,
          name: trimmedName,
          values: presetValues,
        });
      } catch (reason) {
        if (
          !isDuplicatePresetError(reason) ||
          !window.confirm(s.t("preset.confirm.replace", { name: trimmedName }))
        ) {
          throw reason;
        }
        saved = await bridge.call("settings/savePreset", {
          opId: operation.id,
          name: trimmedName,
          values: presetValues,
          replace: true,
        });
      }
      const next = await loadPresets();
      if (next) {
        setSelectedId(saved.id);
        setName("");
        setStatus(s.t("preset.saved", { name: saved.name }));
      }
    } catch (reason) {
      onError(presetCommandError(reason, s));
    } finally {
      setBusy(false);
    }
  };
  const deletePreset = async () => {
    if (
      !selected ||
      busy ||
      !window.confirm(s.t("preset.confirm.delete", { name: selected.name }))
    ) {
      return;
    }
    setBusy(true);
    setStatus("");
    onError("");
    try {
      await bridge.call("settings/deletePreset", {
        opId: operation.id,
        presetId: selected.id,
      });
      const deletedName = selected.name;
      const next = await loadPresets();
      if (next) {
        setSelectedId("");
        setStatus(s.t("preset.deleted", { name: deletedName }));
      }
    } catch (reason) {
      onError(presetCommandError(reason, s));
    } finally {
      setBusy(false);
    }
  };

  return (
    <details
      className="preset-toolbar"
      open={operation.supportsPresets || presets.length > 0}
    >
      <summary className="preset-toolbar-heading">
        <h3>{s.t("preset.title")}</h3>
        {!loading && presets.length === 0 && (
          <small>
            {s.t(operation.supportsPresets ? "preset.empty" : "preset.emptyFolders")}
          </small>
        )}
      </summary>
      <div className="preset-toolbar-row">
        <select
          aria-label={s.t("preset.select")}
          value={selectedId}
          disabled={loading || busy}
          onChange={(event) => setSelectedId(event.target.value)}
        >
          <option value="">{s.t("preset.select.placeholder")}</option>
          {presets.map((preset) => (
            <option key={preset.id} value={preset.id}>
              {preset.name}
            </option>
          ))}
        </select>
        <Button
          variant="secondary"
          disabled={!selected || busy}
          onClick={() => void applyPreset()}
        >
          {s.t("preset.apply")}
        </Button>
        <IconButton
          label={s.t("preset.delete")}
          disabled={!selected || busy}
          onClick={() => void deletePreset()}
        >
          <Trash2 />
        </IconButton>
        <input
          type="text"
          aria-label={s.t("preset.name")}
          placeholder={s.t("preset.name")}
          value={name}
          disabled={busy}
          onChange={(event) => setName(event.target.value)}
          onKeyDown={(event) => {
            if (event.key !== "Enter" || event.ctrlKey || event.metaKey) return;
            event.preventDefault();
            void savePreset();
          }}
        />
        <IconButton
          label={s.t("preset.save")}
          disabled={!name.trim() || busy}
          onClick={() => void savePreset()}
        >
          {busy ? <LoaderCircle className="spin" /> : <Save />}
        </IconButton>
      </div>
      {status && <small role="status">{status}</small>}
    </details>
  );
}
