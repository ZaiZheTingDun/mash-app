import { useContext } from "react";
import { Flex, Text } from "@radix-ui/themes";
import { MashSelect } from "../../components/common/MashSelect";
import { APP_FONT_SCALES, isAppFontScale } from "../../types/theme";
import { SettingsResourceAction } from "./SettingsResourceRow";
import { SettingsRow } from "./SettingsRow";
import { AppFontScaleContext } from "./useAppFontScale";

export function FontScaleSetting() {
  const fontScale = useContext(AppFontScaleContext);

  return (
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
  );
}
