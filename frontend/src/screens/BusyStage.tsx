import { LoaderCircle, X } from "lucide-react";
import { type ComponentProps, type ReactNode } from "react";

import { Button } from "../components/ui";
import { ActionBar } from "../components/ActionBar";
import { BusyState } from "../components/BusyState";

type BusyStageProps = Pick<
  ComponentProps<typeof BusyState>,
  "label" | "progress" | "progressTrail" | "s"
> & {
  cancelling: boolean;
  cancelLabel: string;
  onCancel: () => void;
  scene?: ReactNode;
};

/** Progress for a running preview or apply, with the one cancel action. */
export function BusyStage({
  label,
  progress,
  progressTrail,
  s,
  cancelling,
  cancelLabel,
  onCancel,
  scene,
}: BusyStageProps) {
  return (
    <div className="flow-layout">
      <div className="run-layout">
        {scene}
        <BusyState
          label={label}
          progress={progress}
          progressTrail={progressTrail}
          s={s}
        />
      </div>
      <ActionBar
        left={
          <Button
            variant="danger"
            icon={cancelling ? <LoaderCircle className="spin" /> : <X />}
            disabled={cancelling}
            onClick={onCancel}
          >
            {cancelLabel}
          </Button>
        }
        right={null}
      />
    </div>
  );
}
