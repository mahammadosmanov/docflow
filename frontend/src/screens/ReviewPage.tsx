import { LoaderCircle } from "lucide-react";
import { useEffect, useState } from "react";
import type { Strings } from "../i18n";
import type { Bridge } from "../lib/bridge";
import type { ReviewItem } from "../types";

/** First page of one review file. A failed preview never affects the decision. */
export function ReviewPage({ bridge, item, s }: { bridge: Bridge; item: ReviewItem; s: Strings }) {
  const [page, setPage] = useState<{ id: string; image: string | null } | null>(null);
  const { selectionId } = item;
  useEffect(() => {
    let active = true;
    // Skip files the user only passes while moving through the list.
    const timer = window.setTimeout(() => {
      bridge.call("engine/reviewPagePreview", { itemId: selectionId }).then(
        ({ image }) => {
          if (active) setPage({ id: selectionId, image: image.startsWith("data:image/png;base64,") ? image : null });
        },
        () => {
          if (active) setPage({ id: selectionId, image: null });
        },
      );
    }, 150);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [bridge, selectionId]);
  const current = page?.id === selectionId ? page : null;
  return (
    <div className="review-page">
      {current?.image ? (
        <img src={current.image} alt={s.t("review.pageAlt", { name: item.name })}
          onError={() => setPage({ id: selectionId, image: null })} />
      ) : (
        <p role="status">
          {current ? s.t("error.review.pageUnavailable") : <><LoaderCircle className="spin" aria-hidden="true" /> {s.t("review.pageLoading")}</>}
        </p>
      )}
    </div>
  );
}
