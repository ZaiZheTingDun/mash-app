const height = 702;

export const viewports = {
  desktop: { name: "默认窗口", width: 1100, height },
  compact: { name: "紧凑窗口", width: 850, height },
  narrow: { name: "窄窗口", width: 600, height },
};

export const viewportOptions = Object.fromEntries(
  Object.entries(viewports).map(([id, { name, width, height }]) => [
    id, { name, styles: { width: `${width}px`, height: `${height}px` } },
  ]),
);
