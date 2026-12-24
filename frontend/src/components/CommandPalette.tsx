import { useEffect, useId, useMemo, useRef, useState } from "react";

import type { Strings } from "../i18n";
import { Modal } from "./Modal";
import "./CommandPalette.css";

export interface PaletteItem {
  id: string;
  group: string;
  label: string;
  /** Extra words that also match, such as a description or code. */
  keywords?: string;
  run: () => void;
}

const normalize = (value: string) =>
  value.toLocaleLowerCase().normalize("NFKD").replace(/\p{M}/gu, "").replaceAll("ı", "i");

/** Every typed word must match; label matches come before keyword matches. */
export function filterPaletteItems(items: PaletteItem[], query: string): PaletteItem[] {
  const words = normalize(query).split(/\s+/).filter(Boolean);
  if (words.length === 0) return items;
  const inLabel: PaletteItem[] = [];
  const inKeywords: PaletteItem[] = [];
  for (const item of items) {
    const label = normalize(item.label);
    const all = `${label} ${normalize(`${item.group} ${item.keywords ?? ""}`)}`;
    if (words.every((word) => label.includes(word))) inLabel.push(item);
    else if (words.every((word) => all.includes(word))) inKeywords.push(item);
  }
  return [...inLabel, ...inKeywords];
}

export function CommandPalette({
  items,
  s,
  onClose,
}: {
  items: PaletteItem[];
  s: Strings;
  onClose: () => void;
}) {
  const listId = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  // Runs after Modal has focused its dialog, so typing works immediately.
  useEffect(() => inputRef.current?.focus(), []);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const results = useMemo(() => filterPaletteItems(items, query), [items, query]);
  const current = Math.min(active, results.length - 1);
  const run = (item: PaletteItem | undefined) => {
    if (!item) return;
    onClose();
    item.run();
  };
  const move = (next: number) => {
    setActive(next);
    document.getElementById(`${listId}-${next}`)?.scrollIntoView?.({ block: "nearest" });
  };

  return (
    <Modal title={s.t("palette.title")} closeLabel={s.t("action.close")} onClose={onClose}>
      <div className="command-palette">
        <input
          type="text"
          role="combobox"
          ref={inputRef}
          aria-label={s.t("palette.placeholder")}
          aria-expanded="true"
          aria-controls={listId}
          aria-autocomplete="list"
          aria-activedescendant={current >= 0 ? `${listId}-${current}` : undefined}
          placeholder={s.t("palette.placeholder")}
          value={query}
          onChange={(event) => {
            setQuery(event.target.value);
            setActive(0);
          }}
          onKeyDown={(event) => {
            if (event.nativeEvent.isComposing) return;
            if (event.key === "Enter") {
              event.preventDefault();
              event.stopPropagation();
              run(results[current]);
            } else if ((event.key === "ArrowDown" || event.key === "ArrowUp") && results.length) {
              event.preventDefault();
              const step = event.key === "ArrowDown" ? 1 : -1;
              move((current + step + results.length) % results.length);
            }
          }}
        />
        <div className="command-palette-list" id={listId} role="listbox" aria-label={s.t("palette.title")}>
          {results.map((item, index) => (
            <div
              key={item.id}
              id={`${listId}-${index}`}
              role="option"
              tabIndex={-1}
              aria-selected={index === current}
              className="command-palette-item"
              onMouseMove={() => setActive(index)}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => run(item)}
              onKeyDown={(event) => {
                if (event.key === "Enter") run(item);
              }}
            >
              <span>{item.label}</span>
              <small>{item.group}</small>
            </div>
          ))}
        </div>
        {results.length === 0 && <p role="status">{s.t("palette.empty")}</p>}
      </div>
    </Modal>
  );
}
