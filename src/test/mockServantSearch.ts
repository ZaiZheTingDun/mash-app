import { invoke } from "@tauri-apps/api/core";
import { onTestFinished, vi } from "vitest";

export function mockServantSearch(search: (query: string) => string[] | Promise<string[]>) {
  const previous = vi.mocked(invoke).getMockImplementation()!;
  const withSearch: typeof previous = async (command, args) => {
    if (command === "search_servants") return search((args as { query: string }).query);
    return previous(command, args);
  };
  vi.mocked(invoke).mockImplementation(withSearch);
  onTestFinished(() => {
    if (vi.mocked(invoke).getMockImplementation() === withSearch) {
      vi.mocked(invoke).mockImplementation(previous);
    }
  });
}
