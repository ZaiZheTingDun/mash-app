import { useCallback, useEffect, useRef, useState } from "react";
import { Box, Button, Text } from "@radix-ui/themes";
import { PageHeader } from "../../components/common/PageHeader";
import { invoke } from "../../tauri";
import { featureToggles } from "../../featureToggles";
import type { BattleStartPanel, MysticCodeGender, SkillEditorLayout } from "../../types/appUiSettings";
import type { Server } from "../../types/server";
import type { Project } from "../../types/project";
import type { AppColorTheme } from "../../types/theme";
import { SettingsDataManagementPage } from "./SettingsDataManagementPage";
import { SettingsBasicPage } from "./SettingsBasicPage";
import { SettingsAdvancedPage } from "./SettingsAdvancedPage";
import { SettingsRecognitionPage } from "./SettingsRecognitionPage";
import { SettingsResourcesPage } from "./SettingsResourcesPage";
import { SettingsSelfCheckPage } from "./SettingsSelfCheckPage";
import { SettingsDebugPage } from "./SettingsDebugPage";
import { SettingsMcpPage } from "./SettingsMcpPage";
import { SettingsStoragePage } from "./SettingsStoragePage";
import { SettingsProfilesPage } from "./SettingsProfilesPage";

export type SettingsSection =
  | "basic"
  | "advanced"
  | "selfCheck"
  | "resources"
  | "storage"
  | "dataManagement"
  | "profiles"
  | "recognition"
  | "mcp"
  | "debug";

interface SettingsPageProps {
  open: boolean;
  server?: Server | null;
  section: SettingsSection;
  onOpenChange: (open: boolean) => void;
  onSectionChange: (section: SettingsSection) => void;
  onNavigationLockChange?: (locked: boolean) => void;
  onProjectsImported?: (projects: Project[]) => void;
  onSkillEditorLayoutChange?: (value: SkillEditorLayout) => void;
  onBattleStartPanelChange?: (value: BattleStartPanel) => void;
  mysticCodeGender?: MysticCodeGender;
  onMysticCodeGenderChange?: (value: MysticCodeGender) => void;
  colorTheme?: AppColorTheme;
  colorThemeError?: string;
  onColorThemeReload?: () => Promise<void>;
  onColorThemeChange?: (value: AppColorTheme) => Promise<void>;
}

type SettingsRenderProps = Pick<
  SettingsPageProps,
  "server" | "onProjectsImported" | "onSkillEditorLayoutChange" | "onBattleStartPanelChange" | "mysticCodeGender" | "onMysticCodeGenderChange" | "colorTheme" | "onColorThemeChange" | "colorThemeError" | "onColorThemeReload"
> & {
  onResourcesExitBlockedChange: (blocked: boolean) => void;
};

const navItems: Array<{
  group: "game" | "application";
  section: SettingsSection;
  label: string;
  render: (active: boolean, props: SettingsRenderProps) => JSX.Element;
}> = [
  {
    group: "game",
    section: "basic",
    label: "基础设置",
    render: (active, props) => (
      <SettingsBasicPage
        active={active}
        colorTheme={props.colorTheme}
        colorThemeError={props.colorThemeError}
        onColorThemeReload={props.onColorThemeReload}
        onColorThemeChange={props.onColorThemeChange}
        onBattleStartPanelChange={props.onBattleStartPanelChange}
        onSkillEditorLayoutChange={props.onSkillEditorLayoutChange}
        mysticCodeGender={props.mysticCodeGender}
        onMysticCodeGenderChange={props.onMysticCodeGenderChange}
      />
    ),
  },
  {
    group: "game",
    section: "advanced",
    label: "高级设置",
    render: (active) => <SettingsAdvancedPage active={active} />,
  },
  {
    group: "game",
    section: "recognition",
    label: "阈值设置",
    render: (active) => <SettingsRecognitionPage active={active} />,
  },
  {
    group: "game",
    section: "dataManagement",
    label: "队伍管理",
    render: (_active, props) => (
      <SettingsDataManagementPage onProjectsImported={props.onProjectsImported} />
    ),
  },
  {
    group: "application",
    section: "profiles",
    label: "账号管理",
    render: (_active, props) => <SettingsProfilesPage server={props.server} />,
  },
  {
    group: "application",
    section: "debug",
    label: "应用调试",
    render: (active) => <SettingsDebugPage active={active} />,
  },
  {
    group: "application",
    section: "mcp",
    label: "MCP 服务",
    render: () => <SettingsMcpPage />,
  },
  {
    group: "application",
    section: "resources",
    label: "资源管理",
    render: (_active, props) => (
      <SettingsResourcesPage onExitBlockedChange={props.onResourcesExitBlockedChange} />
    ),
  },
  {
    group: "application",
    section: "storage",
    label: "存储管理",
    render: () => <SettingsStoragePage />,
  },
  {
    group: "application",
    section: "selfCheck",
    label: "软件自检",
    render: (active) => <SettingsSelfCheckPage active={active} />,
  },
];

function visibleNavItems() {
  return navItems.filter((item) => item.section !== "debug" || featureToggles.settingsDebug);
}

export function SettingsPage({
  open,
  section,
  onOpenChange,
  onSectionChange,
  onNavigationLockChange,
  server, onProjectsImported,
  onBattleStartPanelChange,
  onSkillEditorLayoutChange,
  mysticCodeGender,
  onMysticCodeGenderChange,
  colorTheme,
  colorThemeError,
  onColorThemeReload,
  onColorThemeChange,
}: SettingsPageProps) {
  const [resourcesExitBlocked, setResourcesExitBlocked] = useState(false);
  const handleResourcesExitBlockedChange = useCallback((blocked: boolean) => {
    setResourcesExitBlocked(blocked);
    onNavigationLockChange?.(blocked);
  }, [onNavigationLockChange]);
  const pageRef = useRef<HTMLElement>(null);
  const items = visibleNavItems();
  const activeItem = items.find((item) => item.section === section) ?? items[0];
  const activeSection = activeItem.section;
  const groupedItems = [
    { group: "game", label: "游戏" },
    { group: "application", label: "应用" },
  ] as const;

  const handleOpenChange = useCallback((nextOpen: boolean) => {
    if (!nextOpen && section === "resources" && resourcesExitBlocked) {
      return;
    }
    if (!nextOpen && section === "resources") {
      void invoke("cancel_resource_downloads").catch((err) => {
        console.error("cancel_resource_downloads failed", err);
      });
    }
    onOpenChange(nextOpen);
  }, [onOpenChange, resourcesExitBlocked, section]);

  useEffect(() => {
    if (!open) return;
    const previousFocus = document.activeElement;
    pageRef.current?.querySelector<HTMLButtonElement>("button")?.focus();
    return () => {
      if (previousFocus instanceof HTMLElement && previousFocus.isConnected) previousFocus.focus();
    };
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      // Child menus/dialogs own their Escape key before it reaches this page.
      if (event.key === "Escape" && !event.defaultPrevented) handleOpenChange(false);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, handleOpenChange]);

  if (!open) return null;

  return (
    <main ref={pageRef} className="settings-page" aria-label="设置">
      <PageHeader title="设置" english="SETTINGS" onBack={() => handleOpenChange(false)}
        backLabel="关闭设置" backDisabled={activeSection === "resources" && resourcesExitBlocked}>
        {null}
      </PageHeader>
      <div className="settings-page-layout">
        <nav className="settings-page-nav" aria-label="设置导航">
          {groupedItems.map((group) => (
            <div key={group.group} className="settings-page-nav-group">
              <Text className="settings-page-nav-label">
                <span aria-hidden="true">{group.group === "game" ? "GAME / " : "APP / "}</span><span>{group.label}</span>
              </Text>
              {items.filter((item) => item.group === group.group).map((item) => (
                <Button key={item.section} type="button" variant="ghost" color="gray"
                  className="settings-page-nav-button"
                  data-active={activeSection === item.section ? "true" : undefined}
                  aria-current={activeSection === item.section ? "page" : undefined}
                  disabled={activeSection === "resources" && resourcesExitBlocked && item.section !== "resources"}
                  onClick={() => onSectionChange(item.section)}>
                  {item.label}
                </Button>
              ))}
            </div>
          ))}
        </nav>
        <div className="settings-page-scroll" key={activeSection} tabIndex={0}
          role="region" aria-label={`${activeItem.label}内容`}>
          <Box className="settings-page-body">
            {activeItem.render(open, {
              server, onProjectsImported, onBattleStartPanelChange, onSkillEditorLayoutChange, mysticCodeGender,
              colorTheme, onColorThemeChange,
              colorThemeError, onColorThemeReload,
              onMysticCodeGenderChange, onResourcesExitBlockedChange: handleResourcesExitBlockedChange,
            })}
          </Box>
        </div>
      </div>
    </main>
  );
}
