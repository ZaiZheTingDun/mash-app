import { forwardRef, type ComponentProps, type ComponentPropsWithoutRef, type ReactNode } from "react";
import { Button, Flex, Text } from "@radix-ui/themes";
import { SettingsRow } from "./SettingsRow";

interface SettingsResourceRowProps extends ComponentProps<typeof SettingsRow> {
  progress?: { label: string; value: number | null };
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
      {progress && (
        <Flex direction="column" gap="1" className="settings-resource-progress">
          <Flex gap="2" align="center">
            <progress
              aria-label={`${row.label}下载进度`}
              className="runtime-progress-bar"
              max={100}
              value={progress.value ?? undefined}
            />
            {progress.value !== null && (
              <Text size="1" color="gray" className="settings-resource-percent">
                {Math.floor(progress.value)}%
              </Text>
            )}
          </Flex>
          <Text size="1" color="gray">{progress.label}</Text>
        </Flex>
      )}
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
