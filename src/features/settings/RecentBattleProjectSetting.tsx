import { useEffect, useState } from "react";
import { Flex, Text, TextField } from "@radix-ui/themes";
import { invoke } from "../../tauri";
import { getRecentBattleProjects } from "../projects/recentBattleProjects";
import { SettingsResourceAction, SettingsResourceRow } from "./SettingsResourceRow";

const label = "最近使用的队伍数量";

export function RecentBattleProjectSetting() {
  const [draft, setDraft] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let active = true;
    void getRecentBattleProjects().then((settings) => {
      if (active && settings) setDraft((current) => current ?? String(settings.limit));
    }).catch((reason) => {
      if (active) setError(String(reason));
    });
    return () => { active = false; };
  }, []);

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      const saved = await invoke<number>("set_recent_battle_project_limit", { limit: Number(draft) });
      setDraft(String(saved));
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSaving(false);
    }
  };

  return (
    <SettingsResourceRow
      label={label}
      description="选择队伍时显示最近出战的队伍，设为 0 可隐藏。"
      feedback={error && <Text size="1" color="red" role="alert">{error}</Text>}
    >
      <form onSubmit={(event) => { event.preventDefault(); void save(); }}>
        <Flex align="center" gap="3">
          <TextField.Root
            type="number" min={0} step={1} required aria-label={label}
            className="recognition-threshold-input" value={draft ?? ""} disabled={saving}
            onChange={(event) => setDraft(event.currentTarget.value)}
          />
          <SettingsResourceAction type="submit" loading={saving}>保存</SettingsResourceAction>
        </Flex>
      </form>
    </SettingsResourceRow>
  );
}
