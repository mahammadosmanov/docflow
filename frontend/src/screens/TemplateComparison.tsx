import type { Strings } from "../i18n";
import type { TemplateDraft, TemplateSummary, VersionSummary } from "../types";
import "./TemplateComparison.css";

export function TemplateComparison({ draft, summary, versions, s }: {
  draft: TemplateDraft;
  summary?: TemplateSummary;
  versions: VersionSummary[];
  s: Strings;
}) {
  const published = versions.find((item) => item.status === "published");
  if (!published) return <p className="muted">{s.t("diff.unpublished")}</p>;

  const { fields, presets, fileName } = draft.fieldMap;
  const rows = [
    ["templates.editor.name", summary?.title, draft.title],
    ["templates.editor.discipline", summary?.discipline, draft.discipline],
    ["templates.editor.category", summary?.category, draft.category],
    ["diff.format", summary?.fileKind, draft.fileKind],
    ["diff.fieldCount", summary?.fieldCount, fields.length],
  ] as const;
  const inventory = [
    ["templates.editor.fileName", fileName],
    ["templates.editor.fields", fields.map((field) => field.key).join(", ")],
    ["templates.editor.presets", presets.map((preset) => preset.name).join(", ")],
    ["diff.placeholders", draft.placeholders.join(", ")],
    ["diff.hash", draft.fileSha256],
  ];
  return (
    <section className="template-comparison">
      <table>
        <caption>{s.t("diff.compare")}</caption>
        <thead>
          <tr>
            <th scope="col">{s.t("diff.property")}</th>
            <th scope="col">{s.t("templates.versions.status.published")} · {s.t("templates.versions.version", { version: published.version })}</th>
            <th scope="col">{s.t("templates.versions.status.draft")} · {s.t("templates.versions.version", { version: draft.version })}</th>
          </tr>
        </thead>
        <tbody>
          {published.note && (
            <tr><th scope="row">{s.t("diff.publishNote")}</th><td>{published.note}</td><td>—</td></tr>
          )}
          {rows.map(([key, before, after]) => (
            <tr key={key}>
              <th scope="row">
                {s.t(key)}
                {before !== undefined && before !== after && <strong>{s.t("diff.changed")}</strong>}
              </th>
              <td>{before === undefined ? "—" : before === "" ? s.t("plan.workbookChanges.blank") : before}</td>
              <td>{after === "" ? s.t("plan.workbookChanges.blank") : after}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {!summary && <p>{s.t("diff.unavailable")}</p>}
      <p className="muted">{s.t("diff.limits")}</p>
      <details>
        <summary>{s.t("diff.draftOnly")}</summary>
        <dl>
          {inventory.map(([key, value]) => (
            <div key={key}><dt>{s.t(key)}</dt><dd>{value || "—"}</dd></div>
          ))}
        </dl>
      </details>
    </section>
  );
}
