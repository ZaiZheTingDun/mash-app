import { readFileSync } from "node:fs";
import { expect, test, type Page } from "@playwright/test";
import type { StoryFinishedPayload } from "storybook/internal/core-events";

const desktop = { width: 1100, appearance: "light", palette: "violet", fontScale: 100 };
const narrow = { width: 600, appearance: "dark", palette: "gold", fontScale: 150 };
const compact = { width: 850, appearance: "light", palette: "blue", fontScale: 125 };
const medium = { width: 850, appearance: "dark", palette: "blue", fontScale: 110 };

// Keep the critical cases explicit so a deleted or renamed story fails the check.
const snapshots = {
  "design-tokens--typography": [desktop, narrow],
  "公共组件-pageheader--with-party": [desktop, narrow],
  "公共组件-optioncardradiogroup--quest-modes": [desktop, narrow],
  "command-cards--startup": [desktop, compact, medium, narrow],
  "command-cards--narrow": [narrow],
  "font-scale-setting--read-error": [desktop, narrow],
  "formation-cards--support": [desktop, narrow],
  "basic-settings--retry": [desktop, compact, medium, narrow],
  "status-bar--running": [desktop, narrow],
  "status-bar--installing": [narrow],
};

async function renderStory(page: Page, id: string, view: typeof desktop) {
  const errors: string[] = [];
  page.on("pageerror", error => errors.push(error.message));
  page.on("console", message => {
    if (message.type() === "error") errors.push(message.text());
  });
  const { width, appearance, palette, fontScale } = view;
  const globals = `appearance:${appearance};palette:${palette};fontScale:${fontScale}`;
  await page.setViewportSize({ width, height: 702 });
  await page.goto("/iframe.html?" + new URLSearchParams({ id, viewMode: "story", globals }));

  // Storybook can report a failed play assertion to the console even if the
  // canvas still renders. Wait for the play phase before capturing the frame.
  const result = await page.waitForFunction(() => {
    const channel = (window as Window & {
      __STORYBOOK_ADDONS_CHANNEL__?: { last(event: string): StoryFinishedPayload[] | undefined };
    }).__STORYBOOK_ADDONS_CHANNEL__;
    return channel?.last("storyFinished")?.[0];
  });
  expect(await result.jsonValue(), errors.join("\n")).toMatchObject({ storyId: id, status: "success" });
  const root = page.locator("html");
  await expect(root).toHaveAttribute("data-theme", appearance);
  await expect(root).toHaveAttribute("data-color-theme", palette);
  await expect(root).toHaveCSS("--mash-font-scale", String(fontScale / 100));
  await page.evaluate(async () => {
    await document.fonts.ready;
    await Promise.all(Array.from(document.images, image => image.decode()));
  });
  expect(errors).toEqual([]);
}

for (const [id, views] of Object.entries(snapshots)) {
  for (const view of views) {
    const name = `${id}-${view.width}-${view.fontScale}`;
    test(name, async ({ page }) => {
      await renderStory(page, id, view);
      if (id === "design-tokens--typography") {
        // The type scale is a scrolling reference. Capture all rows at the same width.
        const height = await page.locator(".mash-preview").evaluate(el => el.scrollHeight);
        await page.setViewportSize({ width: view.width, height });
      }
      const target = id.startsWith("status-bar--") ? page.locator(".status-bar")
        : id === "basic-settings--retry" ? page.getByRole("region", { name: "外观" })
        : page.locator(".mash-preview-content");
      await expect(target).toBeVisible();
      await expect(target).toHaveScreenshot(name + ".png");
    });
  }
}

// Exercise play checks for the rest of the catalog without storing a PNG for every variant.
const index: { entries: Record<string, { id: string; type: string }> } =
  JSON.parse(readFileSync("storybook-static/index.json", "utf8"));
for (const { id, type } of Object.values(index.entries)) {
  if (type !== "story" || id in snapshots) continue;
  test(id, async ({ page }) => {
    await renderStory(page, id, desktop);
  });
}
