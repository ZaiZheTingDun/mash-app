import { describe, expect, it } from "vitest";
import {
  QUEUE_PAGE_SIZE,
  clampQueuePage,
  filterQueueEntries,
  paginateQueueEntries,
  queueClassFilterOptions,
  queuePageCount,
  queueRarityFilterOptions,
} from "../queueView";
import type { ServantEnhancementQueueEntry } from "../../../types/servantEnhancement";

function entry(
  id: string,
  className: string,
  rarity: number,
): ServantEnhancementQueueEntry {
  return {
    id,
    servantId: Number(id.replace(/\D/g, "")) || 1,
    variantKey: `${id}:1`,
    nameCn: `从者 ${id}`,
    className,
    rarity,
    targetLevel: 90,
    twoExp: false,
    faceKey: null,
    enabled: true,
  };
}

describe("queue view helpers", () => {
  it("uses the picker class icons for classes present in the queue", () => {
    const entries = [
      entry("1", "Caster", 5),
      entry("2", "Ruler", 5),
      entry("3", "BeastEresh", 5),
      entry("4", "caster", 4),
      entry("5", "MysteryClass", 3),
    ];
    const options = queueClassFilterOptions(entries);

    expect(options.map((option) => option.value)).toEqual([
      "",
      "Caster",
      "Ruler",
      "Beast",
    ]);
    expect(options[0].label).toBe("全部职阶");
    const caster = options.find((option) => option.value === "Caster");
    expect(caster?.label).toBe("术阶");
    expect(caster?.icon).toContain("silver_caster.png");
    expect(caster?.selectedIcon).toContain("gold_caster.png");
  });

  it("filters entries by class option and rarity", () => {
    const entries = [
      entry("1", "Caster", 5),
      entry("2", "Saber", 5),
      entry("3", "caster", 4),
      entry("4", "Beast", 0),
      entry("5", "BeastEresh", 5),
    ];

    expect(
      filterQueueEntries(entries, "Caster", null).map((item) => item.id),
    ).toEqual(["1", "3"]);
    expect(filterQueueEntries(entries, "", 5).map((item) => item.id)).toEqual([
      "1",
      "2",
      "5",
    ]);
    expect(
      filterQueueEntries(entries, "Beast", null).map((item) => item.id),
    ).toEqual(["4", "5"]);
    expect(filterQueueEntries(entries, "Archer", null)).toEqual([]);
    expect(filterQueueEntries(entries, "", null)).toHaveLength(5);
  });

  it("adds a zero-star rarity option only when the queue contains one", () => {
    expect(queueRarityFilterOptions([entry("1", "Caster", 5)])).toEqual([
      null,
      5,
      4,
      3,
      2,
      1,
    ]);
    expect(queueRarityFilterOptions([entry("1", "Beast", 0)])).toEqual([
      null,
      5,
      4,
      3,
      2,
      1,
      0,
    ]);
  });

  it("splits the queue into pages of ten and clamps the page", () => {
    const entries = Array.from({ length: 23 }, (_, index) =>
      entry(String(index + 1), "Caster", 5),
    );

    expect(QUEUE_PAGE_SIZE).toBe(10);
    expect(queuePageCount(entries.length)).toBe(3);
    expect(queuePageCount(0)).toBe(1);
    expect(paginateQueueEntries(entries, 1).map((item) => item.id)).toHaveLength(10);
    expect(paginateQueueEntries(entries, 2).map((item) => item.id)[0]).toBe("11");
    expect(paginateQueueEntries(entries, 3).map((item) => item.id)).toEqual([
      "21",
      "22",
      "23",
    ]);
    expect(clampQueuePage(0, entries.length)).toBe(1);
    expect(clampQueuePage(99, entries.length)).toBe(3);
    expect(clampQueuePage(2, 4)).toBe(1);
    expect(paginateQueueEntries(entries, 99).map((item) => item.id)).toEqual([
      "21",
      "22",
      "23",
    ]);
  });
});
