import { useLayoutEffect, type ReactNode } from "react";
import { Theme } from "@radix-ui/themes";
import type { AppColorTheme, AppTheme } from "../src/types/theme";

export function MashPreview({ appearance, palette, fontScale, children }: {
  appearance: AppTheme;
  palette: AppColorTheme;
  fontScale: string;
  children: ReactNode;
}) {
  // Root tokens and Radix portals live outside the story's React subtree.
  useLayoutEffect(() => {
    const root = document.documentElement;
    root.dataset.theme = appearance;
    root.dataset.colorTheme = palette;
    root.style.setProperty("--mash-font-scale", String(Number(fontScale) / 100));
    return () => {
      delete root.dataset.theme;
      delete root.dataset.colorTheme;
      root.style.removeProperty("--mash-font-scale");
    };
  }, [appearance, palette, fontScale]);

  return (
    <Theme appearance={appearance} accentColor="blue" data-color-theme={palette}
      grayColor="slate" panelBackground="translucent" radius="medium">
      <div className="app-root mash-preview" data-theme={appearance}>
        <div className="mash-preview-content">{children}</div>
      </div>
    </Theme>
  );
}
