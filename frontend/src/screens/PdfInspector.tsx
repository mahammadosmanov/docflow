import { FileSearch } from "lucide-react";
import { useRef, useState } from "react";
import { Button } from "../components/ui";
import type { Strings } from "../i18n";
import type { Bridge } from "../lib/bridge";
import { chooseFile } from "../lib/platform";
import type { PdfInspectionResult, PathSelection } from "../types";
import "./PdfInspector.css";

const pageLimit = 100;

export function PdfInspector({ bridge, s }: { bridge: Bridge; s: Strings }) {
  const [selection, setSelection] = useState<PathSelection | null>(null);
  const [range, setRange] = useState("");
  const [result, setResult] = useState<PdfInspectionResult | null>(null);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const request = useRef(0);

  const inspect = async (selected: PathSelection, requestedRange: string) => {
    const id = ++request.current;
    setBusy(true);
    setFailed(false);
    setResult(null);
    try {
      const next = await bridge.call("pdf/inspect", {
        selectionId: selected.selectionId,
        range: requestedRange,
      });
      if (id === request.current) setResult(next);
    } catch {
      if (id === request.current) setFailed(true);
    } finally {
      if (id === request.current) setBusy(false);
    }
  };

  const choose = async () => {
    const id = ++request.current;
    setSelection(null);
    setRange("");
    setResult(null);
    setFailed(false);
    setBusy(false);
    try {
      const selected = await chooseFile(bridge, "pdf.inspect", "source");
      if (id !== request.current || !selected) return;
      setSelection(selected);
      await inspect(selected, "");
    } catch {
      if (id === request.current) setFailed(true);
    }
  };

  return (
    <section className="pdf-inspector" aria-labelledby="pdf-inspector-title">
      <div className="pdf-inspector-heading">
        <div>
          <h2 id="pdf-inspector-title">{s.t("pdfInspector.title")}</h2>
          <p>{s.t("pdfInspector.help")}</p>
        </div>
        <Button variant="secondary" icon={<FileSearch />} onClick={() => void choose()} disabled={busy}>
          {s.t("pdfInspector.choose")}
        </Button>
      </div>
      {selection && (
        <form className="pdf-inspector-range" onSubmit={(event) => {
          event.preventDefault();
          void inspect(selection, range);
        }}>
          <label htmlFor="pdf-inspector-range">{s.t("pdfInspector.range")}</label>
          <input
            id="pdf-inspector-range"
            type="text"
            value={range}
            onChange={(event) => { setRange(event.target.value); setResult(null); }}
            placeholder={s.t("pdfInspector.rangeHint")}
            disabled={busy}
          />
          <Button type="submit" variant="secondary" disabled={busy || !range.trim()}>
            {s.t("pdfInspector.inspect")}
          </Button>
        </form>
      )}
      {busy && <p role="status">{s.t("pdfInspector.loading")}</p>}
      {failed && <p role="alert">{s.t("pdfInspector.failed")}</p>}
      {result && (result.encrypted ? (
        <p role="status">{s.t("pdfInspector.encrypted")}</p>
      ) : (
        <div className="pdf-inspector-result" aria-live="polite">
          <p>{s.t("pdfInspector.pages", { count: result.pageCount })}</p>
          {result.rangeValid !== null && (result.rangeValid
            ? <p>{s.t("pdfInspector.rangeValid", { count: result.selectedCount ?? 0 })}</p>
            : <p role="alert">{s.t("pdfInspector.rangeInvalid")}</p>)}
          {(result.truncated || result.pages.length > pageLimit) && <p>{s.t("pdfInspector.truncated", { count: pageLimit })}</p>}
          <ul>
            {result.pages.slice(0, pageLimit).map((page) => (
              <li key={page.number}>{s.t("pdfInspector.rotation", { number: page.number, rotation: page.rotation })}</li>
            ))}
          </ul>
        </div>
      ))}
    </section>
  );
}
