import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { DebugPage, type DebugPageProps } from "../DebugPage";
import type { CraftEssence } from "../../../types/craftEssence";
import type { Servant } from "../../../types/servant";
import { invoke } from "@tauri-apps/api/core";

vi.mock("../../team/useCraftEssencePickerData", () => ({
  useCraftEssencePickerData: vi.fn((catalog: CraftEssence[]) => ({
    craftEssences: catalog, recommendedIds: catalog.map((ce) => ce.id),
    bonusDetails: {}, emptyReason: null, loading: false, error: null,
  })),
}));

vi.mock("@tauri-apps/api/webviewWindow", () => ({
  WebviewWindow: class {
    static getByLabel = vi.fn(async () => null);
    once = vi.fn();
  },
}));

const SERVANTS: Servant[] = [
  {
    id: 150,
    variantKey: "150",
    name_cn: "梅林",
    name_jp: "マーリン",
    name_en: "Merlin",
    class: "Caster",
    rarity: 5,
    noblePhantasmName: "永久关闭的理想乡",
  },
  {
    id: 284,
    variantKey: "284",
    name_cn: "阿尔托莉雅·卡斯特",
    name_jp: "アルトリア・キャスター",
    name_en: "Altria Caster",
    class: "Caster",
    rarity: 5,
    noblePhantasmName: "真圆集",
  },
  {
    id: 418,
    variantKey: "418:1",
    name_cn: "星之希耶尔",
    name_jp: "スターシエル",
    name_en: "Star Ciel",
    class: "Moon Cancer",
    rarity: 5,
    noblePhantasmName: "原理血戒·断头台",
  },
];

const CRAFT_ESSENCES: CraftEssence[] = [
  { id: 1, rarity: 5, category: "normal", name: "万华镜" },
  { id: 2, rarity: 5, category: "normal", name: "黑之圣杯" },
];

describe("DebugPage", () => {
  // The page remembers its last view/inputs via backend preferences; clear the
  // legacy localStorage keys so one test cannot change another test's start state.
  beforeEach(() => {
    try {
      window.localStorage?.removeItem("mash.debugPagePrefs.v1");
      window.localStorage?.removeItem("mash.debugCanvasMaskOpacity.v1");
    } catch {
      // Some runners do not provide localStorage; nothing to clear.
    }
  });

  function renderDebugPage(extraProps: Partial<DebugPageProps> = {}) {
    renderWithTheme(
      <DebugPage
        onBack={() => {}}
        server="CN"
        assetRevision={0}
        servants={SERVANTS}
        craftEssences={CRAFT_ESSENCES}
        defaultCardServantIds={[]}
        {...extraProps}
      />
    );
    return screen.findByRole("button", { name: "截取画面" });
  }

  function mockDebugPageBootstrap(
    handler: (cmd: string, args?: unknown) => Promise<unknown> | unknown
  ) {
    vi.mocked(invoke).mockImplementation(async (cmd, args) => {
      switch (cmd) {
        case "debug_get_cv_config":
          return { screens: {} };
        case "debug_list_template_files":
        case "debug_list_servant_assets":
          return [];
        case "debug_get_runner_coordinates":
          return { groups: [] };
        case "get_command_codes":
          return (await handler(cmd, args)) ?? { status: "ready", entries: [] };
        default:
          return handler(cmd, args);
      }
    });
  }

  it("offers the digit-region toggle only in the canvas view", async () => {
    mockDebugPageBootstrap(() => null);
    const user = userEvent.setup();
    await renderDebugPage();

    // The standalone 数字识别区域 row was removed; the trigger lives in the
    // coordinate-overlay bar under the canvas, so the tools view has none.
    expect(screen.queryByText("数字识别区域")).toBeNull();
    expect(screen.queryByRole("checkbox", { name: "数字取值位置" })).toBeNull();

    await user.click(screen.getByRole("button", { name: "调试画面" }));
    expect(
      screen.getByRole("checkbox", { name: "数字取值位置" })
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "工具" }));
    expect(screen.queryByRole("checkbox", { name: "数字取值位置" })).toBeNull();
  });

  it("loads the current account's debug preferences without inheriting the legacy browser values", async () => {
    // jsdom's opaque origin has no localStorage; provide one just for this test
    // so the legacy value exists but must still be ignored.
    const legacyStore = new Map<string, string>([[
      "mash.debugPagePrefs.v1",
      JSON.stringify({ showDigitRecognitionRegions: true }),
    ]]);
    const originalStorage = Object.getOwnPropertyDescriptor(window, "localStorage");
    Object.defineProperty(window, "localStorage", {
      configurable: true,
      value: {
        getItem: (key: string) => legacyStore.get(key) ?? null,
        setItem: (key: string, value: string) => { legacyStore.set(key, value); },
        removeItem: (key: string) => { legacyStore.delete(key); },
      },
    });
    try {
      mockDebugPageBootstrap((cmd) => cmd === "load_debug_page_preferences"
        ? { saved: null, useLegacyPreferences: false }
        : undefined);
      const user = userEvent.setup();
      await renderDebugPage();
      // 数字取值位置 only lives in the canvas view; the legacy browser value
      // must not turn it on for this account.
      await user.click(screen.getByRole("button", { name: "调试画面" }));
      expect(screen.getByRole("checkbox", { name: "数字取值位置" })).not.toBeChecked();
    } finally {
      if (originalStorage) {
        Object.defineProperty(window, "localStorage", originalStorage);
      } else {
        delete (window as { localStorage?: Storage }).localStorage;
      }
    }
  });

  it("renders live scrcpy frames as data URLs for dynamic preview", async () => {
    const user = userEvent.setup();
    mockDebugPageBootstrap((cmd) => {
      if (cmd === "debug_stream_frame") {
        return {
          jpegBase64: "ZmFrZS1qcGVn",
          width: 1920,
          height: 1080,
          screen: null,
          score: null,
          timestampMs: 1,
        };
      }
      return null;
    });

    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "动态读取画面" }));
    const img = await screen.findByRole("img", { name: "screenshot" });
    expect(img).toHaveAttribute("src", "data:image/jpeg;base64,ZmFrZS1qcGVn");
  });

  it("stops live frame polling while dynamic preview is paused", async () => {
    const user = userEvent.setup();
    let frameIndex = 0;
    mockDebugPageBootstrap((cmd) => {
      if (cmd === "debug_stream_frame") {
        frameIndex += 1;
        return {
          jpegBase64: `ZnJhbWUt${frameIndex}`,
          width: 1920,
          height: 1080,
          screen: null,
          score: null,
          timestampMs: frameIndex,
        };
      }
      return null;
    });

    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "动态读取画面" }));
    await screen.findByRole("img", { name: "screenshot" });

    await user.click(screen.getByRole("button", { name: "暂停" }));
    const callsAfterPause = vi
      .mocked(invoke)
      .mock.calls.filter(([cmd]) => cmd === "debug_stream_frame").length;

    await new Promise((resolve) => window.setTimeout(resolve, 250));

    expect(
      vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "debug_stream_frame")
    ).toHaveLength(callsAfterPause);

    await user.click(screen.getByRole("button", { name: "继续" }));
    await waitFor(() =>
      expect(
        vi.mocked(invoke).mock.calls.filter(
          ([cmd]) => cmd === "debug_stream_frame"
        ).length
      ).toBeGreaterThan(callsAfterPause)
    );
  });

  it("runs dynamic NP detection through the live command", async () => {
    const user = userEvent.setup();
    mockDebugPageBootstrap((cmd) => {
      if (cmd === "debug_read_noble_phantasm_gauges_live") {
        return [
          {
            slot: 1,
            ready: true,
            edgeFrac: 0,
            stdBgr: 0,
            readySource: "glow",
            gaugeDigitCount: 3,
            cardReady: false,
            gaugeRegion: { x: 0.429, y: 0.913, w: 0.0297, h: 0.0278 },
            npGlowRegion: { x: 0.482, y: 0.94, w: 0.00625, h: 0.01111 },
            npGlowScore: 0.62,
            npGlowReady: true,
            gaugeDigitModelLabels: ["1", "0", "0"],
            turnCountModelLabel: "4",
          },
        ];
      }
      return null;
    });

    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "动态检测宝具" }));

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "debug_read_noble_phantasm_gauges_live"
      )
    );
    expect(await screen.findByText(/宝具卡 not ready/)).toBeInTheDocument();
    expect(screen.getByText(/宝具条端帽 0\.620/)).toBeInTheDocument();
    expect(screen.getByText(/模型当前回合：4/)).toBeInTheDocument();
    expect(screen.getByText(/模型 百\/十\/个 1 \/ 0 \/ 0/)).toBeInTheDocument();
  });

  it("selects command-card candidates by searchable Chinese servant name", async () => {
    const user = userEvent.setup();
    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "添加从者" }));
    await user.type(screen.getByPlaceholderText("搜索从者名称、别名或宝具"), "梅");
    await user.click(screen.getByRole("option", { name: /梅林/ }));

    expect(screen.getByRole("button", { name: "梅林" })).toBeInTheDocument();
    expect(screen.queryByPlaceholderText(/候选从者 id/)).not.toBeInTheDocument();
  });

  it("applies a saved team's support configuration to the debug fields", async () => {
    const user = userEvent.setup();
    mockDebugPageBootstrap((cmd) => {
      if (cmd === "debug_capture") {
        return {
          imagePath: "/tmp/debug.png",
          screen: "SupportSelect",
          score: 0.95,
          screenSize: { w: 1920, h: 1080 },
        };
      }
      return null;
    });
    renderDebugPage({
      projects: [
        {
          id: "p1",
          name: "常用队伍",
          supportServantId: 284,
          supportServantVariantKey: "284",
          supportGrandMode: true,
          supportStarMapScoreMin: 40,
          supportGrandStarMapScoreMin: 12,
          slots: [
            { id: "slot-0", type: "servant", servantId: 150 },
            {
              id: "slot-1",
              type: "support",
              servantId: null,
              craftEssenceIds: [2],
              craftEssenceMlbRequired: false,
            },
          ],
        },
      ],
    });

    await user.click(await screen.findByRole("combobox", { name: "助战队伍配置" }));
    await user.click(await screen.findByRole("option", { name: "常用队伍" }));

    expect(
      await screen.findByRole("button", { name: "阿尔托莉雅·卡斯特" })
    ).toBeInTheDocument();
    expect(document.body.textContent).toContain("套用队伍「常用队伍」的助战配置");

    expect(document.body.textContent).toContain("星图≥40");
    await user.click(screen.getByRole("button", { name: "设置" }));
    expect(screen.getByRole("spinbutton", { name: "星图分值" })).toHaveValue(40);
  });

  it("picks a template key from the list and previews its PNG", async () => {
    const user = userEvent.setup();
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      switch (cmd) {
        case "debug_get_cv_config":
          return { screens: {} };
        case "debug_list_template_files":
          return [
            { templateKey: "battle/attack_button", path: "/tmp/t/a.png" },
            { templateKey: "battle/battle_action_menu", path: "/tmp/t/b.png" },
          ];
        case "debug_list_servant_assets":
          return [];
        case "debug_get_runner_coordinates":
          return { groups: [] };
        case "debug_read_template_image":
          return {
            templateKey: "battle/attack_button",
            path: "/tmp/templates/battle/attack_button.png",
            dataUrl: "data:image/png;base64,AAAA",
            sizeBytes: 12,
          };
        default:
          return null;
      }
    });
    await renderDebugPage();

    await user.click(
      await screen.findByRole("button", { name: "选择模板 key" })
    );
    await user.click(
      await screen.findByRole("option", { name: "battle/attack_button" })
    );
    expect(
      screen.getByRole("button", { name: "battle/attack_button" })
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "预览" }));

    expect(
      await screen.findByRole("img", { name: "模板 battle/attack_button" })
    ).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("debug_read_template_image", {
      templateKey: "battle/attack_button",
    });
  });

  it("draws coordinate overlays from group checkboxes without a master switch", async () => {
    const user = userEvent.setup();
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      switch (cmd) {
        case "debug_get_cv_config":
          return { screens: {} };
        case "debug_list_template_files":
        case "debug_list_servant_assets":
          return [];
        case "debug_get_runner_coordinates":
          return {
            groups: [
              {
                id: "battle",
                label: "战斗",
                points: [
                  { label: "点击攻击按钮", point: { x: 0.8, y: 0.82 } },
                ],
                regions: [],
              },
            ],
          };
        default:
          return null;
      }
    });
    await renderDebugPage();
    await user.click(screen.getByRole("button", { name: "调试画面" }));

    const group = await screen.findByRole("checkbox", { name: "战斗" });
    expect(screen.queryByRole("checkbox", { name: "坐标叠层" })).toBeNull();
    expect(group).not.toBeChecked();

    await user.click(group);

    expect(screen.getByRole("checkbox", { name: "战斗" })).toBeChecked();
  });

  it("selects the optional support craft essence by searchable name", async () => {
    const user = userEvent.setup();
    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "设置" }));
    await user.click(screen.getByRole("button", { name: "配置助战礼装" }));
    await user.type(screen.getByPlaceholderText("搜索礼装名称"), "黑");
    await user.click(screen.getByRole("option", { name: /黑之圣杯/ }));
    await user.click(screen.getByRole("button", { name: "应用并关闭" }));

    expect(screen.queryByPlaceholderText(/礼装 id/)).not.toBeInTheDocument();
    expect(document.body.textContent).toContain("礼装满破");
  });

  it("uses the selected servant variant for support metadata and OCR", async () => {
    const user = userEvent.setup();
    mockDebugPageBootstrap((cmd) => {
      if (cmd === "debug_capture") {
        return {
          imagePath: "/tmp/debug.png",
          screen: "SupportSelect",
          score: 0.95,
          screenSize: { w: 1920, h: 1080 },
        };
      }
      if (cmd === "get_servant_metadata") {
        return {
          id: 418,
          name: "星之希耶尔",
          names: [
            "谜之代行者C.I.E.L",
            "教教我吧！希耶尔老师",
            "星之希耶尔",
          ],
          npNames: ["第七圣典·断罪死", "原理血戒·断头台"],
        };
      }
      if (cmd === "debug_find_supports") {
        return {
          supports: [
            {
              rowRegion: { x: 0.1, y: 0.2, w: 0.7, h: 0.2 },
              tap: { x: 0.7, y: 0.3 },
              nameText: "星之希耶尔",
              nameScore: 0.98,
              nameRegion: { x: 0.2, y: 0.2, w: 0.2, h: 0.05 },
              npText: "原理血戒·断头台",
              npScore: 0.96,
              npRegion: { x: 0.2, y: 0.27, w: 0.3, h: 0.05 },
              npMatchedName: "原理血戒·断头台",
              servantLevel: 120,
              starMapScore: 62,
              grandStarMapScore: 16,
              scoreText: "62/+16",
              scoreFilterPassed: true,
              elapsedMs: 321,
            },
          ],
          diagnostics: {
            listRegion: { x: 0, y: 0, w: 1, h: 1 },
            nameCandidates: [],
            npCandidates: [],
            fragmentCount: 0,
          },
          scoreFilter: {
            grandMode: true,
            starMapScoreMin: 62,
            grandStarMapScoreMin: 16,
          },
        };
      }
      return null;
    });

    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "选择助战从者" }));
    await user.type(
      screen.getByPlaceholderText("搜索从者名称、别名或宝具"),
      "星之希耶尔"
    );
    await user.click(screen.getByRole("option", { name: /星之希耶尔/ }));
    await user.click(screen.getByRole("button", { name: "截取画面" }));
    await user.click(screen.getByRole("button", { name: "设置" }));
    await user.type(screen.getByRole("spinbutton", { name: "星图分值" }), "62");
    await user.click(screen.getByRole("switch", { name: "冠位从者" }));
    await user.type(
      screen.getByRole("spinbutton", { name: "冠位星图分值" }),
      "16"
    );
    await user.click(screen.getByRole("button", { name: "应用并关闭" }));
    await user.click(screen.getByRole("button", { name: "识别助战" }));

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("get_servant_metadata", {
        id: 418,
        variantKey: "418:1",
      })
    );
    expect(await screen.findByText(/tap \(0\.700, 0\.300\) · 321 ms/)).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith(
      "debug_find_supports",
      expect.objectContaining({
        servantId: 418,
        servantVariantKey: "418:1",
        supportGrandMode: true,
        supportStarMapScoreMin: 62,
        supportGrandStarMapScoreMin: 16,
        releaseOcr: false,
      })
    );
    expect(
      await screen.findByText("宝具候选: 第七圣典·断罪死 / 原理血戒·断头台")
    ).toBeInTheDocument();
    expect(await screen.findByText(/星图分值：62 \/ 16/)).toHaveTextContent(
      "✓ 达标"
    );
    expect(await screen.findByText("从者等级：120")).toBeInTheDocument();
  });

  it("opts into releasing the OCR worker for support recognition", async () => {
    const user = userEvent.setup();
    mockDebugPageBootstrap((cmd) => {
      if (cmd === "debug_capture") {
        return {
          imagePath: "/tmp/debug.png",
          screen: "SupportSelect",
          score: 0.95,
          screenSize: { w: 1920, h: 1080 },
        };
      }
      if (cmd === "get_servant_metadata") {
        return {
          id: 418,
          name: "星之希耶尔",
          names: ["星之希耶尔"],
          npNames: ["原理血戒·断头台"],
        };
      }
      if (cmd === "debug_find_supports") {
        return {
          supports: [],
          diagnostics: {
            listRegion: { x: 0, y: 0, w: 1, h: 1 },
            nameCandidates: [],
            npCandidates: [],
            fragmentCount: 0,
          },
          scoreFilter: {
            grandMode: false,
            starMapScoreMin: null,
            grandStarMapScoreMin: null,
          },
        };
      }
      return null;
    });

    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "选择助战从者" }));
    await user.type(
      screen.getByPlaceholderText("搜索从者名称、别名或宝具"),
      "星之希耶尔"
    );
    await user.click(await screen.findByRole("option", { name: /星之希耶尔/ }));
    await user.click(screen.getByRole("button", { name: "截取画面" }));
    await user.click(screen.getByRole("checkbox", { name: "识别后释放 OCR" }));
    await user.click(screen.getByRole("button", { name: "识别助战" }));

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "debug_find_supports",
        expect.objectContaining({ releaseOcr: true })
      )
    );
  });

  it("includes card colors, owners, support markers, and portrait similarity in debug summaries", async () => {
    const user = userEvent.setup();
    mockDebugPageBootstrap((cmd) => {
      if (cmd === "debug_capture") {
        return {
          imagePath: "/tmp/debug.png",
          screen: "Attack",
          score: 0.95,
          screenSize: { w: 1080, h: 1920 },
        };
      }
      if (cmd === "debug_find_command_cards") {
        return { cards: [
          {
            slot: 1,
            x: 0.3,
            y: 0.6,
            cardRegion: { x: 0.2, y: 0.46, w: 0.2, h: 0.4 },
            faceRegion: { x: 0.24, y: 0.55, w: 0.1, h: 0.14 },
            suit: "a",
            servantId: 150,
            ascension: 1,
            faceScore: 0.88,
            isSupport: true,
            isStunned: true,
          },
          {
            slot: 2,
            x: 0.5,
            y: 0.6,
            cardRegion: { x: 0.4, y: 0.46, w: 0.2, h: 0.4 },
            faceRegion: { x: 0.44, y: 0.55, w: 0.1, h: 0.14 },
            suit: "q",
            isStunned: false,
          },
        ], checks: [], screen: "attack" };
      }
      return null;
    });

    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "截取画面" }));
    await user.click(screen.getByRole("button", { name: "识别指令卡" }));

    const summary = await screen.findByText(/识别到 2 张指令卡/);
    expect(summary.textContent).toBe(
      "识别到 2 张指令卡\nC2 蓝卡 · 梅林 · 助战 · 无法行动 · 头像模板 1 · 头像相似度 0.88\nC3 绿卡 · 未识别从者",
    );
  });

  it("verifies multiple configured command cards and drops a stale response after editing", async () => {
    const user = userEvent.setup();
    const red = { servantId: 150, suit: "b", commandCodeId: 8400120 };
    const green = { servantId: 150, suit: "q", commandCodeId: 8400140 };
    const region = { x: 0.2, y: 0.46, w: 0.2, h: 0.4 };
    const result = {
      cards: [{
        slot: 1, x: 0.3, y: 0.6, cardRegion: region, faceRegion: region,
        suit: "b", servantId: 150, critChance: 70, isStunned: false,
        commandCode: { id: red.commandCodeId, score: 0.94, region },
      }, {
        slot: 2, x: 0.5, y: 0.6, cardRegion: region, faceRegion: region,
        suit: "q", isStunned: true,
        commandCode: { id: green.commandCodeId, score: 0.91, region },
      }],
      checks: [
        { condition: red, templateAvailable: true, matchedSlots: [1], unconfirmedOwnerSlots: [] },
        { condition: green, templateAvailable: true, matchedSlots: [], unconfirmedOwnerSlots: [2] },
      ],
      screen: "attack",
    };
    let checksStarted = 0;
    let resolveLate: (value: typeof result) => void = () => {};
    const late = new Promise<typeof result>((resolve) => { resolveLate = resolve; });
    mockDebugPageBootstrap((cmd) => {
      if (cmd === "get_command_codes") return {
        status: "ready",
        entries: [
          { id: red.commandCodeId, collectionNo: 12, name: "第一位从者" },
          { id: green.commandCodeId, collectionNo: 14, name: "人理的纹章" },
        ],
      };
      if (cmd === "debug_capture") return { imagePath: "/tmp/debug.png", screen: "Attack", score: 0.95 };
      if (cmd === "debug_find_command_cards") return checksStarted++ === 0 ? result : late;
      return null;
    });
    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "选择条件从者" }));
    await user.click(screen.getByRole("option", { name: /梅林/ }));
    await user.click(screen.getByRole("combobox", { name: "选择纹章" }));
    await user.click(await screen.findByRole("option", { name: /第一位从者/ }));
    await user.click(screen.getByRole("button", { name: "添加条件" }));
    await user.click(screen.getByRole("combobox", { name: "条件卡色" }));
    await user.click(await screen.findByRole("option", { name: "绿卡" }));
    await user.click(screen.getByRole("combobox", { name: "选择纹章" }));
    await user.click(await screen.findByRole("option", { name: /人理的纹章/ }));
    await user.click(screen.getByRole("button", { name: "添加条件" }));
    await user.click(screen.getByRole("button", { name: "截取画面" }));
    await user.click(screen.getByRole("button", { name: "识别指令卡" }));

    expect(await screen.findByText("找到 · C2")).toBeInTheDocument();
    expect(screen.getByText("无法确认从者 · C3")).toBeInTheDocument();
    expect(screen.queryByText("未找到")).not.toBeInTheDocument();
    expect(screen.getByText(/暴击 70%/)).toBeInTheDocument();
    const summary = screen.getByText(/识别到 2 张指令卡/);
    expect(summary.textContent).toContain("C2 红卡 · 梅林 · 纹章 第一位从者 · 纹章相似度 0.94");
    expect(summary.textContent).toContain("C3 绿卡 · 未识别从者 · 无法行动 · 纹章 人理的纹章 · 纹章相似度 0.91 · 无法确认从者");
    expect(invoke).toHaveBeenCalledWith("debug_find_command_cards", {
      servantIds: [], conditions: [red, green],
    });

    // Command-code badges are coordinate overlays drawn on the canvas view.
    await user.click(screen.getByRole("button", { name: "调试画面" }));
    expect(screen.getByRole("img", { name: "C2 纹章命中" })).toBeInTheDocument();
    expect(screen.getByRole("img", { name: "C3 纹章候选" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "工具" }));

    await user.click(screen.getByRole("button", { name: "识别指令卡" }));
    await user.click(screen.getByRole("button", { name: "移除条件 1" }));
    await act(async () => { resolveLate(result); });
    expect(screen.queryByText("找到 · C2")).not.toBeInTheDocument();
    expect(screen.getByText("待验证")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "调试画面" }));
    expect(screen.queryByRole("img", { name: "C2 纹章命中" })).not.toBeInTheDocument();
  });

  it("gives version-specific catalog recovery and retries without leaving the debug page", async () => {
    const user = userEvent.setup();
    let attempts = 0;
    mockDebugPageBootstrap((cmd) => {
      if (cmd !== "get_command_codes") return null;
      attempts += 1;
      if (attempts === 1) return { status: "missing", installedVersion: 22 };
      if (attempts === 2) return { status: "unreadable", installedVersion: 23 };
      if (attempts === 3) return Promise.reject(new Error("IPC unavailable"));
      return { status: "ready", entries: [{ id: 8400120, collectionNo: 12, name: "第一位从者" }] };
    });
    await renderDebugPage();

    expect(await screen.findByText(/缺少纹章目录.*v22→v23/)).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "选择纹章" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "重试读取目录" }));
    expect(await screen.findByText(/纹章目录无法读取.*已安装 v23/)).toBeInTheDocument();
    expect(screen.queryByText(/v22→v23/)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "重试读取目录" }));
    expect(await screen.findByText("无法获取纹章目录。")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "重试读取目录" }));
    await user.click(screen.getByRole("combobox", { name: "选择纹章" }));
    expect(await screen.findByRole("option", { name: /第一位从者/ })).toBeInTheDocument();
  });

  it.each([
    { captured: "Battle", outcome: "other", notice: "请重新截取选卡画面。", status: "待验证" },
    { captured: "Unknown", outcome: "unknown", notice: "无法确认画面类型，请手动检查或重新截图。", status: "待手动确认" },
    { captured: "Attack", outcome: "attack", notice: null, status: "未找到" },
  ])("diagnoses a $captured screenshot without inventing match results", async ({ captured, outcome, notice, status }) => {
    const user = userEvent.setup();
    const condition = { servantId: 150, suit: "b", commandCodeId: 8400120 };
    const region = { x: 0.2, y: 0.46, w: 0.2, h: 0.4 };
    mockDebugPageBootstrap((cmd) => {
      if (cmd === "get_command_codes") {
        return { status: "ready", entries: [{ id: 8400120, collectionNo: 12, name: "第一位从者" }] };
      }
      if (cmd === "debug_capture") return { imagePath: "/tmp/debug.png", screen: captured, score: 0.95 };
      if (cmd === "debug_find_command_cards") {
        return {
          screen: outcome,
          cards: outcome === "other" ? [] : [{
            slot: 0, x: 0.3, y: 0.6, cardRegion: region, faceRegion: region, suit: "b", isStunned: false,
          }],
          checks: outcome === "other" ? [] : [{
            condition, templateAvailable: true, matchedSlots: [], unconfirmedOwnerSlots: [],
          }],
        };
      }
      return null;
    });
    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "选择条件从者" }));
    await user.click(await screen.findByRole("option", { name: /梅林/ }));
    await user.click(screen.getByRole("combobox", { name: "选择纹章" }));
    await user.click(await screen.findByRole("option", { name: /第一位从者/ }));
    await user.click(screen.getByRole("button", { name: "添加条件" }));
    await user.click(screen.getByRole("button", { name: "截取画面" }));
    await user.click(screen.getByRole("button", { name: "识别指令卡" }));

    if (notice) expect(await screen.findByText(notice)).toBeInTheDocument();
    expect(await screen.findByText(status)).toBeInTheDocument();
    if (outcome !== "attack") expect(screen.queryByText("未找到")).not.toBeInTheDocument();
    if (outcome !== "other") expect(screen.getByText(/识别到 1 张指令卡/)).toBeInTheDocument();
  });

  it("prints the raw template match center after a successful probe", async () => {
    const user = userEvent.setup();
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      switch (cmd) {
        case "debug_get_cv_config":
          return { screens: {} };
        case "debug_list_template_files":
          return [{ templateKey: "shared/test", path: "/tmp/templates/shared/test.png" }];
        case "debug_list_servant_assets":
          return [];
        case "debug_get_runner_coordinates":
          return { groups: [] };
        case "debug_capture":
          return {
            imagePath: "/tmp/debug.png",
            screen: "CraftEssenceEnhancement",
            score: 0.95,
            screenSize: { w: 1920, h: 1080 },
          };
        case "debug_find_element":
          return {
            found: true,
            x: 0.888,
            y: 0.145,
            score: 0.998,
            region: { x: 0.868, y: 0.129, w: 0.04, h: 0.034 },
          };
        default:
          return null;
      }
    });

    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "截取画面" }));
    await user.click(screen.getByRole("button", { name: "选择模板 key" }));
    await user.click(
      await screen.findByRole("option", { name: "shared/test" })
    );
    await user.click(screen.getByRole("button", { name: "查找" }));

    expect(
      await screen.findByText(
        "命中: shared/test | score=0.998 | 中心=(0.888, 0.145)"
      )
    ).toBeInTheDocument();
    // 调试构建下，匹配历史会附带这一步的耗时。
    expect(screen.getByText(/阈值 0\.80 · \d+ ms/)).toBeInTheDocument();
  });

  it("switches between the embedded canvas and the option rows", async () => {
    mockDebugPageBootstrap(() => null);
    const user = userEvent.setup();
    await renderDebugPage();

    const body = () =>
      document.querySelector(".debug-body") as HTMLElement | null;

    expect(await screen.findByText("原始模板探针")).toBeInTheDocument();
    expect(screen.queryByText("点击 截取画面 开始")).not.toBeInTheDocument();
    expect(body()?.classList.contains("debug-body-canvas")).toBe(false);

    await user.click(screen.getByRole("button", { name: "调试画面" }));
    expect(screen.getByText("点击 截取画面 开始")).toBeInTheDocument();
    expect(body()?.classList.contains("debug-body-canvas")).toBe(true);
    // 选项行保持挂载（折叠状态不丢），由 CSS 在画面视图里隐藏。
    expect(screen.getByText("原始模板探针")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "工具" }));
    expect(body()?.classList.contains("debug-body-canvas")).toBe(false);
    expect(screen.queryByText("点击 截取画面 开始")).not.toBeInTheDocument();
  });

  it("switches to the flow test view and renders the trace panel", async () => {
    mockDebugPageBootstrap((cmd) => {
      if (cmd === "flow_trace_snapshot") {
        return { enabled: false, totalMs: 0, steps: [], currentStep: null };
      }
      return null;
    });
    const user = userEvent.setup();
    await renderDebugPage();

    const body = () =>
      document.querySelector(".debug-body") as HTMLElement | null;

    await user.click(await screen.findByRole("button", { name: "流程测试" }));

    expect(body()?.classList.contains("debug-body-flow")).toBe(true);
    expect(
      await screen.findByText(/点击「开始流程测试」后，这里会实时列出每一步动作/)
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "开始流程测试" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "工具" }));
    expect(body()?.classList.contains("debug-body-flow")).toBe(false);
    expect(screen.getByText("原始模板探针")).toBeInTheDocument();
  });

  it("shows per-step timing and the total after a recognition step", async () => {
    mockDebugPageBootstrap((cmd) =>
      cmd === "debug_capture"
        ? { imagePath: "/tmp/shot.jpg", screen: "Unknown", score: 0.1 }
        : null,
    );
    const user = userEvent.setup();
    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "截取画面" }));

    const timingSection = (
      await screen.findByText("识别耗时")
    ).closest(".debug-section") as HTMLElement;
    expect(timingSection).not.toBeNull();
    expect(within(timingSection).getByText("截取画面")).toBeInTheDocument();
    expect(within(timingSection).getByText("合计")).toBeInTheDocument();
    expect(within(timingSection).getAllByText(/\d+ ms/).length).toBeGreaterThan(0);
  });

  it("runs enhancement face matching with the debug-only options", async () => {
    const matchResult = {
      servantId: 150,
      searchRegion: { x: 0.05, y: 0.18, w: 0.78, h: 0.76 },
      templateCrop: { x: 0.195, y: 0.265, w: 0.805, h: 0.438 },
      templateSize: { w: 167, h: 167 },
      threshold: 0.6,
      found: false,
      x: 0,
      y: 0,
      score: 0.42,
      best: null,
      anchors: [],
      referenceAnchor: null,
      gridCells: [],
      matches: [
        {
          template: "face_servant_1.png",
          templatePath: "/tmp/face_servant_1.png",
          row: 0,
          col: 1,
          found: false,
          score: 0.42,
          x: 0,
          y: 0,
          region: { x: 0.2, y: 0.2, w: 0.1, h: 0.1 },
          elapsedMs: 12.5,
        },
      ],
      diagnostics: {
        anchorTemplateKey: "text_servant_avatar_bottom_line",
        anchorEdgeThreshold: 0.5,
        anchorGrayThreshold: 0.85,
        faceThreshold: 0.6,
        anchorCount: 0,
        gridCellCount: 0,
        attempts: 1,
        matchMethod: "direct",
        directSearchThreshold: 0.6,
        gridSkipped: true,
        failReason: "no_anchors",
      },
      listSevenColumns: true,
      listScaleButtonScore: 0.971,
    };
    mockDebugPageBootstrap((cmd) =>
      cmd === "debug_find_enhancement_servant" ? matchResult : null,
    );
    const user = userEvent.setup();
    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "选择从者" }));
    await user.click(await screen.findByRole("option", { name: /梅林/ }));
    await user.click(
      screen.getByRole("checkbox", { name: "2EXP（左下角裁剪）" }),
    );
    await user.click(screen.getByRole("checkbox", { name: "使用实时帧" }));
    await user.click(screen.getByRole("button", { name: "识别强化从者" }));

    expect(invoke).toHaveBeenCalledWith("debug_find_enhancement_servant", {
      servantId: 150,
      threshold: 0.6,
      twoExp: true,
      upperFace: false,
      useLiveFrame: true,
      directSearchThreshold: 0.6,
    });
    expect(
      await screen.findByText(/method direct（国服已跳过网格，直接搜索头像）/),
    ).toBeInTheDocument();
    expect(screen.getByText(/模板缩放: 167 × 167/)).toBeInTheDocument();
    expect(screen.getByText(/· 12\.5 ms/)).toBeInTheDocument();
    expect(
      screen.getByText(/从者列表密度：7 列（头像模板尺寸匹配）/),
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole("checkbox", { name: "上半脸（满级遮罩）" }),
    );
    expect(
      screen.getByRole("checkbox", { name: "2EXP（左下角裁剪）" }),
    ).not.toBeChecked();
    await user.click(screen.getByRole("button", { name: "识别强化从者" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenLastCalledWith("debug_find_enhancement_servant", {
        servantId: 150,
        threshold: 0.6,
        twoExp: false,
        upperFace: true,
        useLiveFrame: true,
        directSearchThreshold: 0.6,
      });
    });
  });

  it("records every debug action in the match history", async () => {
    const user = userEvent.setup();
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      switch (cmd) {
        case "debug_get_cv_config":
          return { screens: {} };
        case "debug_list_template_files":
          return [{ templateKey: "shared/test", path: "/tmp/t.png" }];
        case "debug_list_servant_assets":
          return [];
        case "debug_get_runner_coordinates":
          return { groups: [] };
        case "debug_capture":
          return {
            imagePath: "/tmp/d.png",
            screen: "Battle",
            score: 0.9,
            screenSize: { w: 1920, h: 1080 },
          };
        case "debug_find_command_cards":
          return {
            cards: [
              {
                slot: 0,
                x: 0.1,
                y: 0.5,
                cardRegion: { x: 0, y: 0.46, w: 0.2, h: 0.4 },
                faceRegion: { x: 0.04, y: 0.55, w: 0.11, h: 0.14 },
                suit: "a",
                servantId: 16,
                ascension: 1,
                faceScore: 0.93,
                isSupport: false,
                isStunned: false,
              },
            ],
            checks: [],
            screen: "attack",
          };
        case "debug_find_attack_button":
          return {
            template: "shared/battle/button_attack",
            region: { x: 0.875, y: 0.875, w: 0.091, h: 0.093 },
            threshold: 0.75,
            tapPoint: { x: 0.92, y: 0.92 },
            found: true,
            score: 0.98,
            matchX: 0.92,
            matchY: 0.92,
            matchRegion: null,
          };
        default:
          return null;
      }
    });
    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "截取画面" }));
    await user.click(screen.getByRole("button", { name: "识别指令卡" }));
    await user.click(screen.getByRole("button", { name: "识别攻击按钮" }));

    const history = (
      await screen.findByText("匹配历史")
    ).closest("details") as HTMLElement;
    expect(history).not.toBeNull();
    expect(within(history).getByText("截取画面")).toBeInTheDocument();
    expect(within(history).getByText("指令卡识别")).toBeInTheDocument();
    expect(within(history).getByText(/1 张 · 归属 1\/1/)).toBeInTheDocument();
    expect(within(history).getByText("攻击按钮识别")).toBeInTheDocument();
    expect(within(history).getByText(/命中 · 98\.0% \/ 阈值 75%/)).toBeInTheDocument();

    await user.click(within(history).getByRole("button", { name: "清空历史" }));
    expect(within(history).getByText(/暂无记录/)).toBeInTheDocument();
  });

  it("explains an option row from its question button", async () => {
    mockDebugPageBootstrap(() => null);
    const user = userEvent.setup();
    await renderDebugPage();

    await user.click(
      await screen.findByRole("button", { name: "原始模板探针 功能说明" })
    );
    expect(
      await screen.findByRole("dialog", { name: "原始模板探针" })
    ).toBeInTheDocument();
    expect(
      screen.getByText(/点模板 key 按钮从列表里按缩略图选择/)
    ).toBeInTheDocument();
  });
});
