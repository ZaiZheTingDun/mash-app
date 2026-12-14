import { useLayoutEffect, type ReactNode } from "react";
import { Theme } from "@radix-ui/themes";
import type { AppColorTheme, AppFontScale, AppTheme } from "../../types/theme";

export function MashTheme({ appearance, palette, fontScale, children }: {
  appearance: AppTheme;
  palette?: AppColorTheme;
  fontScale?: AppFontScale;
  children: ReactNode;
}) {
  // Root tokens and Radix portals live outside the application shell.
  useLayoutEffect(() => {
    const root = document.documentElement;
    root.dataset.theme = appearance;
    if (palette) root.dataset.colorTheme = palette;
    if (fontScale !== undefined) root.style.setProperty("--mash-font-scale", String(fontScale / 100));
    return () => {
      delete root.dataset.theme;
      delete root.dataset.colorTheme;
      root.style.removeProperty("--mash-font-scale");
    };
  }, [appearance, palette, fontScale]);

  return (
    <Theme appearance={appearance} accentColor="blue" data-color-theme={palette}
      grayColor="slate" panelBackground="translucent" radius="medium">
      {children}
    </Theme>
  );
}
