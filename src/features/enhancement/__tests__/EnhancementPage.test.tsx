import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { listen, type Event } from "@tauri-apps/api/event";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { EnhancementPage } from "../EnhancementPage";
import type { Servant } from "../../../types/servant";
import type {
  ServantEnhancementAutomationEvent,
  ServantEnhancementEntryState,
  ServantEnhancementQueueConfigSummary,
  ServantEnhancementQueueEntry,
  ServantEnhancementQueueState,
  ServantEnhancementStatePayload,
} from "../../../types/servantEnhancement";

const SERVANTS: Servant[] = [
  {
    id: 100100,
    variantKey: "100100:1",
    faceId: 1,
    name_cn: "阿尔托莉雅·Caster",
    name_jp: "アルトリア・キャスター",
    name_en: "Altria Caster",
    class: "caster",
    rarity: 5,
    noblePhantasmName: "きみをいだく希望の星",
  },
];

const ENTRY: ServantEnhancementQueueEntry = {
  id: "entry-1",
  servantId: 100100,
  variantKey: "100100:1",
  nameCn: "阿尔托莉雅·Caster",
  className: "caster",
  rarity: 5,
  targetLevel: 90,
  twoExp: false,
  faceKey: null,
  enabled: true,
};

const IDLE: ServantEnhancementStatePayload = {
  status: "idle",
  entries: [],
  currentEntryId: null,
};

const CONFIG: ServantEnhancementQueueConfigSummary = {
  id: "config-1",
  name: "默认配置",
};

const STATE: ServantEnhancementQueueState = {
  configs: [CONFIG],
  activeConfigId: CONFIG.id,
  entries: [ENTRY],
  autoDisableOnSkip: true,
};

function mockCommands(overrides: Record<string, unknown> = {}) {
  const defaults: Record<string, unknown> = {
    get_servant_enhancement_queue_state: STATE,
    get_servant_enhancement_automation_status: IDLE,
    get_server: "CN",
    list_servant_faces: [],
    save_servant_enhancement_queue: [ENTRY],
    start_servant_enhancement_automation: null,
    stop_servant_enhancement_automation: null,
    create_servant_enhancement_queue_config: STATE,
    rename_servant_enhancement_queue_config: STATE,
    delete_servant_enhancement_queue_config: STATE,
    select_servant_enhancement_queue_config: STATE,
    set_servant_enhancement_auto_disable_on_skip: true,
  };
  const commands = { ...defaults, ...overrides };
  vi.mocked(invoke).mockImplementation(async (command: string) => {
    return command in commands ? commands[command] : null;
  });
}

function queueEntry(
  id: string,
  name: string,
  className: string,
  rarity: number,
  enabled = true,
): ServantEnhancementQueueEntry {
  return {
    id,
    servantId: 100100,
    variantKey: `${id}:1`,
    nameCn: name,
    className,
    rarity,
    targetLevel: 90,
    twoExp: false,
    faceKey: null,
    enabled,
  };
}

function entryState(
  overrides: Partial<ServantEnhancementEntryState> = {},
): ServantEnhancementEntryState {
  return {
    id: ENTRY.id,
    servantId: ENTRY.servantId,
    variantKey: ENTRY.variantKey,
    nameCn: ENTRY.nameCn,
    className: ENTRY.className,
    rarity: ENTRY.rarity,
    targetLevel: ENTRY.targetLevel,
    twoExp: ENTRY.twoExp,
    faceKey: ENTRY.faceKey,
    enabled: ENTRY.enabled,
    status: "pending",
    currentLevel: null,
    maxLevel: null,
    message: "",
    ...overrides,
  };
}

describe("EnhancementPage", () => {
  it("loads the persisted queue and starts automation without arguments", async () => {
    mockCommands();
    const user = userEvent.setup();
    renderWithTheme(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    expect(await screen.findByText("阿尔托莉雅·Caster")).toBeInTheDocument();
    const start = screen.getByRole("button", { name: "开始" });
    await waitFor(() => expect(start).toBeEnabled());
    await user.click(start);

    expect(invoke).toHaveBeenCalledWith("start_servant_enhancement_automation");
  });

  it("shows the confirmed current level when no level cap is reported", async () => {
    mockCommands({
      get_servant_enhancement_automation_status: {
        status: "running",
        entries: [entryState({ status: "running", currentLevel: 37, maxLevel: null })],
        currentEntryId: ENTRY.id,
      },
    });
    renderWithTheme(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    expect(await screen.findByText(/当前 Lv\.37$/)).toBeInTheDocument();
    expect(screen.queryByText(/当前 Lv\.37\//)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "停止" })).toBeEnabled();
  });

  it("adds servants through the multi-select dialog and persists the queue", async () => {
    mockCommands({
      get_servant_enhancement_queue_state: { ...STATE, entries: [] },
      save_servant_enhancement_queue: [ENTRY],
    });
    const user = userEvent.setup();
    renderWithTheme(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    const add = screen.getByRole("button", { name: "添加从者" });
    await waitFor(() => expect(add).toBeEnabled());
    fireEvent.click(add);
    await user.click(await screen.findByRole("option", { name: /阿尔托莉雅·Caster/ }));
    await user.click(screen.getByRole("button", { name: "确定" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("save_servant_enhancement_queue", {
        entries: [
          {
            id: undefined,
            variantKey: "100100:1",
            targetLevel: 90,
            twoExp: false,
            faceKey: null,
            enabled: true,
          },
        ],
      });
    });
    expect(await screen.findByText("阿尔托莉雅·Caster")).toBeInTheDocument();
  });

  it("toggles a queue entry off without removing it", async () => {
    mockCommands({
      save_servant_enhancement_queue: [{ ...ENTRY, enabled: false }],
    });
    const user = userEvent.setup();
    renderWithTheme(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    const toggle = await screen.findByRole("switch", {
      name: "启用 阿尔托莉雅·Caster",
    });
    expect(toggle).toBeChecked();
    await user.click(toggle);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("save_servant_enhancement_queue", {
        entries: [
          {
            id: "entry-1",
            variantKey: "100100:1",
            targetLevel: 90,
            twoExp: false,
            faceKey: null,
            enabled: false,
          },
        ],
      });
    });
    expect(await screen.findByText("阿尔托莉雅·Caster")).toBeInTheDocument();
  });

  it("disables start and shows a warning outside the CN client", async () => {
    mockCommands({ get_server: "JP" });
    renderWithTheme(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    expect(await screen.findByText(/仅支持国服/)).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "开始" })).toBeDisabled(),
    );
  });

  it("stops automation when stop is clicked", async () => {
    mockCommands();
    const user = userEvent.setup();
    renderWithTheme(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    await waitFor(() =>
      expect(screen.getByRole("button", { name: "开始" })).toBeEnabled(),
    );
    await user.click(screen.getByRole("button", { name: "开始" }));
    await user.click(screen.getByRole("button", { name: "停止" }));

    expect(invoke).toHaveBeenCalledWith("stop_servant_enhancement_automation");
  });

  it("recovers the start button when a terminal status event arrives", async () => {
    mockCommands();
    let handler:
      | ((event: Event<ServantEnhancementAutomationEvent>) => void)
      | null = null;
    vi.mocked(listen).mockImplementation(async (event, callback) => {
      if (event === "servant-enhancement-automation-status") {
        handler = callback as (event: Event<ServantEnhancementAutomationEvent>) => void;
      }
      return () => {};
    });
    const user = userEvent.setup();
    renderWithTheme(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    await waitFor(() =>
      expect(screen.getByRole("button", { name: "开始" })).toBeEnabled(),
    );
    await user.click(screen.getByRole("button", { name: "开始" }));
    await waitFor(() => expect(handler).not.toBeNull());

    act(() => {
      handler?.({
        event: "servant-enhancement-automation-status",
        id: 0,
        payload: {
          state: "Error",
          status: "error",
          currentScreen: "",
          message: "启动失败: no device found",
          level: "warn",
          entries: [entryState({ status: "failed", message: "启动失败" })],
          currentEntryId: ENTRY.id,
        },
      } as Event<ServantEnhancementAutomationEvent>);
    });

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "开始" })).toBeEnabled();
    });
  });

  it("paginates the queue ten entries per page", async () => {
    const entries = Array.from({ length: 12 }, (_, index) =>
      queueEntry(`entry-${index + 1}`, `从者 ${index + 1}`, "caster", 5),
    );
    mockCommands({
      get_servant_enhancement_queue_state: { ...STATE, entries },
    });
    const user = userEvent.setup();
    renderWithTheme(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    expect(await screen.findByText("从者 1")).toBeInTheDocument();
    expect(screen.getByText("从者 10")).toBeInTheDocument();
    expect(screen.queryByText("从者 11")).not.toBeInTheDocument();
    expect(screen.getByText("第 1 / 2 页")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "下一页" }));

    expect(await screen.findByText("从者 11")).toBeInTheDocument();
    expect(screen.getByText("从者 12")).toBeInTheDocument();
    expect(screen.queryByText("从者 1")).not.toBeInTheDocument();
    expect(screen.getByText("第 2 / 2 页")).toBeInTheDocument();
  });

  it("filters the queue by class and rarity", async () => {
    const entries = [
      ENTRY,
      queueEntry("entry-2", "冲田总司", "saber", 5),
      queueEntry("entry-3", "Caster 3", "caster", 3),
    ];
    mockCommands({
      get_servant_enhancement_queue_state: { ...STATE, entries },
    });
    const user = userEvent.setup();
    renderWithTheme(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    await screen.findByText("阿尔托莉雅·Caster");
    await user.click(screen.getByRole("button", { name: "术阶" }));

    expect(screen.getByText("阿尔托莉雅·Caster")).toBeInTheDocument();
    expect(screen.getByText("Caster 3")).toBeInTheDocument();
    expect(screen.queryByText("冲田总司")).not.toBeInTheDocument();
    expect(screen.getByText("筛选后 2 / 3 位从者")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "★5" }));

    expect(screen.getByText("阿尔托莉雅·Caster")).toBeInTheDocument();
    expect(screen.queryByText("Caster 3")).not.toBeInTheDocument();
    expect(screen.getByText("筛选后 1 / 3 位从者")).toBeInTheDocument();
  });

  it("batch-toggles only the entries matching the current filter", async () => {
    const entries = [
      queueEntry("entry-1", "阿尔托莉雅·Caster", "caster", 5),
      queueEntry("entry-2", "冲田总司", "saber", 5),
    ];
    mockCommands({
      get_servant_enhancement_queue_state: { ...STATE, entries },
    });
    const user = userEvent.setup();
    renderWithTheme(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    await screen.findByText("阿尔托莉雅·Caster");
    await user.click(screen.getByRole("button", { name: "术阶" }));

    expect(screen.getByRole("button", { name: "批量启用" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "批量禁用" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("save_servant_enhancement_queue", {
        entries: [
          {
            id: "entry-1",
            variantKey: "entry-1:1",
            targetLevel: 90,
            twoExp: false,
            faceKey: null,
            enabled: false,
          },
          {
            id: "entry-2",
            variantKey: "entry-2:1",
            targetLevel: 90,
            twoExp: false,
            faceKey: null,
            enabled: true,
          },
        ],
      });
    });
  });

  it("switches between independent queue configs", async () => {
    const secondConfig = { id: "config-2", name: "账号B" };
    const secondEntry = queueEntry("entry-2", "冲田总司", "saber", 5);
    mockCommands({
      get_servant_enhancement_queue_state: {
        ...STATE,
        configs: [CONFIG, secondConfig],
      },
      select_servant_enhancement_queue_config: {
        configs: [CONFIG, secondConfig],
        activeConfigId: secondConfig.id,
        entries: [secondEntry],
        autoDisableOnSkip: true,
      },
    });
    const user = userEvent.setup();
    renderWithTheme(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    await screen.findByText("阿尔托莉雅·Caster");
    await user.click(screen.getByRole("combobox", { name: "强化配置" }));
    await user.click(await screen.findByRole("option", { name: "账号B" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "select_servant_enhancement_queue_config",
        { id: "config-2" },
      );
    });
    expect(await screen.findByText("冲田总司")).toBeInTheDocument();
    expect(screen.queryByText("阿尔托莉雅·Caster")).not.toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "强化配置" })).toHaveTextContent("账号B");
  });

  it("creates and selects a new queue config", async () => {
    const newConfig = { id: "config-2", name: "日服小号" };
    mockCommands({
      create_servant_enhancement_queue_config: {
        configs: [CONFIG, newConfig],
        activeConfigId: newConfig.id,
        entries: [],
        autoDisableOnSkip: true,
      },
    });
    const user = userEvent.setup();
    renderWithTheme(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    await screen.findByText("阿尔托莉雅·Caster");
    await user.click(screen.getByRole("button", { name: "新建配置" }));
    await user.type(screen.getByRole("textbox", { name: "强化配置名称" }), "日服小号");
    await user.click(screen.getByRole("button", { name: "创建" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "create_servant_enhancement_queue_config",
        { name: "日服小号" },
      );
    });
    expect(await screen.findByRole("combobox", { name: "强化配置" })).toHaveTextContent(
      "日服小号",
    );
    expect(screen.queryByText("阿尔托莉雅·Caster")).not.toBeInTheDocument();
  });

  it("deletes the active queue config after confirmation", async () => {
    const secondConfig = { id: "config-2", name: "账号B" };
    const secondEntry = queueEntry("entry-2", "冲田总司", "saber", 5);
    mockCommands({
      get_servant_enhancement_queue_state: {
        ...STATE,
        configs: [CONFIG, secondConfig],
        activeConfigId: secondConfig.id,
        entries: [secondEntry],
      },
      delete_servant_enhancement_queue_config: STATE,
    });
    const user = userEvent.setup();
    renderWithTheme(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    await screen.findByText("冲田总司");
    await user.click(screen.getByRole("button", { name: "删除" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "删除" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "delete_servant_enhancement_queue_config",
        { id: "config-2" },
      );
    });
    expect(await screen.findByText("阿尔托莉雅·Caster")).toBeInTheDocument();
    expect(screen.queryByText("冲田总司")).not.toBeInTheDocument();
  });

  it("toggles auto-disable after skipping a servant", async () => {
    mockCommands({
      set_servant_enhancement_auto_disable_on_skip: false,
    });
    const user = userEvent.setup();
    renderWithTheme(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    await screen.findByText("阿尔托莉雅·Caster");
    const toggle = screen.getByRole("switch", { name: "跳过从者后自动禁用" });
    await waitFor(() => expect(toggle).toBeEnabled());
    expect(toggle).toBeChecked();

    await user.click(toggle);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "set_servant_enhancement_auto_disable_on_skip",
        { enabled: false },
      );
    });
    await waitFor(() => expect(toggle).not.toBeChecked());
  });
});
