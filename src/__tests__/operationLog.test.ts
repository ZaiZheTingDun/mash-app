import { describe, expect, it } from "vitest";
import {
  appendOperationLogEntry,
  EMPTY_OPERATION_LOG,
  MAX_OPERATION_LOG_ENTRIES,
  startBattleLog,
  type OperationLogEntry,
} from "../operationLog";

function log(
  time: string,
  message: string,
  level: OperationLogEntry["level"] = "info",
): OperationLogEntry {
  return { time, message, level };
}

function appendAndRead(entries: OperationLogEntry[], entry: OperationLogEntry) {
  return [...entries, entry].reduce(appendOperationLogEntry, EMPTY_OPERATION_LOG).entries;
}

describe("operation log", () => {
  it("restores both progress groups when a separating battle message arrives late", () => {
    const messages = [
      "等待识别画面[日服]... (1/100)",
      "等待识别画面[日服]... (2/100)",
      "等待助战页面就绪…",
      "等待识别画面[日服]... (1/100)",
      "等待识别画面[日服]... (2/100)",
    ];
    const received = [1, 4, 2, 3, 5, 3].map((battleRevision, index) => ({
      ...log(`12:00:0${index}`, messages[battleRevision - 1]), runId: "battle", battleRevision,
    }));
    const result = received.reduce(appendOperationLogEntry, EMPTY_OPERATION_LOG);
    expect(result.entries).toEqual([received[2], received[3], received[4]]);
  });

  it("retains only the confirmed run's logs on delayed startup and accepts earlier messages", () => {
    const failed = { ...log("12:00:01", "设备连接失败"), runId: "b", battleRevision: 7 };
    const connecting = { ...log("12:00:02", "正在连接设备…"), runId: "b", battleRevision: 6 };
    const history = [
      { ...log("12:00:00", "上一场结束"), runId: "a", battleRevision: 4 },
      log("12:00:00", "工具消息"),
      failed,
    ].reduce(appendOperationLogEntry, EMPTY_OPERATION_LOG);
    const current = startBattleLog(history, "b");
    expect(current.entries).toEqual([failed]);
    expect(appendOperationLogEntry(current, connecting).entries).toEqual([connecting, failed]);
    expect(startBattleLog(history, "c").entries).toEqual([]);
  });

  it("keeps adjacent progress from different runs separate while awaiting startup confirmation", () => {
    const first = { ...log("12:00:00", "等待战斗动作…"), runId: "a", battleRevision: 1 };
    const next = { ...first, runId: "b", battleRevision: 4 };
    const history = [first, next].reduce(appendOperationLogEntry, EMPTY_OPERATION_LOG);
    expect(history.entries).toEqual([first, next]);
    expect(startBattleLog(history, "b").entries).toEqual([next]);
  });

  it("compacts old messages without losing earlier rows or replaying duplicates", () => {
    const first = { ...log("12:00:00", "已开始战斗"), runId: "a", battleRevision: 1 };
    const updates = Array.from({ length: MAX_OPERATION_LOG_ENTRIES + 1 }, (_, index) => ({
      ...log("12:00:01", "等待战斗动作…"), runId: "a", battleRevision: index + 2,
    }));
    const replay = { ...first, time: "12:00:02" };
    const result = [first, ...updates, replay].reduce(appendOperationLogEntry, EMPTY_OPERATION_LOG);
    expect(result.recent).toHaveLength(MAX_OPERATION_LOG_ENTRIES);
    expect(result.entries).toEqual([first, updates[0]]);
    expect(startBattleLog(result, "a").entries).toEqual(result.entries);
    expect(startBattleLog(result, "b").entries).toEqual([]);
  });

  it("inserts an overtaken battle log before the error without disturbing tool logs", () => {
    const logs = [
      log("12:00:00", "工具一"),
      { ...log("12:00:01", "设备连接失败"), battleRevision: 4 },
      log("12:00:02", "工具二"),
    ];
    const earlier = { ...log("12:00:03", "正在连接设备…"), battleRevision: 3 };
    expect(appendAndRead(logs, earlier)).toEqual([logs[0], earlier, logs[1], logs[2]]);
  });

  it("updates repeated progress logs in place", () => {
    const logs = [log("23:08:35", "等待识别画面[国服]... (1/75)")];

    const next = appendAndRead(
      logs,
      log("23:08:36", "等待识别画面[国服]... (2/75)"),
    );

    expect(next).toEqual([
      log("23:08:36", "等待识别画面[国服]... (2/75)"),
    ]);
  });

  it("starts a new progress entry after another visible log", () => {
    const logs = [
      log("23:08:35", "等待识别画面[日服]... (1/75)"),
      log("23:08:35", "队伍就绪"),
    ];

    const next = appendAndRead(
      logs,
      log("23:08:36", "等待识别画面[日服]... (2/75)"),
    );

    expect(next).toEqual([
      log("23:08:35", "等待识别画面[日服]... (1/75)"),
      log("23:08:35", "队伍就绪"),
      log("23:08:36", "等待识别画面[日服]... (2/75)"),
    ]);
  });

  it("keeps ordinary repeated messages as separate entries", () => {
    const logs = [log("12:00:00", "已提交本轮选卡，等待攻击动画")];

    const next = appendAndRead(
      logs,
      log("12:00:01", "已提交本轮选卡，等待攻击动画"),
    );

    expect(next).toEqual([
      log("12:00:00", "已提交本轮选卡，等待攻击动画"),
      log("12:00:01", "已提交本轮选卡，等待攻击动画"),
    ]);
  });

  it("drops the same event delivered twice by overlapping listeners", () => {
    const entry = log("12:00:00", "打开御主技能面板");

    const next = appendAndRead([entry], { ...entry });

    expect(next).toEqual([entry]);
  });

  it("keeps same-second messages when their structured action differs", () => {
    const first: OperationLogEntry = {
      ...log("12:00:00", "御主技能"),
      action: {
        kind: "equipmentSkill",
        skillIndex: 0,
        targetServantId: null,
      },
    };
    const second: OperationLogEntry = {
      ...log("12:00:00", "御主技能"),
      action: {
        kind: "equipmentSkill",
        skillIndex: 1,
        targetServantId: null,
      },
    };

    expect(appendAndRead([first], second)).toEqual([first, second]);
  });

  it("updates repeated waiting logs ending with an ellipsis", () => {
    const logs = [log("12:00:00", "等待战斗动作…")];

    const next = appendAndRead(
      logs,
      log("12:00:01", "等待战斗动作…"),
    );

    expect(next).toEqual([
      log("12:00:01", "等待战斗动作…"),
    ]);
  });

  it("keeps different waiting messages separate", () => {
    const logs = [log("12:00:00", "等待战斗动作…")];

    const next = appendAndRead(
      logs,
      log("12:00:01", "等待技能动画结束…"),
    );

    expect(next).toEqual([
      log("12:00:00", "等待战斗动作…"),
      log("12:00:01", "等待技能动画结束…"),
    ]);
  });

  it("updates the matching visible progress log across debug entries", () => {
    const logs = [
      log("23:08:35", "等待识别画面[国服]... (1/75)"),
      log("23:08:35", "结算页可能被弹窗遮挡，尝试点击跳过区域", "debug"),
    ];

    const next = appendAndRead(
      logs,
      log("23:08:36", "等待识别画面[国服]... (2/75)"),
    );

    expect(next).toEqual([
      log("23:08:36", "等待识别画面[国服]... (2/75)"),
      log("23:08:35", "结算页可能被弹窗遮挡，尝试点击跳过区域", "debug"),
    ]);
  });

  it("keeps only the latest operation log entries", () => {
    const logs = Array.from({ length: MAX_OPERATION_LOG_ENTRIES }, (_, index) =>
      log("12:00:00", `日志 ${index}`)
    );

    const next = appendAndRead(
      logs,
      log("12:00:01", "最新日志"),
    );

    expect(next).toHaveLength(MAX_OPERATION_LOG_ENTRIES);
    expect(next[0].message).toBe("日志 1");
    expect(next[next.length - 1]?.message).toBe("最新日志");
  });

  it("coalesces progress logs without exceeding the latest-entry cap", () => {
    const logs = [
      ...Array.from({ length: MAX_OPERATION_LOG_ENTRIES - 1 }, (_, index) =>
        log("12:00:00", `日志 ${index}`)
      ),
      log("12:00:00", "等待识别画面[日服]... (1/75)"),
    ];

    const next = appendAndRead(
      logs,
      log("12:00:01", "等待识别画面[日服]... (2/75)"),
    );

    expect(next).toHaveLength(MAX_OPERATION_LOG_ENTRIES);
    expect(next[next.length - 1]).toEqual(
      log("12:00:01", "等待识别画面[日服]... (2/75)"),
    );
  });
});
