import type { ReactElement, ReactNode } from "react";
import { useWindowTasks, WindowTasks } from "../features/status/useWindowTasks";
import { renderWithTheme } from "./renderWithTheme";

export function renderTaskWindow(ui: ReactElement) {
  function TestWindow({ children }: { children: ReactNode }) {
    const tasks = useWindowTasks();
    return <WindowTasks.Provider value={tasks}>{children}</WindowTasks.Provider>;
  }
  const view = renderWithTheme(<TestWindow>{ui}</TestWindow>);
  return { ...view, rerender: (next: ReactElement) => view.rerender(<TestWindow>{next}</TestWindow>) };
}
