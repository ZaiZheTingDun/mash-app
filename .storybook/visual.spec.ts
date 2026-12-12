import { readFileSync } from "node:fs";
import { expect, test, type Locator, type Page } from "@playwright/test";
import type { StoryFinishedPayload } from "storybook/internal/core-events";
import type { AppColorTheme, AppFontScale, AppTheme } from "../src/types/theme";
import { viewports } from "./viewports";

interface View {
  width: number;
  height: number;
  appearance: AppTheme;
  palette: AppColorTheme;
  fontScale: AppFontScale;
}

const desktop: View = { ...viewports.desktop, appearance: "light", palette: "violet", fontScale: 100 };
const large: View = { ...viewports.desktop, appearance: "light", palette: "gold", fontScale: 150 };
const narrow: View = { ...viewports.narrow, appearance: "dark", palette: "gold", fontScale: 150 };
const compact: View = { ...viewports.compact, appearance: "light", palette: "blue", fontScale: 125 };
const medium: View = { ...viewports.compact, appearance: "dark", palette: "blue", fontScale: 110 };

interface Snapshot {
  views: View[];
  target?: (page: Page) => Locator;
  prepare?: (context: { page: Page; view: View; target: Locator }) => Promise<void>;
}

const statusBar = (page: Page) => page.locator(".status-bar");

// Keep the critical cases explicit so a deleted or renamed story fails the check.
const snapshots: Record<string, Snapshot> = {
  "design-tokens--typography": {
    views: [desktop, narrow],
    prepare: async ({ page, view }) => {
      // Capture all rows of the scrolling reference at the same width.
      const height = await page.locator(".mash-preview").evaluate(el => el.scrollHeight);
      await page.setViewportSize({ width: view.width, height });
    },
  },
  "公共组件-pageheader--with-party": { views: [desktop, narrow] },
  "公共组件-optioncardradiogroup--quest-modes": { views: [desktop, narrow] },
  "command-cards--startup": { views: [desktop, compact, medium, narrow] },
  "command-cards--narrow": { views: [narrow] },
  "command-cards--workspace": {
    views: [large, narrow],
    target: page => page.getByRole("complementary", { name: "指令导航" }),
    prepare: async ({ target }) => {
      const numbers = target.locator("strong");
      await expect(numbers).toHaveCount(2);
      await expectTextFits(numbers);
    },
  },
  "font-scale-setting--read-error": { views: [desktop, narrow] },
  "formation-cards--support": { views: [desktop, narrow] },
  "basic-settings--retry": {
    views: [desktop, compact, medium, narrow],
    target: page => page.getByRole("region", { name: "外观" }),
  },
  "status-bar--running": { views: [desktop, narrow], target: statusBar },
  "status-bar--installing": { views: [narrow], target: statusBar },
};

async function renderStory(page: Page, id: string, view: View) {
  const errors: string[] = [];
  page.on("pageerror", error => errors.push(error.message));
  page.on("console", message => {
    if (message.type() === "error") errors.push(message.text());
  });
  const { width, height, appearance, palette, fontScale } = view;
  const globals = `appearance:${appearance};palette:${palette};fontScale:${fontScale}`;
  await page.setViewportSize({ width, height });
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

async function expectTextFits(labels: Locator, singleLine = true) {
  await expect(labels.first()).toBeVisible();
  const clipped = await labels.evaluateAll((elements, oneLine) => {
    const range = document.createRange();
    return elements.filter(el => {
      range.selectNodeContents(el);
      // Chinese labels and interpolated numbers can occupy separate text nodes on one line.
      const fragments = Array.from(range.getClientRects());
      const wrapped = fragments.some(rect => rect.top >= fragments[0].bottom);
      return (oneLine && wrapped)
        || el.scrollHeight > el.clientHeight + 1 || el.scrollWidth > el.clientWidth + 1;
    }).map(el => el.textContent);
  }, singleLine);
  expect.soft(clipped).toEqual([]);
}

for (const view of [large, narrow]) {
  test(`rule interaction ${view.width}`, async ({ page }) => {
    await renderStory(page, "command-cards--workspace", view);
    const card = page.getByRole("button", { name: "第 2 张，任意从者，指令卡，蓝" });
    // Resolve both roles in the card's theme, independently of the rendered stripe.
    const { blue, accent } = await card.evaluate(el => {
      const probe = document.createElement("span");
      probe.style.color = "var(--mash-color-card-arts)";
      probe.style.backgroundColor = "var(--mash-color-state-selected)";
      el.append(probe);
      const { color, backgroundColor } = getComputedStyle(probe);
      probe.remove();
      return { blue: color, accent: backgroundColor };
    });
    const stripe = () => card.evaluate(el => getComputedStyle(el, "::before").backgroundColor);
    expect(blue).not.toBe(accent);
    expect(await stripe()).toBe(blue);
    await expect(card).not.toHaveCSS("border-bottom-color", accent);
    const checkHighlight = async () => {
      await expect(card).toHaveCSS("border-bottom-style", "solid");
      await expect(card).not.toHaveCSS("border-bottom-width", "0px");
      await expect(card).toHaveCSS("border-bottom-color", accent);
      expect(await stripe()).toBe(blue);
    };
    await card.hover();
    await checkHighlight();
    await card.click();
    await page.mouse.move(0, 0);
    await expect(card).toHaveAttribute("aria-expanded", "true");
    await checkHighlight();
  });

  for (const picker of ["从者", "礼装"]) {
    test(`${picker}筛选 ${view.width}`, async ({ page }) => {
      await renderStory(page, "formation-cards--empty", view);
      if (picker === "从者") await page.getByText("选择从者", { exact: true }).first().click();
      else await page.getByLabel("选择礼装", { exact: true }).click();
      const dialog = page.getByRole("dialog");
      const rarity = dialog.getByRole("group", { name: picker === "从者" ? "稀有度筛选" : "礼装星级筛选" });
      await expect(rarity).toBeVisible();
      await page.evaluate(() => document.fonts.ready.then(() => undefined));
      await expectTextFits(rarity.getByRole("button"));
      if (picker === "礼装") {
        await expectTextFits(dialog.getByRole("group", { name: "礼装类型筛选" }).getByRole("button"), false);
      } else {
        await dialog.getByRole("button", { name: "切换为网格布局" }).click();
        await dialog.getByRole("button", { name: "调整头像大小（当前：中）" }).click();
        await expect(dialog.getByRole("button", { name: "调整头像大小（当前：大）" })).toBeVisible();
        await dialog.getByRole("button", { name: "切换为列表布局" }).click();
        await expect(dialog.getByRole("button", { name: "切换为网格布局" })).toBeEnabled();
      }
    });
  }
}

for (const view of [large, compact, narrow]) {
  test(`support summary ${view.width}`, async ({ page }) => {
    await renderStory(page, "formation-cards--support", view);
    const summary = page.getByRole("button", { name: "编辑助战筛选设置", exact: true });
    await expectTextFits(summary.getByText("SKILL"));
    await expectTextFits(summary.getByLabel("宝具至少 5 级"));
    await summary.click();
    const dialog = page.getByRole("dialog");
    await expectTextFits(dialog.getByText("支援", { exact: true }));
    await expectTextFits(dialog.getByRole("heading", { level: 3 }));
    await expectTextFits(dialog.locator(".support-settings-skill-label"));
    const overlaps = await dialog.locator(".support-settings-skill").evaluateAll(skills =>
      skills.filter(skill => {
        const text = document.createRange();
        text.selectNodeContents(skill.querySelector(".support-settings-skill-label")!);
        const stepper = skill.querySelector(".support-settings-stepper")!;
        return text.getBoundingClientRect().bottom >= stepper.getBoundingClientRect().top;
      }).map(skill => skill.textContent));
    expect(overlaps).toEqual([]);
  });
}

for (const [id, snapshot] of Object.entries(snapshots)) {
  for (const view of snapshot.views) {
    const name = `${id}-${view.width}-${view.fontScale}-${view.appearance}-${view.palette}`;
    test(name, async ({ page }) => {
      await renderStory(page, id, view);
      const target = snapshot.target?.(page) ?? page.locator(".mash-preview-content");
      await snapshot.prepare?.({ page, view, target });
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
