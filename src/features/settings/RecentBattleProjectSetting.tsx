import { useEffect, useRef, useState } from "react";
import { Text, TextField } from "@radix-ui/themes";
import { getRecentBattleProjects, setRecentBattleProjectLimit } from "../projects/recentBattleProjects";
import { SettingsRow } from "./SettingsRow";

const label = "最近使用的队伍数量";

export function RecentBattleProjectSetting() {
  const [draft, setDraft] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const editSequence = useRef(0);

  useEffect(() => {
    let active = true;
    void getRecentBattleProjects().then((settings) => {
      if (active && !editSequence.current && settings) setDraft(String(settings.limit));
    }).catch((reason) => {
      if (active && !editSequence.current) setError(String(reason));
    });
    return () => { active = false; };
  }, []);

  const updateDraft = async (value: string, valid: boolean) => {
    const sequence = ++editSequence.current;
    setDraft(value);
    setSaved(false);
    setError(null);
    if (!value || !valid) return;
    try {
      await setRecentBattleProjectLimit(Number(value));
      if (editSequence.current === sequence) setSaved(true);
    } catch (reason) {
      if (editSequence.current === sequence) setError(String(reason));
    }
  };

  return (
    <SettingsRow
      label={label}
      description="选择队伍时显示最近出战的队伍，设为 0 可隐藏。"
      help={<>
        {error && <Text size="1" color="red" role="alert">{error}</Text>}
        {saved && <Text size="1" color="green" role="status">已自动保存</Text>}
      </>}
    >
      <TextField.Root
        type="number" min={0} step={1} required aria-label={label}
        className="recognition-threshold-input" value={draft}
        onChange={(event) => void updateDraft(event.currentTarget.value, event.currentTarget.validity.valid)}
      />
    </SettingsRow>
  );
}
