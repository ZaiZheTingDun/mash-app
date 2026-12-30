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
const dialog: Snapshot = {
  views: [desktop, narrow],
  target: page => page.getByRole("dialog"),
};
// Independently measured from the selected desktop designs. Updating a PNG
// should not silently accept new padding or an extra row in a picker.
const dialogSizes: Record<string, [number, number]> = {
  "project-bar--create": [420, 373],
  "project-bar--delete": [420, 155],
  "project-bar--manage": [760, 478],
  "formation-cards--servant-picker": [620, 497],
  "formation-cards--servant-grid": [620, 529],
  "formation-cards--essence-picker": [620, 516],
  "formation-cards--support-bond": [436, 244],
};

const snapshots: Record<string, Snapshot> = {
  "dialog-actions--command-code": dialog,
  "dialog-actions--share": dialog,
  "dialog-actions--grand": dialog,
  "dialog-actions--diagnostic": dialog,
  "dialog-actions--adb": dialog,
  "dialog-actions--emulator": dialog,
  "project-bar--create": dialog,
  "project-bar--chaldea": dialog,
  "project-bar--chaldea-grand": dialog,
  "project-bar--delete": { ...dialog, target: page => page.getByRole("alertdialog") },
  "project-bar--delete-long": { views: [narrow], target: page => page.getByRole("alertdialog") },
  "project-bar--manage": dialog,
  "formation-cards--servant-grid": dialog,
  "formation-cards--servant-picker": dialog,
  "formation-cards--essence-picker": dialog,
  "formation-cards--owned-bond": dialog,
  "formation-cards--support-bond": dialog,
  "formation-cards--manage-support": { views: [compact], target: page => page.locator("body") },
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
  "command-cards--preparation-target": { views: [desktop, narrow], target: page => page.locator(".command-target-selector") },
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
  "status-bar--restart-pending": {
    views: [desktop, narrow],
    target: page => page.getByRole("alertdialog", { name: "更新安装完成" }),
    prepare: async ({ page, target }) => {
      const restart = page.getByRole("button", { name: "重启生效" });
      await restart.click();
      const later = target.getByRole("button", { name: "稍后重启" });
      await expect(later).toBeFocused();
      await later.click();
      await expect(restart).toBeFocused();
      await restart.click();
      await expect(later).toBeFocused();
      await expect(target.getByRole("button", { name: "立即重启" })).toBeInViewport({ ratio: 1 });
    },
  },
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

for (const view of [desktop, narrow]) {
  test(`ap-recovery delayed release after Escape ${view.width}`, async ({ page }) => {
    await renderStory(page, "ap-recovery--sortable", view);
    const quartz = page.getByRole("checkbox", { name: /圣晶石/ });
    const card = page.locator(".battle-recovery-card").filter({ has: quartz });
    for (const checked of [true, false]) {
      await expect(quartz).toBeChecked({ checked });
      await card.hover();
      const box = (await card.boundingBox())!;
      await page.mouse.down();
      await page.mouse.move(box.x + box.width / 2 - 15, box.y + box.height / 2, { steps: 5 });
      await expect(page.locator("[data-dragging]")).toHaveCount(1);
      await page.keyboard.press("Escape");
      // Reproduce holding the mouse past the pointer sensor's short click guard.
      await page.waitForTimeout(250);
      await page.mouse.up();
      await expect(quartz).toBeChecked({ checked });
      await expect(page.locator(".battle-recovery-card").nth(3)).toContainText("圣晶石");
      if (checked) await card.click();
      else await quartz.press("Space");
      await expect(quartz).toBeChecked({ checked: !checked });
    }
  });
}

for (const view of [desktop, { ...large, width: 601 }, narrow, { ...narrow, width: 599, fontScale: 100 as const }]) {
  test(`ap-recovery drag and controls ${view.width}`, async ({ page }) => {
    await renderStory(page, "ap-recovery--sortable", view);
    const cards = page.locator(".battle-recovery-card");
    const names = page.locator(".battle-recovery-card > .rt-Text:first-of-type");
    const gold = page.getByRole("checkbox", { name: /黄金果实/ });
    const quartz = page.getByRole("checkbox", { name: /圣晶石/ });
    const limit = page.getByRole("spinbutton", { name: "黄金果实使用数量" });
    await expect(cards).toHaveCount(5);
    await expect(names).toHaveText(["青铜果实", "黄金果实", "赤铜果实", "圣晶石", "白银果实"]);
    await expectTextFits(page.locator(".battle-recovery-card > .rt-Text"));
    // The active underline ends in a diamond outside the button's box.
    const modes = page.locator(".battle-recovery-infinity");
    expect(await modes.evaluateAll(buttons => buttons.every(button => {
      const range = document.createRange();
      range.selectNodeContents(button);
      const text = range.getBoundingClientRect();
      const box = button.getBoundingClientRect();
      return text.width <= box.width + 1 && text.height <= box.height + 1;
    }))).toBe(true);
    await expect(gold).toBeChecked();
    await expect(limit).toHaveValue("2");
    await limit.fill("7");
    const quartzSelected = view.fontScale === 100;
    const quartzCard = cards.filter({ has: quartz });
    if (!quartzSelected) await quartzCard.click();
    await expect(quartz).toBeChecked({ checked: quartzSelected });
    await cards.nth(3).hover();
    await expect(cards.nth(3).locator(".battle-recovery-grip")).toHaveCSS("opacity", "1");
    const start = (await cards.nth(3).boundingBox())!;
    const dest = (await cards.first().boundingBox())!;
    expect(start.y > dest.y + 1).toBe(view.width <= 600);
    const drag = async () => {
      await page.mouse.move(start.x + start.width / 2, start.y + 50);
      await page.mouse.down();
      await page.mouse.move(dest.x + dest.width / 2, dest.y + 50, { steps: 10 });
      await expect(page.locator(".battle-recovery-option[data-dragging]")).toHaveCount(1);
    };
    await drag();
    await page.keyboard.press("Escape");
    await page.mouse.up();
    await expect(names.first()).toHaveText("青铜果实");
    await expect(quartz).toBeChecked({ checked: quartzSelected });
    // Wait for the cancelled drag to settle before picking the card up again.
    await cards.nth(3).hover();
    await drag();
    await page.mouse.up();
    await expect(names).toHaveText(["圣晶石", "青铜果实", "黄金果实", "赤铜果实", "白银果实"]);
    await expect(quartz).toBeChecked({ checked: quartzSelected });
    if (!quartzSelected) {
      await quartzCard.click();
      await expect(quartz).toBeChecked();
    }
    await expect(gold).toBeChecked();
    await expect(limit).toHaveValue("7");
    await gold.press("ArrowRight");
    await expect(names.nth(3)).toHaveText("黄金果实");
    await expect(gold).toBeFocused();
    await expect(limit).toHaveValue("7");
    const silver = cards.last();
    await silver.hover();
    const point = (await silver.boundingBox())!;
    await page.mouse.down();
    await page.mouse.move(point.x + point.width / 2 + 12, point.y + point.height / 2);
    await page.mouse.up();
    await expect(names.last()).toHaveText("白银果实");
    await expect(page.getByRole("checkbox", { name: /白银果实/ })).not.toBeChecked();
    await expect(cards.first()).toHaveText("圣晶石+100% 行动力");
  });
}

for (const view of [desktop, narrow]) {
  test(`resource-progress layout ${view.width}`, async ({ page }) => {
    await renderStory(page, "resource-progress--long-name", view);
    await expectTextFits(page.locator(".resource-progress-heading span"), false);
    await expectTextFits(page.locator(".resource-progress-heading strong, .resource-progress-metrics span"));
    await expectTextFits(page.getByRole("button", { name: "取消下载" }));
    const row = page.locator(".settings-resource-row");
    expect(await row.evaluate(el => el.scrollWidth <= el.clientWidth + 1)).toBe(true);
    await renderStory(page, "resource-progress--unknown-size", view);
    await expect(page.getByText("5.0 MB/s")).toBeVisible();
    await expect(page.getByText("5.0 MB/s")).toBeInViewport({ ratio: 1 });
    const preview = page.locator(".mash-preview-content");
    expect(await preview.evaluate(el => el.scrollWidth <= el.clientWidth + 1)).toBe(true);
    await expect(page.getByRole("progressbar")).not.toHaveAttribute("value");
  });
}

for (const view of [desktop, compact, narrow]) {
  test(`grand normal attack automatic swap ${view.width}`, async ({ page }) => {
    await renderStory(page, "command-cards--grand-automatic-swap", view);
    const draft = page.locator(".command-attack-draft");
    const incoming = draft.getByRole("button", { name: "德雷克" });
    await expect(draft.locator(".command-actor-choice")).toHaveCount(4);
    await expect(incoming).toBeInViewport();
    expect(await draft.evaluate(el => el.scrollWidth <= el.clientWidth + 1)).toBe(true);
    await incoming.click();
    await draft.getByRole("button", { name: "宝具" }).click();
    await expect(page.getByRole("button", { name: "德雷克 宝具" })).toBeVisible();
  });

  test(`grand normal attack ${view.width}`, async ({ page }) => {
    await renderStory(page, "command-cards--grand-normal-attack", view);
    const modes = page.getByRole("group", { name: "攻击模式" });
    // The decorative diamond intentionally extends below the button border.
    // Measure just the text against each button, excluding that absolute child.
    const clipped = await modes.getByRole("button").evaluateAll(buttons => buttons.filter(button => {
      const label = document.createRange();
      label.selectNodeContents(button.lastChild!);
      const text = label.getBoundingClientRect();
      const bounds = button.getBoundingClientRect();
      return label.getClientRects().length !== 1 || text.left < bounds.left || text.right > bounds.right
        || text.top < bounds.top || text.bottom > bounds.bottom;
    }).map(button => button.textContent));
    expect(clipped).toEqual([]);
    await expect(modes.getByRole("button", { name: "普通出卡" })).toHaveAttribute("aria-pressed", "true");
    const row = page.locator(".command-attack-row").filter({ hasText: "德雷克" });
    await expect(row.getByRole("button", { name: "重新选择德雷克" })).toBeInViewport();
    await expect(row.getByRole("button", { name: "更换纹章，纹章：人类" })).toBeInViewport();
    expect(await row.evaluate(el => el.scrollWidth <= el.clientWidth + 1)).toBe(true);
  });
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
        const layouts = dialog.getByRole("group", { name: "从者布局" });
        await expect(layouts.getByRole("button")).toHaveCount(2);
        await expect(layouts.getByRole("button", { pressed: true })).toHaveAccessibleName("切换为列表布局");
        await dialog.getByRole("button", { name: "切换为网格布局" }).click();
        await expect(layouts.getByRole("button", { pressed: true })).toHaveAccessibleName("切换为网格布局");
        await dialog.getByRole("button", { name: "调整头像大小（当前：中）" }).click();
        await expect(dialog.getByRole("button", { name: "调整头像大小（当前：大）" })).toBeVisible();
        await dialog.getByRole("button", { name: "切换为列表布局" }).click();
        await expect(dialog.getByRole("button", { name: "切换为网格布局" })).toBeEnabled();
      }
    });
  }
}

for (const view of [desktop, narrow, compact]) {
  test(`empty Grand modes and preview ${view.width}`, async ({ page }) => {
    await renderStory(page, "formation-cards--empty-modes", view);
    const modes = page.getByRole("combobox", { name: /位补全模式/ });
    await expect(modes).toHaveCount(5);
    await expectTextFits(modes.locator(".rt-SelectTriggerInner"));
    await modes.first().focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("option", { name: "自动" })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(modes.first()).toBeFocused();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await renderStory(page, "project-bar--autofill", view);
    await expectTextFits(page.locator(".bond-member-info .rt-Text"));
    const notice = page.locator(".bond-grand-notice");
    await expectTextFits(notice, false);
    expect(await notice.evaluate(el => el.clientHeight / parseFloat(getComputedStyle(el).lineHeight))).toBeLessThanOrEqual(3.1);
    await expect(page.getByRole("button", { name: "应用补全" })).toBeInViewport();
  });
}

async function centerOf(locator: Locator) {
  const { x, y, width, height } = (await locator.boundingBox())!;
  return { x: x + width / 2, y: y + height / 2 };
}

// Measure before either end moves. Keep the pointer down to check the preview.
async function dragOver(page: Page, source: Locator, target: Locator) {
  await source.hover();
  const start = await centerOf(source);
  const end = await centerOf(target);
  await page.mouse.down();
  await page.mouse.move(end.x, end.y, { steps: 8 });
  return { start, end };
}

for (const view of [desktop, narrow]) {
  test(`formation swap searches and selects from its own catalog ${view.width}`, async ({ page }) => {
    await renderStory(page, "formation-cards--swaps", view);
    await page.getByText("选择从者", { exact: true }).first().click();
    const dialog = page.getByRole("dialog", { name: "选择从者" });
    const search = dialog.getByRole("textbox", { name: "搜索从者" });
    const selected = dialog.getByRole("option", { selected: true });
    await search.fill("梅林");
    await expect(selected).toContainText("梅林");
    await search.fill("大雄");
    await expect(selected).toContainText("阿拉什");
    await search.press("Enter");
    await expect(dialog).toBeHidden();
    await expect(page.locator(".formation-servant-name").filter({ hasText: "阿拉什" })).toBeVisible();
  });

  for (const layout of ["list", "grid"]) {
    test(`servant wheel selects the visible ${layout} result with Enter ${view.width}`, async ({ page }) => {
      await renderStory(page, "formation-cards--swaps", view);
      await page.getByText("选择从者", { exact: true }).first().click();
      const dialog = page.getByRole("dialog", { name: "选择从者" });
      const search = dialog.getByRole("textbox", { name: "搜索从者" });
      if (layout === "grid") {
        await dialog.getByRole("button", { name: "切换为网格布局" }).click();
        await dialog.getByRole("button", { name: "调整头像大小（当前：中）" }).click();
        await search.focus();
      } else {
        await search.fill("之");
      }

      const original = dialog.getByRole("option", { name: /奥伯龙/ });
      await original.hover();
      await expect(original).toHaveAttribute("aria-selected", "true");
      await page.mouse.wheel(0, 1000);
      await expect(original).not.toBeInViewport();
      const hovered = dialog.locator('[role="option"]:hover');
      await expect(hovered).toHaveAttribute("aria-selected", "true");
      const name = layout === "grid"
        ? await hovered.getAttribute("aria-label")
        : await hovered.locator(".servant-option-name").innerText();
      await expect(search).toBeFocused();
      await page.keyboard.press("Enter");
      await expect(dialog).toBeHidden();
      await expect(page.locator(".formation-servant-name").last()).toHaveText(name!);
    });
  }

  test(`servant wheel over a grid gap drops a fully clipped selection ${view.width}`, async ({ page }) => {
    await renderStory(page, "formation-cards--swaps", view);
    await page.getByText("选择从者", { exact: true }).first().click();
    const dialog = page.getByRole("dialog");
    const search = dialog.getByRole("textbox");
    await dialog.getByRole("button", { name: "切换为网格布局" }).click();
    await dialog.getByRole("button", { name: "调整头像大小（当前：中）" }).click();
    await search.focus();

    const original = dialog.getByRole("option", { name: "奥伯龙" });
    await original.hover();
    const box = (await original.boundingBox())!;
    await page.mouse.move(box.x + box.width + 2, box.y + box.height / 2);
    const scroll = dialog.locator(".servant-list-scroll");
    // The first row ends after 10px of padding and an 88px button.
    await page.mouse.wheel(0, 97);
    await expect(scroll).toHaveJSProperty("scrollTop", 97);
    await expect(original).toHaveAttribute("aria-selected", "true");
    await page.mouse.wheel(0, 1);
    await expect(scroll).toHaveJSProperty("scrollTop", 98);
    await expect(dialog.locator('[role="option"]:hover')).toHaveCount(0);
    const selected = dialog.getByRole("option", { selected: true });
    await expect(selected).toBeInViewport({ ratio: 1 });
    const name = await selected.getAttribute("aria-label");
    await expect(search).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(dialog).toBeHidden();
    await expect(page.locator(".formation-servant-name").last()).toHaveText(name!);
  });

  test(`formation swap nonadjacent servants ${view.width}`, async ({ page }) => {
    await renderStory(page, "formation-cards--swaps", view);
    const portraits = page.locator(".formation-portrait-select");
    const middle = await centerOf(portraits.nth(1));
    const { start } = await dragOver(page, portraits.first(), portraits.nth(2));
    await expect.poll(async () => (await centerOf(portraits.nth(2))).x).toBeCloseTo(start.x, 0);
    expect(await centerOf(portraits.nth(1))).toEqual(middle);
    await page.mouse.up();
    await expect(page.locator(".formation-servant-name")).toHaveText([
      "斯卡哈·斯卡蒂", "诸葛孔明〔埃尔梅罗Ⅱ世〕", "阿尔托莉雅·潘德拉贡",
    ]);
    await expect(page.getByRole("combobox", { name: /位补全模式/ })).toHaveCount(3);
    const cards = page.locator(".slot-drag-wrapper");
    await expect(cards.first().getByLabel("冠位礼装 1：迦勒底午茶时光等 2 张")).toBeVisible();
    await expect(cards.nth(2).getByLabel("羁绊礼装：星之王冠")).toBeVisible();
    await expect(page.getByRole("dialog")).toHaveCount(0);
  });

  test(`formation swap support groups across the bond slot ${view.width}`, async ({ page }) => {
    await renderStory(page, "formation-cards--swaps", view);
    const groups = page.locator(".is-support .grand-ce-slot");
    const bond = await centerOf(groups.nth(1));
    const { start } = await dragOver(page, groups.first(), groups.last());
    await expect.poll(async () => (await centerOf(groups.last())).y).toBeCloseTo(start.y, 0);
    expect(await centerOf(groups.nth(1))).toEqual(bond);
    await page.mouse.up();
    await expect(groups.first()).toHaveAccessibleName("冠位礼装 1：蒙娜丽莎");
    await expect(groups.first().getByAltText("满破")).toHaveCount(0);
    await expect(groups.last()).toHaveAccessibleName("冠位礼装 3：迦勒底午茶时光等 2 张");
    await expect(groups.last().getByAltText("满破")).toBeVisible();
    await expect(groups.last().locator(".grand-ce-slot-stack b")).toHaveText("2");

    // Dropping on the middle slot must not snap to the nearest eligible group.
    await dragOver(page, groups.last(), groups.nth(1));
    await page.mouse.up();
    await expect(groups.first()).toHaveAccessibleName("冠位礼装 1：蒙娜丽莎");
    await expect(groups.nth(1)).toHaveAccessibleName("冠位礼装 2：诸神遗留之爱");
    await expect(groups.last().getByAltText("满破")).toBeVisible();
    await expect(page.getByRole("dialog")).toHaveCount(0);
  });

  test(`formation swap owned essence into empty slot ${view.width}`, async ({ page }) => {
    await renderStory(page, "formation-cards--swaps", view);
    const members = page.locator(".formation-portrait-select");
    const origin = await centerOf(members.first());
    const destination = await centerOf(members.nth(1));
    const source = page.getByLabel("冠位礼装：迦勒底午茶时光", { exact: true });
    const { end } = await dragOver(page, source, page.getByLabel("选择礼装", { exact: true }));
    await expect.poll(async () => Math.abs((await centerOf(source)).x - end.x)).toBeLessThan(5);
    expect(await centerOf(members.first())).toEqual(origin);
    expect(await centerOf(members.nth(1))).toEqual(destination);
    await page.mouse.up();
    const cards = page.locator(".slot-drag-wrapper");
    await expect(cards.first().getByLabel("选择冠位礼装", { exact: true })).toBeVisible();
    await expect(cards.first().getByLabel("普通礼装：迦勒底午餐时光")).toBeVisible();
    await expect(cards.nth(1).getByLabel("礼装：迦勒底午茶时光")).toBeVisible();
    await expect(page.getByRole("dialog")).toHaveCount(0);
  });
}

test("formation swap cancellation preserves selection and context menu", async ({ page }) => {
  await renderStory(page, "formation-cards--swaps", desktop);
  const portraits = page.locator(".formation-portrait-select");
  for (const action of ["cancel", "return", "outside"]) {
    const { start } = await dragOver(page, portraits.first(), portraits.nth(2));
    if (action === "cancel") await page.keyboard.press("Escape");
    if (action === "return") await page.mouse.move(start.x, start.y);
    if (action === "outside") await page.mouse.move(1, 1);
    await page.mouse.up();
    await expect(portraits.first()).toContainText("阿尔托莉雅·潘德拉贡");
    await expect(page.getByRole("dialog")).toHaveCount(0);
  }
  await portraits.first().click({ button: "right" });
  await expect(page.getByRole("menuitem", { name: "立绘设置" })).toBeVisible();
  await page.keyboard.press("Escape");
  await portraits.first().click();
  await expect(page.getByRole("dialog", { name: "选择从者" })).toBeVisible();
});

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
      if (view === desktop && dialogSizes[id]) {
        const [width, height] = dialogSizes[id];
        const box = await target.boundingBox();
        expect(box?.width).toBeCloseTo(width, 0);
        expect(box?.height).toBeCloseTo(height, 0);
      }
      await expect(target).toHaveScreenshot(name + ".png");
    });
  }
}

for (const [id, text] of [
  ["status-bar--default", "尚无运行记录"],
  ["status-bar--failed", "连接设备失败"],
  ["status-bar--stopped", "2 次 / 5 次"],
]) {
  test(`${id} dark and enlarged`, async ({ page }) => {
    await renderStory(page, id, narrow);
    if (id === "status-bar--default") await page.getByRole("button", { name: "运行状态" }).click();
    const panel = page.locator(".battle-run-status-panel");
    await expect(panel).toBeVisible();
    await expect(panel.getByRole("button", { name: "停止战斗" })).toHaveCount(0);
    await expect(panel.getByRole("button", { name: "关闭运行状态" })).toBeInViewport({ ratio: 1 });
    await expect(panel.getByText(text)).toBeInViewport();
  });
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

test("task control double-clicking resume does not stop the task", async ({ page }) => {
  await renderStory(page, "公共组件-stopafterroundbutton--paused", desktop);
  const resume = page.getByRole("button", { name: "继续任务" });
  const box = (await resume.boundingBox())!;
  await page.mouse.dblclick(box.x + 30, box.y + box.height / 2, { delay: 85 });
  await expect(page.getByRole("button", { name: "暂停任务" })).toBeEnabled();
  await page.getByRole("button", { name: "停止任务" }).click();
  await expect(page.getByRole("button", { name: "开始任务" })).toBeEnabled();
});

for (const view of [desktop, narrow]) {
  test(`task control hover and keyboard at ${view.fontScale}%`, async ({ page }) => {
    if (view === desktop) await page.emulateMedia({ reducedMotion: "no-preference" });
    await renderStory(page, "公共组件-stopafterroundbutton--running", view);
    const stop = page.getByRole("button", { name: "停止任务" });
    const pause = page.getByRole("button", { name: "暂停任务" });
    const resume = page.getByRole("button", { name: "继续任务" });
    const popup = page.locator(".task-actions-popup");
    await expect(popup).toHaveCSS("opacity", "0");
    const initial = (await stop.boundingBox())!;
    const footer = page.locator(".battle-footer");
    const beforeHover = await footer.boundingBox();
    if (view === desktop) expect(beforeHover?.height).toBe(78);
    await stop.hover();
    await expect(popup).toHaveCSS("opacity", "1");
    expect(await footer.boundingBox()).toEqual(beforeHover);
    expect(await stop.boundingBox()).toEqual(initial);
    await expectTextFits(popup.locator("strong"));
    const upper = (await pause.boundingBox())!;
    expect(upper.y + upper.height).toBeLessThan(initial.y);
    await page.mouse.move(upper.x + upper.width / 2, upper.y + upper.height / 2, { steps: 12 });
    await pause.click();
    await expect(resume).toBeEnabled();
    await expect(popup).toHaveCSS("opacity", "0");
    await expect(popup).toHaveCSS("pointer-events", "none");
    expect(await resume.boundingBox()).toEqual(initial);
    await resume.hover();
    await expect(popup).toHaveCSS("opacity", "1");
    await expectTextFits(popup.locator("strong"));
    expect((await stop.boundingBox())!.y).toBeLessThan(initial.y);
    await page.mouse.move(0, 0);
    await expect(popup).toHaveCSS("opacity", "0");
    await resume.click();
    await expect(pause).toBeEnabled();
    await page.mouse.move(0, 0);
    await page.getByRole("button", { name: "运行完当前轮次后停止" }).focus();
    await page.keyboard.press("Tab");
    await expect(stop).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(pause).toBeFocused();
    await expect(popup).toHaveCSS("opacity", "1");
    await page.keyboard.press("Enter");
    await resume.hover();
    await stop.click();
    await expect(page.getByRole("button", { name: "开始任务" })).toBeEnabled();
  });

  for (const id of [
    "公共组件-stopafterroundbutton--pausing", "公共组件-stopafterroundbutton--paused", "公共组件-stopafterroundbutton--retry",
    "automation-tasks--lottery", "automation-tasks--craft-essence", "automation-tasks--servant",
    "friend-point-summon--paused", "friend-point-summon--cleanup-paused",
    "status-bar--device-wait", "status-bar--control-retry",
  ]) {
    test(`task control ${id} at ${view.fontScale}%`, async ({ page }) => {
      await renderStory(page, id, view);
      const actions = page.locator(".battle-footer, .page-footer, .battle-controls, .battle-run-status-panel").filter({
        has: page.locator(".task-control"),
      });
      const pausing = id.endsWith("--pausing") || id === "automation-tasks--servant";
      const stopOnly = pausing || id === "公共组件-stopafterroundbutton--retry";
      const control = stopOnly
        ? actions.getByRole("button", { name: /^停止(任务)?$/ })
        : actions.locator(".task-control button").first();
      if (pausing) {
        const status = actions.getByText("正在暂停");
        const popup = actions.locator(".task-actions-popup");
        await expect(popup).toHaveCSS("opacity", "0");
        const beforeHover = await actions.boundingBox();
        await status.hover();
        await expect(popup).toHaveCSS("opacity", "1");
        expect(await actions.boundingBox()).toEqual(beforeHover);
        const stop = (await control.boundingBox())!;
        expect(stop.y + stop.height).toBeLessThan((await status.boundingBox())!.y);
        await control.hover();
        await page.mouse.move(0, 0);
        await expect(popup).toHaveCSS("opacity", "0");
      }
      await control.focus();
      if (pausing) await expect(actions.locator(".task-actions-popup")).toHaveCSS("opacity", "1");
      for (const width of [599, 601, 849, 851]) {
        await page.setViewportSize({ width, height: view.height });
        await expect(control).toBeFocused();
        const popup = actions.locator(".task-actions-popup");
        if (await popup.count()) {
          await expect(popup).toBeInViewport({ ratio: 1 });
          const main = (await actions.locator(".task-actions-main").boundingBox())!;
          const upper = (await popup.boundingBox())!;
          expect(upper.y + upper.height).toBeCloseTo(main.y);
          expect((await actions.locator(".task-actions").boundingBox())!.height).toEqual(main.height);
        }
        const info = actions.locator(".task-control-info");
        if (id.startsWith("status-bar--")) await expect(info).toBeInViewport({ ratio: 1 });
        else await expect(info).toHaveCount(0);
        for (const button of await actions.getByRole("button").all()) {
          await expect(button).toBeInViewport({ ratio: 1 });
          if (await button.isEnabled()) await button.hover({ trial: true, timeout: 2000 });
        }
        await expectTextFits(actions.locator(".stop-after-round-copy > span, .task-action-copy strong, .task-control-info, .task-actions-main > :not(.task-action-button)"), false);
      }
      if (stopOnly) {
        await page.keyboard.press("Enter");
        await expect(page.getByRole("button", { name: /^开始(任务)?$/ })).toBeEnabled();
      } else if (id.endsWith("retry")) {
        await page.keyboard.press("Enter");
        await expect(actions.getByRole("button", { name: /暂停任务|继续任务/ })).toBeEnabled();
      } else if (id === "status-bar--device-wait") {
        await page.keyboard.press("Enter");
        await expect(actions.getByRole("button", { name: "暂停任务" })).toBeEnabled();
      }
    });
  }
}

test("emulator preview supports adding, selecting and skipping", async ({ page }) => {
  await renderStory(page, "dialog-actions--emulator", desktop);
  await page.getByRole("button", { name: "添加 MuMu 安装目录" }).click();
  const installations = page.getByRole("radio", { name: /^MuMu / });
  await expect(installations).toHaveCount(2);
  await expect(installations.last()).toBeChecked();
  await page.getByRole("button", { name: "重新扫描" }).click();
  await expect(installations.last()).toBeChecked();
  await page.getByRole("radio", { name: "其他模拟器" }).click();
  await page.getByRole("button", { name: "本次跳过 MuMu 检查" }).click();
  await expect(page.getByText(/已允许下一次启动/)).toBeVisible();
});

for (const [action, confirm] of [["删除当前记录", "确认删除"], ["清空全部记录", "确认清空"]]) {
  test(`diagnostic preview supports export and ${action}`, async ({ page }) => {
    await renderStory(page, "dialog-actions--diagnostic", narrow);
    await page.getByRole("button", { name: "导出诊断包" }).click();
    await expect(page.getByRole("status")).toContainText("诊断包已保存");
    await page.getByRole("button", { name: action }).click();
    await page.getByRole("button", { name: confirm }).click();
    await expect(page.getByText("暂无诊断记录")).toBeVisible();
  });
}

test("dialog theme, focus and menus stay within their window", async ({ page, context }) => {
  const other = await context.newPage();
  await renderStory(page, "project-bar--create", narrow);
  await renderStory(other, "project-bar--delete", desktop);
  const form = page.getByRole("dialog");
  const alert = other.getByRole("alertdialog");
  await expect(form).toHaveCSS("border-radius", "3px");
  await expect(form).toHaveCSS("border-top-width", "1px");
  await expect(form).toHaveCSS("backdrop-filter", "none");
  await expect(form.getByRole("heading")).toHaveCSS("font-size", "25.5px");
  await expect(alert.getByRole("heading")).toHaveCSS("font-size", "17px");
  await expect(alert.getByRole("button", { name: "取消" })).toBeFocused();
  const cancel = form.getByRole("button", { name: "取消" });
  await cancel.hover();
  await expect(cancel).not.toHaveCSS("background-color", "rgba(0, 0, 0, 0)");
  await form.getByLabel("队伍名称").fill("");
  await expect(form.getByRole("button", { name: "新建" })).toBeDisabled();
  await form.getByLabel("队伍模式").click();
  await expectTextFits(page.getByRole("option"));
  await page.keyboard.press("Escape");
  await expect(page.getByRole("listbox")).toBeHidden();
  await expect(form).toBeVisible();
  await expect(alert).toBeVisible();
});

for (const view of [desktop, medium, compact, narrow]) {
  for (const kind of ["servant", "essence"]) {
    test(`navigate ${kind} results at ${view.fontScale}%`, async ({ page }) => {
      await renderStory(page, `formation-cards--${kind}-picker`, view);
      const dialog = page.getByRole("dialog");
      const search = dialog.getByRole("textbox");
      await expect(search).toBeFocused();
      if (kind === "essence") {
        await dialog.getByRole("button", { name: "全部类型" }).click();
        await search.focus();
      }
      const list = dialog.getByRole("listbox");
      const last = kind === "servant" ? "尼托克丽丝" : "黑之圣杯";
      for (let i = 0; i < 34; i++) await search.press("ArrowDown");
      const selected = list.getByRole("option", { selected: true });
      await expect(selected).toContainText(last);
      await expect(selected).toBeInViewport({ ratio: 0.98 });
      await expectTextFits(dialog.locator("[aria-pressed]").filter({ hasText: /.+/ }), false);
      await search.press("Enter");
      await expect(dialog).toBeHidden();
    });
  }
}

for (const view of [desktop, narrow]) {
  test(`pinned-support selection, keyboard and card at ${view.width}`, async ({ page }) => {
    await renderStory(page, "formation-cards--pinned-support-picker", view);
    const dialog = page.getByRole("dialog");
    const card = page.locator(".slot-card.is-support");
    const opener = card.locator(".formation-portrait-select");
    const first = dialog.getByRole("button", { name: /星空下的迦勒底御主/ });
    await expect(first).toBeInViewport({ ratio: 0.99 });
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(opener).toBeFocused();
    await opener.click({ button: "right" });
    await page.getByRole("menuitem", { name: "固定助战" }).click();
    const firstImage = await first.locator("img").getAttribute("src");
    await first.focus();
    await page.keyboard.press("Enter");
    await expect(dialog).toBeHidden();
    await expect(card).toHaveCSS("width", "144px");
    await expect(card).toHaveCSS("height", "438px");
    await expect(card.getByTitle("星空下的迦勒底御主")).toHaveCSS("text-overflow", "ellipsis");
    const art = card.getByRole("img");
    await expect(art).toHaveCSS("object-fit", "contain");
    await expect.poll(() => art.evaluate((image: HTMLImageElement) => image.naturalHeight > image.naturalWidth)).toBe(true);
    await expectTextFits(card.locator(".formation-servant-name"));
    const viewOriginal = card.getByRole("button", { name: "查看原始截图", exact: true });
    await viewOriginal.press("Enter");
    const savedImage = dialog.getByAltText("固定时选中的助战行");
    await expect(savedImage).toHaveAttribute("src", firstImage!);
    await expect(savedImage).toBeInViewport({ ratio: 1 });
    await savedImage.hover();
    await expect(dialog.getByRole("button", { name: "关闭" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(viewOriginal).toBeFocused();
    await card.getByTitle("玛修·基列莱特").click({ button: "right" });
    await page.getByRole("menuitem", { name: "重新选择助战" }).click();
    const second = dialog.getByRole("button", { name: /未识别.*阿尔托莉雅/ });
    const secondImage = await second.locator("img").getAttribute("src");
    await second.click();
    const unknown = card.locator(".servant-portrait").getByText("从者身份未确认");
    await expect(unknown).toBeVisible();
    await expect(art).toHaveCount(0);
    await expectTextFits(unknown, false);
    const center = await centerOf(card.locator(".servant-portrait"));
    expect(await centerOf(unknown)).toEqual(center);
    await expect(card).toHaveCSS("height", "438px");
    await unknown.hover();
    await expect(page.getByRole("tooltip")).toHaveText("无法确认是否与配置一致，请检查技能和出卡");
    await viewOriginal.click();
    await expect(savedImage).toHaveAttribute("src", secondImage!);
    await expect(dialog.getByRole("button", { name: "关闭" })).toBeInViewport({ ratio: 1 });
    await dialog.getByRole("button", { name: "关闭" }).click();
    await expect(viewOriginal).toBeFocused();
    await card.click({ button: "right" });
    await page.getByRole("menuitem", { name: "解除固定" }).click();
    await expect(card.getByRole("button", { name: "助战筛选设置" })).toBeVisible();
  });

  test(`pinned-support identity hints stay inside the card at ${view.width}`, async ({ page }) => {
    await renderStory(page, "formation-cards--pinned-support-mismatch", view);
    const support = page.locator(".slot-card.is-support");
    const top = await support.boundingBox();
    await expect(support.getByRole("img")).toBeVisible();
    await support.getByLabel("固定助战配置提醒").hover();
    await expect(page.getByRole("tooltip")).toContainText("战斗仍按斯卡哈·斯卡蒂的指令执行");
    await renderStory(page, "formation-cards--pinned-support-fallback", view);
    expect(await support.boundingBox()).toEqual(top);
    await support.getByRole("button", { name: "查看原始截图", exact: true }).focus();
    await page.keyboard.press("Tab");
    await expect(support.getByText("从者身份未确认")).toBeFocused();
    await expect(page.getByRole("tooltip")).toHaveText("无法确认是否与配置一致，请检查技能和出卡");
  });

  test(`pinned-support pause actions at ${view.width}`, async ({ page }) => {
    await renderStory(page, "status-bar--pinned-support-paused", view);
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
    const panel = page.locator(".battle-run-status-panel");
    const retry = panel.getByRole("button", { name: "重新查找" });
    const stop = panel.getByRole("button", { name: "停止战斗" });
    await expect(panel.getByText(/刷新 99 次后仍未找到/)).toBeInViewport();
    await expect(retry).toBeInViewport({ ratio: 1 });
    await expect(stop).toBeInViewport({ ratio: 1 });
    await expectTextFits(panel.getByRole("button"));
    await retry.focus();
    await page.keyboard.press("Tab");
    await expect(stop).toBeFocused();
    if (view === desktop) await page.keyboard.press("Shift+Tab");
    await page.keyboard.press("Enter");
    await expect(retry).toBeHidden();
    await expect(panel).toBeVisible();
    await expect(panel.getByText("运行状态 · 已暂停")).toHaveCount(0);
    await expect(stop).toHaveCount(view === desktop ? 1 : 0);
  });
}

test("Escape returns focus one level at a time through the support drawer", async ({ page }) => {
  await renderStory(page, "formation-cards--manage-support", compact);
  await expect(page.getByRole("textbox")).toBeFocused();
  for (const name of ["添加礼装", "配置助战礼装", "编辑助战筛选设置"]) {
    await page.keyboard.press("Escape");
    await expect(page.getByRole("button", { name, exact: true })).toBeFocused();
  }
});

for (const view of [desktop, narrow]) {
  test(`servant search keeps the matched variant in both layouts ${view.width}`, async ({ page }) => {
    await renderStory(page, "formation-cards--servant-search", view);
    const dialog = page.getByRole("dialog");
    const search = dialog.getByRole("textbox", { name: "搜索从者" });
    const selected = dialog.getByRole("option", { selected: true });
    for (const [query, name] of [
      ["284", "环抱着你的希望之星"],
      ["大雄", "阿拉什"],
      ["ml", "梅林"],
      ["oberon", "奥伯龙"],
    ]) {
      await search.fill(query);
      await expect(selected).toContainText(name);
      await expect(dialog.getByRole("option")).toHaveCount(1);
    }
    await dialog.getByRole("button", { name: "切换为网格布局" }).click();
    await expect(selected).toHaveAccessibleName("奥伯龙");
    await expect(search).toHaveValue("oberon");
    await search.press("Enter");
    await expect(dialog).toBeHidden();
  });
}

test("servant wheel over a grid gap keeps a visible selection", async ({ page }) => {
  await renderStory(page, "formation-cards--servant-grid", desktop);
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "调整头像大小（当前：中）" }).click();
  await dialog.getByRole("textbox").focus();
  const original = dialog.getByRole("option").nth(1);
  await original.hover();
  // Large portraits have 88px buttons on 96px rows. Stop in consecutive gaps.
  await page.mouse.wheel(0, 46);
  const hovered = dialog.locator('[role="option"]:hover');
  await expect(hovered).toHaveCount(0);
  await expect(original).toHaveAttribute("aria-selected", "true");
  await page.mouse.wheel(0, 96);
  await expect(original).not.toBeInViewport();
  await expect(hovered).toHaveCount(0);
  await expect(dialog.getByRole("option", { selected: true })).toBeInViewport();
});

test("servant wheel at a boundary leaves keyboard navigation and a new search in control", async ({ page }) => {
  await renderStory(page, "formation-cards--servant-picker", desktop);
  const dialog = page.getByRole("dialog");
  const search = dialog.getByRole("textbox");
  const selected = dialog.getByRole("option", { selected: true });
  await search.focus();
  await dialog.getByRole("option").nth(1).hover();
  await expect(selected).toHaveAttribute("aria-posinset", "2");
  await page.mouse.wheel(0, -100);
  for (let i = 0; i < 8; i++) await page.keyboard.press("ArrowDown");
  await expect(selected).toHaveAttribute("aria-posinset", "10");
  await expect(selected).toBeInViewport();

  await page.mouse.wheel(0, 3000);
  await expect(dialog.getByRole("option").last()).toBeInViewport();
  await page.mouse.wheel(0, 100);
  await search.fill("阿尔托");
  await expect(selected).toHaveAttribute("aria-posinset", "1");
  await expect(selected).toContainText("阿尔托莉雅·潘德拉贡");
  await expect(search).toBeFocused();

  await page.mouse.wheel(0, -100);
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await page.getByText("选择从者", { exact: true }).first().click();
  await expect(search).toBeFocused();
  await expect(search).toHaveValue("");
  await expect(selected).toHaveAttribute("aria-posinset", "1");
});

test("keyboard focus follows servant results across virtualized rows", async ({ page }) => {
  await renderStory(page, "formation-cards--servant-picker", narrow);
  const list = page.getByRole("listbox");
  const selected = list.getByRole("option", { selected: true });
  await list.getByRole("option").first().focus();
  await page.keyboard.press("Tab");
  await expect(selected).toBeFocused();
  await expect(selected).toContainText("阿尔托莉雅·卡斯特");
  for (let i = 0; i < 34; i++) await page.keyboard.press("ArrowDown");
  await expect(selected).toContainText("尼托克丽丝");
  await expect(selected).toBeFocused();
  await expect(selected).toBeInViewport({ ratio: 0.98 });
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog")).toBeHidden();
});

for (const view of [large, narrow]) {
  test(`five stars fit every portrait size at 150% in ${view.appearance} mode`, async ({ page }) => {
    await renderStory(page, "formation-cards--servant-grid", view);
    for (const size of ["中", "大", "小"]) {
      const resize = page.getByRole("button", { name: `调整头像大小（当前：${size}）` });
      await expect(resize).toBeEnabled();
      const stars = page.getByLabel("稀有度 5 星").first();
      await expect(stars).toHaveText("★★★★★");
      expect(await stars.evaluate(el => {
        const frame = el.parentElement!.getBoundingClientRect();
        const badge = el.getBoundingClientRect();
        return badge.left >= frame.left && badge.right <= frame.right && el.scrollWidth <= el.clientWidth;
      })).toBe(true);
      if (size !== "小") await resize.click();
    }
  });
}

test("resizing a picker keeps its active grid result visible", async ({ page }) => {
  await renderStory(page, "formation-cards--servant-picker", desktop);
  const picker = page.getByRole("dialog");
  await picker.getByRole("button", { name: "切换为网格布局" }).click();
  await picker.getByRole("button", { name: "调整头像大小（当前：中）" }).click();
  await page.mouse.move(0, 0);
  const search = picker.getByRole("textbox");
  for (let i = 0; i < 10; i++) await search.press("ArrowDown");
  const selected = picker.getByRole("option", { selected: true });
  await expect(selected).toHaveAccessibleName("尼托克丽丝");
  await page.setViewportSize({ width: 600, height: 500 });
  await expect(selected).toHaveAccessibleName("尼托克丽丝");
  await expect(selected).toBeInViewport({ ratio: 0.98 });
  await search.press("Enter");
  await expect(picker).toBeHidden();
});

for (const view of [desktop, compact, narrow]) {
  test(`autofill priority, editing and exclusions at ${view.width}`, async ({ page }) => {
    await renderStory(page, "project-bar--autofill-priority", view);
    const table = page.getByRole("table", { name: "补全预览" });
    const header = page.locator(".bond-header");
    const roster = header.getByRole("button", { name: /排除名单/ });
    const source = header.locator(".bond-field");
    const [listBox, sourceBox] = await Promise.all([roster.boundingBox(), source.boundingBox()]);
    expect(listBox!.x + listBox!.width).toBeLessThanOrEqual(sourceBox!.x);
    expect(Math.abs(listBox!.y - sourceBox!.y)).toBeLessThanOrEqual(2);
    async function expectAlignedActions() {
      await expectTextFits(table.locator(".bond-member-actions button"), false);
      await expectTextFits(table.locator(".bond-member-actions > button:first-child, .bond-rank-value"));
      const positions = await table.locator(".bond-member-actions").evaluateAll(rows => rows.map(row => {
        const action = row.querySelector(":scope > button:first-child")!.getBoundingClientRect();
        const rank = row.querySelector(".bond-rank-value")!.getClientRects()[0];
        const pencil = row.querySelector(":scope > button + button svg")!.getBoundingClientRect();
        const offsetY = (pencil.top + pencil.bottom - rank.top - rank.bottom) / 2;
        return { action: action.left, rank: rank.left, pencil: pencil.left, offsetY };
      }));
      expect(positions).toHaveLength(5);
      for (const column of ["action", "rank", "pencil"] as const) {
        const left = positions.map(row => row[column]);
        expect(Math.max(...left) - Math.min(...left)).toBeLessThanOrEqual(1);
      }
      for (const row of positions) expect(Math.abs(row.offsetY)).toBeLessThanOrEqual(2);
      if (view.width >= compact.width) expect(positions[0].rank - positions[0].action).toBeGreaterThan(40);
    }
    const apply = page.getByRole("button", { name: "应用补全" });
    await expect(table.getByRole("columnheader")).toHaveText(["从者", "普通礼装", "报酬提升礼装", "牵绊加成"]);
    await expect(table.locator(".bond-member .bond-art")).toHaveCount(6);
    await expect(table.locator("tr[data-priority]")).toHaveCount(2);
    await expect(table.getByRole("row").nth(1)).toContainText("迦勒底晚餐时光");
    await expect(page.getByText("3.224 → 3.968")).toBeVisible();
    expect(await page.locator(".bond-body").evaluate(el => el.scrollWidth <= el.clientWidth + 1)).toBe(true);
    await expectAlignedActions();
    await expect(apply).toBeInViewport({ ratio: 1 });
    await page.getByRole("button", { name: /梅林的牵绊加成/ }).click();
    await expect(page.getByText("阿拉什 · 梦火的引导")).toBeVisible();
    await page.getByRole("button", { name: "关闭", exact: true }).click();

    const edit = page.getByRole("button", { name: /修改梅林的牵绊等级/ });
    await edit.click();
    const editor = page.getByRole("dialog", { name: "修改牵绊等级" });
    const rank = editor.getByRole("spinbutton", { name: "当前牵绊等级" });
    await expect(rank).toBeFocused();
    await editor.getByRole("button", { name: "增加一级" }).click();
    await expect(rank).toHaveValue("11");
    await editor.getByRole("button", { name: "保存并重算" }).click();
    await expect(edit).toHaveText("牵绊 11/11");
    await expect(edit).toHaveAttribute("data-accent-color", "amber");
    await expect(table.getByRole("row").nth(2)).toContainText("已满");
    await expectAlignedActions();
    await edit.click();
    await expect(editor.getByRole("button", { name: "恢复抓包值" })).toBeInViewport({ ratio: 1 });
    await editor.getByRole("button", { name: "恢复抓包值" }).click();
    await expect(edit).toHaveText("牵绊 10/11");
    await expect(edit).toHaveAttribute("data-accent-color", "gray");

    const exclude = page.getByRole("button", { name: "排除阿拉什" });
    await exclude.click();
    await expect(exclude).toBeHidden();
    await expect(roster).toHaveAccessibleName("排除名单 2");
    await page.getByRole("button", { name: "撤销" }).click();
    await expect(exclude).toBeVisible();
    await roster.click();
    const list = page.getByRole("dialog", { name: "排除名单" });
    const remove = list.getByRole("button", { name: "从排除名单移除奥伯龙" });
    const done = list.getByRole("button", { name: "完成" });
    await expect(remove).toBeVisible();
    await expect(list.locator("input")).toHaveCount(0);
    await expect(list.getByText(/搜索|没有匹配|可排除|阿拉什|诸葛孔明/)).toHaveCount(0);
    await expect(list.getByRole("button", { name: /^排除/ })).toHaveCount(0);
    await remove.click();
    await expect(list.getByText("暂无已排除的从者")).toBeVisible();
    await expect(done).toBeFocused();
    await expect(done).toBeInViewport({ ratio: 1 });
    await page.keyboard.press("Escape");
    await expect(roster).toBeFocused();
    await expect(roster).toHaveAccessibleName("排除名单 0");
    await expect(apply).toBeInViewport({ ratio: 1 });
    await apply.click();
    await expect(table).toBeHidden();
  });
}

for (const view of [desktop, narrow]) {
  test(`autofill exclusions without captures at ${view.width}`, async ({ page }) => {
    await renderStory(page, "project-bar--autofill-no-capture", view);
    const list = page.getByRole("dialog", { name: "排除名单" });
    const remove = list.getByRole("button", { name: "从排除名单移除阿拉什" });
    const remaining = list.getByRole("button", { name: "从排除名单移除奥伯龙" });
    await expect(list.getByText(/Cost 3$/)).toBeVisible();
    await expect(list.getByText(/Cost 16$/)).toBeVisible();
    await expect(remove).toBeInViewport({ ratio: 1 });
    await remove.click();
    await expect(remove).toHaveCount(0);
    await expect(remaining).toBeEnabled();
    await expect(list.locator("button:focus")).toHaveAccessibleName(/^(从排除名单移除奥伯龙|完成)$/);
    await list.getByRole("button", { name: "完成" }).click();
    const roster = page.getByRole("button", { name: "排除名单 1" });
    await expect(roster).toBeFocused();
    await expect(page.getByRole("button", { name: "前往数据抓包" })).toBeEnabled();
    await expect(page.getByRole("combobox", { name: "游戏数据" })).toHaveCount(0);
    await roster.click();
    await expect(remaining).toBeVisible();
    await expect(remove).toHaveCount(0);
  });
}

test("autofill JP long names and Mash at 150%", async ({ page }) => {
  await renderStory(page, "project-bar--autofill-jp", narrow);
  const cost = page.getByRole("button", { name: "更改 Cost" });
  await cost.click();
  await page.getByRole("button", { name: "更改并重新计算" }).click();
  await expect(page.getByText("圣骑士 · 16 Cost")).toBeVisible();
  const edit = page.getByRole("button", { name: /修改諸葛孔明/ });
  await edit.click();
  await page.getByRole("button", { name: "增加一级" }).click();
  await page.getByRole("button", { name: "保存并重算" }).click();
  await expect(edit).toHaveText("牵绊 15/15");
  await expect(edit).toHaveAttribute("data-accent-color", "amber");
  await expect(page.getByText("圣骑士 · 16 Cost")).toBeVisible();
  await expect(page.getByRole("button", { name: "应用补全" })).toBeInViewport({ ratio: 1 });
  await page.getByRole("button", { name: "排除マシュ・キリエライト" }).click();
  await page.getByRole("button", { name: "排除名单 2" }).click();
  await expect(page.getByRole("dialog", { name: "排除名单" }).getByText(/Cost 0$/)).toBeVisible();
});

test("large text keeps team settings and autofill actions reachable", async ({ page }) => {
  await renderStory(page, "project-bar--settings", narrow);
  const close = page.getByRole("button", { name: "关闭队伍设置" });
  await page.getByRole("button", { name: "高级设置" }).click();
  await page.getByRole("combobox", { name: "队伍技能使用确认" }).click();
  await expect(page.getByRole("option").first()).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(close).toBeInViewport();
  await close.click();
  await renderStory(page, "project-bar--autofill", narrow);
  const source = page.getByRole("combobox", { name: "游戏数据" });
  await source.click();
  await page.getByRole("option").last().click();
  await expect(page.getByRole("row")).toHaveCount(7);
  await page.getByRole("button", { name: "更改 Cost" }).click();
  const confirmation = page.getByRole("alertdialog");
  await expect(confirmation.getByRole("button", { name: "取消" })).toBeFocused();
  // Radix focuses cancel before the new layer starts handling outside interactions.
  await expect(confirmation).toHaveCSS("pointer-events", "auto");
  await page.keyboard.press("Escape");
  await expect(confirmation).toBeHidden();
  await expect(page.getByRole("button", { name: "应用补全" })).toBeInViewport({ ratio: 1 });
  await page.getByRole("button", { name: "取消" }).click();
  await expect(page.getByRole("dialog")).toBeHidden();
});

test("a dialog opened via a menu returns focus to the team actions", async ({ page }) => {
  await renderStory(page, "project-bar--create", desktop);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: "队伍操作" })).toBeFocused();
});

test("closing the group editor and manager restores their respective triggers", async ({ page }) => {
  await renderStory(page, "project-bar--manage", desktop);
  const create = page.getByRole("button", { name: "新建分组" });
  await create.click();
  const editor = page.getByRole("dialog", { name: "新建分组" });
  await expect(editor).toHaveCSS("pointer-events", "auto");
  await expect(editor.getByRole("textbox")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(create).toBeFocused();
  await page.getByRole("button", { name: "完成" }).click();
  await expect(page.getByRole("button", { name: "极级种火 · 三回合" })).toBeFocused();
});

test("team context actions restore focus inside the manager", async ({ page }) => {
  await renderStory(page, "project-bar--manage", desktop);
  const row = page.getByRole("button", { name: /宝物库 · 极级/ });
  for (const name of ["重命名队伍", "删除队伍"]) {
    await row.click({ button: "right" });
    await page.getByRole("menuitem", { name }).click();
    const child = page.getByRole(name === "删除队伍" ? "alertdialog" : "dialog", { name });
    await expect(child).toHaveCSS("pointer-events", "auto");
    await page.keyboard.press("Escape");
    await expect(child).toBeHidden();
    await expect(row).toBeFocused();
  }
  await row.click({ button: "right" });
  await page.getByRole("menuitem", { name: "删除队伍" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "删除", exact: true }).click();
  await expect(page.getByRole("button", { name: "完成" })).toBeFocused();
});
