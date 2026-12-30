import type { ReactNode } from "react";
import { useWindowTasks, WindowTasks } from "../../src/features/status/useWindowTasks";

export function TaskWindow({ children }: { children: ReactNode }) {
  const tasks = useWindowTasks();
  return (
    <WindowTasks.Provider value={tasks}>
      <div className="main-content" style={{ height: "calc(100vh - 96px)" }}>
        {children}
      </div>
    </WindowTasks.Provider>
  );
}
