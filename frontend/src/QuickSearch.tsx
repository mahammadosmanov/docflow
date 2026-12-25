import { useCallback, useEffect, useLayoutEffect, useMemo, useState } from "react";

import { CommandPalette, type PaletteItem } from "./components/CommandPalette";
import { type Route, SETTINGS_SECTIONS, type SettingsSection } from "./helpers";
import type { Strings } from "./i18n";
import type { Bridge } from "./lib/bridge";
import type { OperationDef, TemplateSummary } from "./types";

/** Ctrl/Cmd+K: opens an operation, page, template or settings group. It never runs anything. */
export function QuickSearch({
  open,
  onOpenChange,
  bridge,
  operations,
  isAdmin,
  s,
  blocked,
  navigate,
  onGenerate,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  bridge: Bridge;
  operations: OperationDef[];
  isAdmin: boolean;
  s: Strings;
  /** True while a preview or apply runs, when navigation is locked. */
  blocked: () => boolean;
  navigate: (route: Route) => void;
  onGenerate: (code: string, codes: string[]) => void;
}) {
  const [templates, setTemplates] = useState<TemplateSummary[]>([]);
  const close = useCallback(() => onOpenChange(false), [onOpenChange]);

  // Attach with the paint: a passive effect would miss a key pressed right after it.
  useLayoutEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || event.altKey || event.shiftKey) return;
      if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== "k") return;
      event.preventDefault();
      // Another dialog owns the keyboard until it closes.
      if (blocked() || document.querySelector('[aria-modal="true"]')) return;
      onOpenChange(true);
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [blocked, onOpenChange]);

  useEffect(() => {
    if (!open) return;
    let active = true;
    bridge
      .call("templates/status")
      .then((status) => {
        if (active) setTemplates(status.templates.filter((template) => template.cached));
      })
      .catch(() => {
        // Search still works without templates; the Templates page reports the failure.
      });
    return () => {
      active = false;
    };
  }, [bridge, open]);

  const items = useMemo<PaletteItem[]>(() => {
    const pages: [string, string, Route][] = [
      ["home", "home.title", { name: "home" }],
      ["rfiDashboard", "nav.rfiDashboard", { name: "rfiDashboard" }],
      ["templates", "templates.title", { name: "templates" }],
      ["history", "action.history", { name: "history" }],
      ["recovery", "recovery.title", { name: "recovery" }],
      ["settings", "prefs.title", { name: "settings", back: "home" }],
    ];
    if (isAdmin) pages.push(["admin", "action.admin", { name: "admin" }]);
    const codes = templates.map((template) => template.code);
    return [
      ...operations.map((operation) => ({
        id: `operation:${operation.id}`,
        group: s.t("ops.heading"),
        label: s.t(operation.titleKey),
        keywords: s.t(operation.descriptionKey),
        run: () => navigate({ name: "operation", operation }),
      })),
      ...pages.map(([id, key, route]) => ({
        id: `page:${id}`,
        group: s.t("palette.pages"),
        label: s.t(key),
        run: () => navigate(route),
      })),
      ...templates.map((template) => ({
        id: `template:${template.code}`,
        group: s.t("templates.title"),
        label: `${template.code} · ${template.title}`,
        run: () => onGenerate(template.code, codes),
      })),
      ...(Object.entries(SETTINGS_SECTIONS) as [SettingsSection, string][]).map(
        ([section, key]) => ({
          id: `settings:${section}`,
          group: s.t("prefs.title"),
          label: s.t(key),
          run: () => navigate({ name: "settings", back: "home", section }),
        }),
      ),
    ];
  }, [operations, isAdmin, templates, s, navigate, onGenerate]);

  return open ? <CommandPalette items={items} s={s} onClose={close} /> : null;
}
