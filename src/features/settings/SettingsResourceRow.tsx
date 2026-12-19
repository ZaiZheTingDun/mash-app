import { forwardRef, type ComponentProps, type ComponentPropsWithoutRef, type ReactNode } from "react";
import { Button, Flex } from "@radix-ui/themes";
import type { ResourceDownloadProgress } from "../../types/resourceDownload";
import { ResourceProgress } from "./ResourceProgress";
import { SettingsRow } from "./SettingsRow";

interface SettingsResourceRowProps extends ComponentProps<typeof SettingsRow> {
  progress?: ResourceDownloadProgress | null;
  feedback?: ReactNode;
}

export function SettingsResourceRow({
  progress,
  feedback,
  ...row
}: SettingsResourceRowProps) {
  return (
    <section className="settings-resource-row" aria-label={row.label}>
      <SettingsRow {...row} />
      {progress !== undefined && <ResourceProgress label={row.label} progress={progress} />}
      {feedback && (
        <Flex direction="column" gap="1" className="settings-resource-feedback">
          {feedback}
        </Flex>
      )}
    </section>
  );
}

export const SettingsResourceAction = forwardRef<HTMLButtonElement, ComponentPropsWithoutRef<typeof Button>>(
  function SettingsResourceAction(props, ref) {
    return (
      <Button
        ref={ref}
        type="button"
        size="1"
        variant="ghost"
        color="blue"
        className="settings-resource-action"
        {...props}
      />
    );
  },
);
