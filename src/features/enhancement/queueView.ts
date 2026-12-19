import type { ServantEnhancementQueueEntry } from "../../types/servantEnhancement";
import { CLASS_FILTER_OPTIONS } from "../team/servantClassIcons";

export const QUEUE_PAGE_SIZE = 10;
export const QUEUE_RARITY_FILTER_OPTIONS = [null, 5, 4, 3, 2, 1] as const;

export function queueClassFilterOptions(
  entries: readonly ServantEnhancementQueueEntry[],
) {
  const present = new Set(
    entries.map((entry) => entry.className.trim().toLowerCase()),
  );
  return [
    CLASS_FILTER_OPTIONS[0],
    ...CLASS_FILTER_OPTIONS
      .filter(
        (option) =>
          option.value !== "" &&
          option.value !== "Extra1" &&
          option.value !== "Extra2",
      )
      .filter((option) =>
        option.servantClasses.some((className) =>
          present.has(className.toLowerCase()),
        ),
      ),
  ];
}

export function queueRarityFilterOptions(
  entries: readonly ServantEnhancementQueueEntry[],
): Array<number | null> {
  return entries.some((entry) => entry.rarity === 0)
    ? [...QUEUE_RARITY_FILTER_OPTIONS, 0]
    : [...QUEUE_RARITY_FILTER_OPTIONS];
}

export function filterQueueEntries(
  entries: readonly ServantEnhancementQueueEntry[],
  classFilter: string,
  rarityFilter: number | null,
): ServantEnhancementQueueEntry[] {
  const selectedClass = classFilter
    ? CLASS_FILTER_OPTIONS.find(
        (option) => option.value.toLowerCase() === classFilter.toLowerCase(),
      )
    : null;
  return entries.filter((entry) => {
    if (classFilter) {
      if (selectedClass) {
        if (
          !selectedClass.servantClasses.some(
            (className) =>
              className.toLowerCase() === entry.className.trim().toLowerCase(),
          )
        ) {
          return false;
        }
      } else if (
        entry.className.trim().toLowerCase() !== classFilter.trim().toLowerCase()
      ) {
        return false;
      }
    }
    return rarityFilter == null || entry.rarity === rarityFilter;
  });
}

export function queuePageCount(total: number, pageSize = QUEUE_PAGE_SIZE): number {
  return Math.max(1, Math.ceil(total / Math.max(1, pageSize)));
}

export function clampQueuePage(
  page: number,
  total: number,
  pageSize = QUEUE_PAGE_SIZE,
): number {
  if (!Number.isFinite(page)) return 1;
  return Math.min(Math.max(1, Math.trunc(page)), queuePageCount(total, pageSize));
}

export function paginateQueueEntries<T>(
  entries: readonly T[],
  page: number,
  pageSize = QUEUE_PAGE_SIZE,
): T[] {
  const safePage = clampQueuePage(page, entries.length, pageSize);
  const start = (safePage - 1) * pageSize;
  return entries.slice(start, start + pageSize);
}
