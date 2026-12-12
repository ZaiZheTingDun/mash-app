import { useCallback, useContext, useEffect, useState } from "react";
import {
  Box,
  Flex,
  Heading,
  Text,
  Tooltip,
} from "@radix-ui/themes";
import { FooterNote } from "../../components/common/FooterNote";
import { SettingsResourceAction } from "./SettingsResourceRow";
import { MashSelect } from "../../components/common/MashSelect";
import { DiamondSwitch } from "../../components/common/DiamondSwitch";
import { SettingsRow } from "./SettingsRow";
import { TouchControlSetting } from "./TouchControlSetting";
import { invoke } from "../../tauri";
import {
  DEFAULT_BATTLE_START_PANEL,
  normalizeBattleStartPanel,
  type BattleStartPanel,
  type SkillEditorLayout,
  type MysticCodeGender,
} from "../../types/appUiSettings";
import type { RecognitionSettings } from "../../types/recognition";
import { APP_FONT_SCALES, isAppColorTheme, isAppFontScale, type AppColorTheme } from "../../types/theme";
import { AppFontScaleContext } from "./useAppFontScale";
import { normalizeRecognitionSettings } from "./recognitionSettingsModel";

export function SettingsBasicPage({
  active,
  onBattleStartPanelChange,
  onSkillEditorLayoutChange,
  mysticCodeGender = "female",
  onMysticCodeGenderChange,
  colorTheme,
  colorThemeError,
  onColorThemeReload,
  onColorThemeChange,
}: {
  active: boolean;
  onSkillEditorLayoutChange?: (value: SkillEditorLayout) => void;
  onBattleStartPanelChange?: (value: BattleStartPanel) => void;
  mysticCodeGender?: MysticCodeGender;
  onMysticCodeGenderChange?: (value: MysticCodeGender) => void;
  colorTheme?: AppColorTheme;
  colorThemeError?: string;
  onColorThemeReload?: () => Promise<void>;
  onColorThemeChange?: (value: AppColorTheme) => Promise<void>;
}) {
  const [skillEditorLayout, setSkillEditorLayout] = useState<SkillEditorLayout>("guided");
  const [battleStartPanel, setBattleStartPanel] = useState<BattleStartPanel>(
    DEFAULT_BATTLE_START_PANEL
  );
  const [stopOnBondLevelUp, setStopOnBondLevelUp] = useState(false);
  const [stopOnBondMaxLevel, setStopOnBondMaxLevel] = useState(false);
  const [autoCaptureBondLevelUp, setAutoCaptureBondLevelUp] = useState(false);
  const [autoFriendRequest, setAutoFriendRequest] = useState(false);
  const [enableExtraClassFilter, setEnableExtraClassFilter] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [savedMessage, setSavedMessage] = useState<string | null>(null);
  const [savingGender, setSavingGender] = useState(false);
  const [savingColorTheme, setSavingColorTheme] = useState(false);
  const fontScale = useContext(AppFontScaleContext);

  const saveColorTheme = async (value: string) => {
    if (!isAppColorTheme(value) || !onColorThemeChange) return;
    setSavingColorTheme(true);
    setError(null);
    setSavedMessage(null);
    try {
      await onColorThemeChange(value);
      setSavedMessage("已保存");
    } catch (err) {
      setError(String(err));
    } finally {
      setSavingColorTheme(false);
    }
  };

  const applySettings = useCallback((settings: RecognitionSettings) => {
    setStopOnBondLevelUp(settings.stopOnBondLevelUp);
    setStopOnBondMaxLevel(settings.stopOnBondMaxLevel);
    setAutoCaptureBondLevelUp(settings.autoCaptureBondLevelUp);
    setAutoFriendRequest(settings.autoFriendRequest);
    setEnableExtraClassFilter(settings.enableExtraClassFilter);
  }, []);

  const loadSettings = useCallback(async () => {
    setError(null);
    setSavedMessage(null);
    try {
      const [rawSettings, rawBattleStartPanel, rawGender, rawLayout] = await Promise.all([
        invoke<RecognitionSettings>("get_recognition_settings"),
        invoke<BattleStartPanel>("get_battle_start_panel"),
        invoke<MysticCodeGender>("get_mystic_code_gender"),
        invoke<SkillEditorLayout>("get_skill_editor_layout"),
      ]);
      const settings = normalizeRecognitionSettings(rawSettings);
      applySettings(settings);
      setBattleStartPanel(normalizeBattleStartPanel(rawBattleStartPanel));
      if (rawLayout === "guided" || rawLayout === "simple") setSkillEditorLayout(rawLayout);
      onMysticCodeGenderChange?.(rawGender === "male" ? "male" : "female");
    } catch (err) {
      setError(String(err));
    }
  }, [applySettings, onMysticCodeGenderChange]);

  const saveSkillEditorLayout = async (value: SkillEditorLayout) => {
    setSaving(true); setError(null); setSavedMessage(null);
    try {
      const saved = await invoke<SkillEditorLayout>("set_skill_editor_layout", { value });
      setSkillEditorLayout(saved);
      onSkillEditorLayoutChange?.(saved);
      setSavedMessage("已保存");
    } catch (reason) { setError(String(reason)); }
    finally { setSaving(false); }
  };

  const saveMysticCodeGender = useCallback(async (value: MysticCodeGender) => {
    setSavingGender(true);
    setError(null);
    try {
      const saved = await invoke<MysticCodeGender>("set_mystic_code_gender", { value });
      onMysticCodeGenderChange?.(saved === "male" ? "male" : "female");
      setSavedMessage("已保存");
    } catch (err) {
      setError(String(err));
    } finally {
      setSavingGender(false);
    }
  }, [onMysticCodeGenderChange]);

  const saveBattleStartPanel = useCallback(
    async (value: BattleStartPanel) => {
      setSaving(true);
      setError(null);
      setSavedMessage(null);
      try {
        const saved = normalizeBattleStartPanel(
          await invoke<BattleStartPanel>("set_battle_start_panel", { value })
        );
        setBattleStartPanel(saved);
        onBattleStartPanelChange?.(saved);
        setSavedMessage("已保存");
      } catch (err) {
        setError(String(err));
      } finally {
        setSaving(false);
      }
    },
    [onBattleStartPanelChange]
  );

  useEffect(() => {
    if (active) {
      void loadSettings();
    }
  }, [active, loadSettings]);

  const saveBondStopSetting = useCallback(
    async (command: string, value: boolean) => {
      setSaving(true);
      setError(null);
      setSavedMessage(null);
      try {
        const settings = normalizeRecognitionSettings(
          await invoke<RecognitionSettings>(command, { value })
        );
        applySettings(settings);
        setSavedMessage("已保存");
      } catch (err) {
        setError(String(err));
      } finally {
        setSaving(false);
      }
    },
    [applySettings]
  );

  const openBondLevelUpScreenshotFolder = useCallback(async () => {
    setSaving(true);
    setError(null);
    setSavedMessage(null);
    try {
      await invoke("open_bond_level_up_screenshot_folder");
      setSavedMessage("已打开截图文件夹");
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  }, []);

  const saveEnableExtraClassFilter = useCallback(async (value: boolean) => {
    setSaving(true);
    setError(null);
    setSavedMessage(null);
    try {
      const settings = normalizeRecognitionSettings(
        await invoke<RecognitionSettings>("set_enable_extra_class_filter", { value })
      );
      applySettings(settings);
      setSavedMessage("已保存");
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  }, [applySettings]);

  const saveAutoFriendRequest = useCallback(async (value: boolean) => {
    setSaving(true);
    setError(null);
    try {
      applySettings(normalizeRecognitionSettings(
        await invoke<RecognitionSettings>("set_auto_friend_request", { value })
      ));
      setSavedMessage("已保存");
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  }, [applySettings]);

  return (
    <Box className="settings-section-panel settings-basic">
      <Flex direction="column" className="recognition-setting-block">
        <section className="settings-basic-group" aria-label="外观">
          <Heading as="h3" size="3" className="settings-basic-group-title">外观</Heading>
          <SettingsRow label="主题" description="选择界面主题颜色"
            help={colorThemeError && <Text size="1" color="red" role="alert">{colorThemeError}</Text>}>
            <MashSelect label="主题" placeholder={colorThemeError ? "读取失败" : "正在读取…"} value={colorTheme ?? ""}
              onValueChange={(value) => void saveColorTheme(value)}
              disabled={savingColorTheme || !colorTheme || !onColorThemeChange}>
              <MashSelect.Item value="blue">蓝色</MashSelect.Item>
              <MashSelect.Item value="violet">紫色</MashSelect.Item>
              <MashSelect.Item value="gold">香槟金</MashSelect.Item>
            </MashSelect>
            {colorThemeError && onColorThemeReload && (
              <SettingsResourceAction onClick={() => void onColorThemeReload()}>重试</SettingsResourceAction>
            )}
          </SettingsRow>
          <SettingsRow label="字号" description="调整当前账号配置的界面文字大小"
            help={fontScale?.error && (
              <Flex align="center" gap="2" wrap="wrap">
                <Text size="1" color="red" role="alert">{fontScale.error}</Text>
                {!fontScale.value && (
                  <SettingsResourceAction onClick={() => void fontScale.request()}>重试读取</SettingsResourceAction>
                )}
              </Flex>
            )}>
            <MashSelect
              label="字号"
              placeholder={fontScale?.error ? "读取失败" : "选择字号"}
              value={fontScale?.value?.toString() ?? ""}
              disabled={!fontScale || fontScale.pending}
              onValueChange={raw => {
                const scale = Number(raw);
                if (isAppFontScale(scale)) void fontScale?.request(scale);
              }}
            >
              {APP_FONT_SCALES.map(scale => (
                <MashSelect.Item key={scale} value={String(scale)}>{scale}%</MashSelect.Item>
              ))}
            </MashSelect>
          </SettingsRow>
          <SettingsRow label="技能设置" description="可切换经典模式或简易模式（Chaldea 模式）">
            <MashSelect label="技能设置" value={skillEditorLayout} onValueChange={value => void saveSkillEditorLayout(value as SkillEditorLayout)} disabled={saving}>
              <MashSelect.Item value="guided">经典模式</MashSelect.Item>
              <MashSelect.Item value="simple">简易模式（Chaldea 模式）</MashSelect.Item>
            </MashSelect>
          </SettingsRow>
          <SettingsRow label="御主性别" description="仅影响 Mash 中的御主显示">
            <MashSelect label="御主性别" value={mysticCodeGender ?? "female"}
              onValueChange={(value) => void saveMysticCodeGender(value as MysticCodeGender)} disabled={saving || savingGender}>
              <MashSelect.Item value="female">女</MashSelect.Item>
              <MashSelect.Item value="male">男</MashSelect.Item>
            </MashSelect>
          </SettingsRow>
        </section>
        <section className="settings-basic-group" aria-label="运行">
          <Heading as="h3" size="3" className="settings-basic-group-title">运行</Heading>
          <TouchControlSetting active={active} />
          <SettingsRow label="自动展开" description="控制开始战斗后自动展开面板">
            <MashSelect label="自动展开" value={battleStartPanel}
              onValueChange={(value) => void saveBattleStartPanel(value as BattleStartPanel)} disabled={saving}>
              <MashSelect.Item value="operationLog">操作日志</MashSelect.Item>
              <MashSelect.Item value="runStatus">运行状态</MashSelect.Item>
              <MashSelect.Item value="none">不弹出</MashSelect.Item>
            </MashSelect>
          </SettingsRow>
          <SettingsRow label="额外职阶筛选" description={<><strong>此为国服特有功能</strong>，助战为额外职阶时，可长按并选择具体职阶</>}>
            <DiamondSwitch checked={enableExtraClassFilter} onCheckedChange={(value) => void saveEnableExtraClassFilter(value)}
              disabled={saving} aria-label="额外职阶筛选" />
          </SettingsRow>
          <SettingsRow label="自动申请好友" description="结算页的申请好友按钮处于激活状态时自动申请好友">
            <DiamondSwitch checked={autoFriendRequest} onCheckedChange={(value) => void saveAutoFriendRequest(value)}
              disabled={saving} aria-label="自动申请好友" />
          </SettingsRow>
        </section>
        <section className="settings-basic-group" aria-label="牵绊">
          <Heading as="h3" size="3" className="settings-basic-group-title">牵绊</Heading>
          <SettingsRow label="自动截图" description="牵绊升级后自动截图并保存">
            <SettingsResourceAction
              onClick={() => void openBondLevelUpScreenshotFolder()} disabled={saving}>打开截图文件夹 <span aria-hidden="true">↗</span></SettingsResourceAction>
            <DiamondSwitch checked={autoCaptureBondLevelUp} disabled={saving} aria-label="自动截图"
              onCheckedChange={(value) => void saveBondStopSetting("set_auto_capture_bond_level_up", value)} />
          </SettingsRow>
          <SettingsRow label="升级自动停止" description="任意牵绊升级后自动停止">
            {stopOnBondMaxLevel ? (
              <Tooltip content="牵绊满级自动停止已开启；关闭满级开关后可修改此项">
                <Box tabIndex={0}>
                  <DiamondSwitch checked={stopOnBondLevelUp} disabled aria-label="升级自动停止"
                    onCheckedChange={(value) => void saveBondStopSetting("set_stop_on_bond_level_up", value)} />
                </Box>
              </Tooltip>
            ) : <DiamondSwitch checked={stopOnBondLevelUp} disabled={saving} aria-label="升级自动停止"
              onCheckedChange={(value) => void saveBondStopSetting("set_stop_on_bond_level_up", value)} />}
          </SettingsRow>
          <SettingsRow label="满级自动停止" description="任意牵绊满级后自动停止">
            <DiamondSwitch checked={stopOnBondMaxLevel} disabled={saving} aria-label="满级自动停止"
              onCheckedChange={(value) => void saveBondStopSetting("set_stop_on_bond_max_level", value)} />
          </SettingsRow>
        </section>
        <Flex align="center" gap="2">
          {saving && (
            <FooterNote role="status">保存中…</FooterNote>
          )}
          {savedMessage && !saving && (
            <FooterNote role="status">{savedMessage}</FooterNote>
          )}
          {error && !saving && (
            <FooterNote role="alert">{error}</FooterNote>
          )}
        </Flex>

      </Flex>
    </Box>
  );
}
