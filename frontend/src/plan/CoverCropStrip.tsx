import { type Strings } from "../i18n";
import { safePngThumbnail } from "./SignedPageComparison";

/** The printed RFI No. cell of each scanned cover, so the operator can check every code. */
export function CoverCropStrip({
  rows,
  s,
}: {
  rows: Record<string, unknown>[];
  s: Strings;
}) {
  const items = rows
    .filter((row) => "coverCrop" in row)
    .map((row, index) => ({
      id: String(row._rowId ?? index),
      image: safePngThumbnail(row.coverCrop),
      code: typeof row.code === "string" ? row.code : "",
    }));
  if (items.length === 0) return null;
  const crops = items.filter((item) => item.image);
  const missing = items.filter((item) => !item.image);
  return (
    <section className="cover-crop-strip" aria-label={s.t("rfi.fastScan.coverCrops.title")}>
      <strong>{s.t("rfi.fastScan.coverCrops.title")}</strong>
      {crops.length > 0 && (
        <div className="cover-crop-list">
          {crops.map((crop) => (
            <figure key={crop.id}>
              <img src={crop.image ?? ""} alt={crop.code} />
              <figcaption>{crop.code}</figcaption>
            </figure>
          ))}
        </div>
      )}
      {missing.length > 0 && (
        <p>
          {s.t("rfi.fastScan.coverCrops.missing", { count: missing.length })}{" "}
          <bdi>{missing.map((item) => item.code.split("-RFI-").pop()).filter(Boolean).join(", ")}</bdi>
        </p>
      )}
    </section>
  );
}
