import React from "react";
import ReactDOM from "react-dom/client";
import { AppThemeRoot } from "./AppThemeRoot";
import { ProfileRecoveryPage } from "./features/profiles/ProfileRecoveryPage";
import "./styles/index.css";

// Tauri spawns secondary windows pointing at the same SPA bundle and
// Account recovery runs before there is an account runtime to initialize.
const route = window.location.hash;

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {route === "#startup-recovery"
      ? <ProfileRecoveryPage />
      : <AppThemeRoot isDebugCanvas={route === "#debug-canvas"} />}
  </React.StrictMode>,
);
