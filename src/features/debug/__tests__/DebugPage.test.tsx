import { describe, expect, it, vi } from "vitest";
import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { mockServantSearch } from "../../../test/mockServantSearch";
import { DebugPage } from "../DebugPage";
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
  async function renderDebugPage() {
    renderWithTheme(
      <DebugPage
        onBack={() => {}}
        server="CN"
        assetRevision={0}
        servants={SERVANTS}
        craftEssences={CRAFT_ESSENCES}
        defaultCardServantIds={[]}
      />
    );
    await screen.findByRole("checkbox", { name: "标记数字取值位置" });
  }

  function mockDebugPageBootstrap(
    handler: (cmd: string, args?: unknown) => Promise<unknown> | unknown,
    availableIds: number[] = [],
  ) {
    vi.mocked(invoke).mockImplementation(async (cmd, args) => {
      switch (cmd) {
        case "debug_get_cv_config":
          return { screens: {} };
        case "debug_list_templates":
          return [];
        case "debug_list_servant_assets":
          return availableIds;
        case "debug_get_runner_coordinates":
          return { groups: [] };
        case "get_command_codes":
          return (await handler(cmd, args)) ?? { status: "ready", entries: [] };
        default:
          return handler(cmd, args);
      }
    });
  }

  it("offers a toggle for digit recognition source regions", async () => {
    await renderDebugPage();

    expect(
      screen.getByRole("checkbox", { name: "标记数字取值位置" })
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "识别" })).toBeDisabled();
  });

  it("loads the current account's debug preferences without inheriting the legacy browser values", async () => {
    localStorage.setItem("mash.debugPagePrefs.v1", JSON.stringify({ showDigitRecognitionRegions: true }));
    try {
      mockDebugPageBootstrap((cmd) => cmd === "load_debug_page_preferences"
        ? { saved: null, useLegacyPreferences: false }
        : undefined);
      await renderDebugPage();
      expect(screen.getByRole("checkbox", { name: "标记数字取值位置" })).not.toBeChecked();
    } finally {
      localStorage.removeItem("mash.debugPagePrefs.v1");
    }
  });

  it("recognizes configured digit regions only after the manual button is clicked", async () => {
    const user = userEvent.setup();
    mockDebugPageBootstrap((cmd) => {
      if (cmd === "debug_capture") {
        return {
          imagePath: "/tmp/debug.png",
          screen: "Battle",
          score: 0.95,
          screenSize: { w: 1920, h: 1080 },
        };
      }
      if (cmd === "debug_read_noble_phantasm_gauges") {
        return [
          {
            slot: 0,
            cardRegion: { x: 0.241, y: 0.097, w: 0.187, h: 0.396 },
            ready: false,
            edgeFrac: 0,
            stdBgr: 0,
            gaugeDigitModelLabels: ["1", "0", "0"],
            turnCountModelLabel: "4",
          },
          {
            slot: 1,
            cardRegion: { x: 0.41, y: 0.097, w: 0.187, h: 0.396 },
            ready: false,
            edgeFrac: 0,
            stdBgr: 0,
            gaugeDigitModelLabels: ["未识别", "6", "0"],
            turnCountModelLabel: "4",
          },
          {
            slot: 2,
            cardRegion: { x: 0.603, y: 0.097, w: 0.187, h: 0.396 },
            ready: false,
            edgeFrac: 0,
            stdBgr: 0,
            gaugeDigitModelLabels: ["1", "9", "0"],
            turnCountModelLabel: "4",
          },
        ];
      }
      return null;
    });

    await renderDebugPage();
    await user.click(screen.getByRole("button", { name: "截取画面" }));

    expect(
      vi.mocked(invoke).mock.calls.some(
        ([cmd]) => cmd === "debug_read_noble_phantasm_gauges"
      )
    ).toBe(false);

    await user.click(screen.getByRole("button", { name: "识别" }));

    expect(
      await screen.findByText(
        /数字识别：回合=4；NP1\[百=1 十=0 个=0\]；NP2\[百=未识别 十=6 个=0\]；NP3\[百=1 十=9 个=0\]/
      )
    ).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("debug_read_noble_phantasm_gauges");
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
    mockServantSearch(() => ["150"]);
    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "添加从者" }));
    await user.type(screen.getByPlaceholderText("搜索从者名称、别名或宝具"), "梅");
    await user.click(screen.getByRole("option", { name: /梅林/ }));

    expect(screen.getByRole("button", { name: "梅林" })).toBeInTheDocument();
    expect(screen.queryByPlaceholderText(/候选从者 id/)).not.toBeInTheDocument();
  });

  it("keeps unavailable and already picked command-card servants out of search results", async () => {
    const user = userEvent.setup();
    mockDebugPageBootstrap(() => null, [150, 284]);
    mockServantSearch(() => ["418:1", "150", "284"]);
    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "添加从者" }));
    await user.type(screen.getByRole("textbox", { name: "搜索从者" }), "ml");
    expect(screen.getAllByRole("option")).toHaveLength(2);
    expect(screen.getByRole("option", { selected: true })).toHaveTextContent("梅林");
    await user.keyboard("{Enter}");
    await user.click(screen.getByRole("button", { name: "添加从者" }));
    await user.type(screen.getByRole("textbox", { name: "搜索从者" }), "ml");
    expect(screen.getByRole("option")).toHaveTextContent("阿尔托莉雅·卡斯特");
  });

  it("selects the optional support craft essence by searchable name", async () => {
    const user = userEvent.setup();
    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "选择礼装 (可选)" }));
    await user.type(screen.getByPlaceholderText("搜索礼装名称"), "黑");
    await user.click(screen.getByRole("option", { name: /黑之圣杯/ }));

    expect(screen.getByRole("button", { name: "黑之圣杯" })).toBeInTheDocument();
    expect(screen.queryByPlaceholderText(/礼装 id/)).not.toBeInTheDocument();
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

    mockServantSearch(() => ["418:1"]);
    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "选择助战从者" }));
    await user.type(
      screen.getByPlaceholderText("搜索从者名称、别名或宝具"),
      "星之希耶尔"
    );
    await user.click(screen.getByRole("option", { name: /星之希耶尔/ }));
    await user.click(screen.getByRole("button", { name: "截取画面" }));
    await user.type(
      screen.getByRole("spinbutton", { name: "Debug 星图分值" }),
      "62"
    );
    await user.click(screen.getByRole("checkbox", { name: "冠位分值" }));
    await user.type(
      screen.getByRole("spinbutton", { name: "Debug 冠位星图分值" }),
      "16"
    );
    await user.click(screen.getByRole("button", { name: "识别助战" }));

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("get_servant_metadata", {
        id: 418,
        variantKey: "418:1",
      })
    );
    expect(invoke).toHaveBeenCalledWith(
      "debug_find_supports",
      expect.objectContaining({
        servantId: 418,
        servantVariantKey: "418:1",
        supportGrandMode: true,
        supportStarMapScoreMin: 62,
        supportGrandStarMapScoreMin: 16,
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

  it("labels card colors, owners, and portrait similarity in debug logs", async () => {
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
    expect(screen.getByRole("img", { name: "C2 纹章命中" })).toBeInTheDocument();
    expect(screen.getByRole("img", { name: "C3 纹章候选" })).toBeInTheDocument();
    expect(screen.getByText(/暴击 70%/)).toBeInTheDocument();
    const summary = screen.getByText(/识别到 2 张指令卡/);
    expect(summary.textContent).toContain("C2 红卡 · 梅林 · 纹章 第一位从者 · 纹章相似度 0.94");
    expect(summary.textContent).toContain("C3 绿卡 · 未识别从者 · 无法行动 · 纹章 人理的纹章 · 纹章相似度 0.91 · 无法确认从者");
    expect(invoke).toHaveBeenCalledWith("debug_find_command_cards", {
      servantIds: [], conditions: [red, green],
    });

    await user.click(screen.getByRole("button", { name: "识别指令卡" }));
    await user.click(screen.getByRole("button", { name: "移除条件 1" }));
    await act(async () => { resolveLate(result); });
    expect(screen.queryByText("找到 · C2")).not.toBeInTheDocument();
    expect(screen.queryByRole("img", { name: "C2 纹章命中" })).not.toBeInTheDocument();
    expect(screen.getByText("待验证")).toBeInTheDocument();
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
    mockDebugPageBootstrap((cmd) => {
      if (cmd === "debug_capture") {
        return {
          imagePath: "/tmp/debug.png",
          screen: "CraftEssenceEnhancement",
          score: 0.95,
          screenSize: { w: 1920, h: 1080 },
        };
      }
      if (cmd === "debug_find_element") {
        return {
          found: true,
          x: 0.888,
          y: 0.145,
          score: 0.998,
          region: { x: 0.868, y: 0.129, w: 0.04, h: 0.034 },
        };
      }
      return null;
    });

    await renderDebugPage();

    await user.click(screen.getByRole("button", { name: "截取画面" }));
    await user.type(screen.getByPlaceholderText("模板 key"), "shared/test");
    await user.click(screen.getByRole("button", { name: "查找" }));

    expect(
      await screen.findByText(
        "命中: shared/test | score=0.998 | 中心=(0.888, 0.145)"
      )
    ).toBeInTheDocument();
  });
});
