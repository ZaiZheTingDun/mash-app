import { Cross1Icon } from "@radix-ui/react-icons";
import { Box, Flex, IconButton, Text } from "@radix-ui/themes";
import { UpdateLogMarkdown } from "./UpdateLogMarkdown";

interface UpdateLogPanelProps {
  currentVersion: string;
  version: string;
  notes?: string;
  error?: string | null;
  onClose: () => void;
}

export function UpdateLogPanel({ currentVersion, version, notes, error, onClose }: UpdateLogPanelProps) {
  const body = notes?.trim();

  return (
    <Box role="region" aria-label="更新日志" className="operation-log-panel">
      <Flex align="center" justify="between" className="operation-log-header">
        <Text size="1" weight="bold">更新日志</Text>
        <IconButton variant="ghost" color="gray" aria-label="关闭更新日志" onClick={onClose}>
          <Cross1Icon width={15} height={15} />
        </IconButton>
      </Flex>
      <Box className="update-log-content">
        <Text as="p" size="2" weight="bold">Mash {version} 已可用，当前版本为 {currentVersion}。</Text>
        {body && body.toLowerCase() !== `mash ${version.toLowerCase()}`
          ? <UpdateLogMarkdown body={body} />
          : <Text as="p" size="2" color="gray" mt="2">该版本暂无更新说明。</Text>}
        {error && <Text as="p" size="2" color="red" mt="2" role="alert">更新失败：{error}</Text>}
      </Box>
    </Box>
  );
}
