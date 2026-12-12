export type AppTheme = "light" | "dark";
export type AppThemePreference = AppTheme | "system";
export type AppColorTheme = "blue" | "violet" | "gold";

export const APP_FONT_SCALES = [100, 110, 125, 150] as const;
export type AppFontScale = (typeof APP_FONT_SCALES)[number];

export function isAppFontScale(value: unknown): value is AppFontScale {
  return APP_FONT_SCALES.some(scale => scale === value);
}

export function isAppColorTheme(value: unknown): value is AppColorTheme {
  return value === "blue" || value === "violet" || value === "gold";
}
