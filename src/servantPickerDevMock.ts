import type { ServantPickerSettings } from "./types/appUiSettings";

export function createServantPickerMock() {
  const settings: ServantPickerSettings = { layout: "list", gridSize: "medium" };
  return {
    read: () => ({ ...settings }),
    update(action: unknown) {
      if (action === "toggleLayout") {
        settings.layout = settings.layout === "list" ? "grid" : "list";
      } else if (action === "cycleGridSize") {
        const next = { small: "medium", medium: "large", large: "small" } as const;
        settings.gridSize = next[settings.gridSize];
      } else {
        throw new Error("无效的显示设置操作");
      }
      return { ...settings };
    },
  };
}
