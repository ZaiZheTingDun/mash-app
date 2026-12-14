import { Dialog } from "../../components/common/MashDialog";
import { Badge, Box, Button, DataList, Flex, Spinner, Text } from "@radix-ui/themes";
import type { SelfCheckAssetGroup, SelfCheckStatus } from "../../types/selfCheck";
import { SERVER_LABELS, isServer } from "../../types/server";

interface SelfCheckDialogProps {
  open: boolean;
  loading: boolean;
  status: SelfCheckStatus | null;
  error: string | null;
  onOpenChange: (open: boolean) => void;
}

function versionLabel(value: number | null): string {
  return value == null ? "未安装" : `v${value}`;
}

function healthBadge(ok: boolean): JSX.Element {
  return (
    <Badge color={ok ? "green" : "red"} variant="soft">
      {ok ? "有" : "无"}
    </Badge>
  );
}

function installBadge(installed: boolean): JSX.Element {
  return (
    <Badge color={installed ? "green" : "amber"} variant="soft">
      {installed ? "已安装" : "未安装"}
    </Badge>
  );
}

function AssetGroupRow({
  label,
  classifier,
  value,
}: {
  label: string;
  classifier: string;
  value: SelfCheckAssetGroup;
}) {
  return (
    <DataList.Item align="center">
      <DataList.Label minWidth="120px">{label}</DataList.Label>
      <DataList.Value>
        <Flex align="center" justify="between" gap="5" className="self-check-asset-value">
          <Text size="2">{value.entries} {classifier}</Text>
          <Flex align="center" gap="5" wrap="wrap">
            <Flex align="center" gap="2">
              <Text size="2" color="gray">
                图片
              </Text>
              {healthBadge(value.hasImage)}
            </Flex>
            <Flex align="center" gap="2">
              <Text size="2" color="gray">
                JSON
              </Text>
              {healthBadge(value.hasJson)}
            </Flex>
          </Flex>
        </Flex>
      </DataList.Value>
    </DataList.Item>
  );
}

export function SelfCheckContent({
  loading,
  status,
  error,
}: {
  loading: boolean;
  status: SelfCheckStatus | null;
  error: string | null;
}) {
  if (loading) {
    return (
      <Flex align="center" gap="2">
        <Spinner size="1" />
        <Text size="2">正在自检...</Text>
      </Flex>
    );
  }

  if (error) {
    return (
      <Text size="2" color="red">
        自检失败：{error}
      </Text>
    );
  }

  if (!status) {
    return null;
  }

  return (
    <>
      <Box>
        <Text as="div" size="2" weight="bold" mb="2">
          版本信息
        </Text>
        <DataList.Root>
          <DataList.Item>
            <DataList.Label minWidth="120px">软件版本</DataList.Label>
            <DataList.Value>{status.appVersion}</DataList.Value>
          </DataList.Item>
          <DataList.Item align="center">
            <DataList.Label minWidth="120px">CV runtime</DataList.Label>
            <DataList.Value>
              <Flex align="center" justify="between" gap="4" className="self-check-data-value">
                <Text size="2">{status.cvRuntimeVersion}</Text>
                {installBadge(status.cvRuntimeInstalled)}
              </Flex>
            </DataList.Value>
          </DataList.Item>
          <DataList.Item>
            <DataList.Label minWidth="120px">资源包版本</DataList.Label>
            <DataList.Value>
              {versionLabel(status.assetVersion)} / 目标 v{status.appAssetsVersion}
            </DataList.Value>
          </DataList.Item>
        </DataList.Root>
      </Box>

      <Box>
        <Text as="div" size="2" weight="bold" mb="2">识别模板</Text>
        <Flex direction="column" gap="3">
          {status.templates.map((group) => (
            <Box key={group.server}>
              <Flex align="center" justify="between" gap="3">
                <Text size="2">{isServer(group.server) ? SERVER_LABELS[group.server] : group.server} · 已检查 {group.checked} 张</Text>
                <Badge color={group.errors.length === 0 ? "green" : "red"}>
                  {group.errors.length === 0 ? "正常" : `${group.errors.length} 项异常`}
                </Badge>
              </Flex>
              {group.errors.length > 0 && (
                <Box mt="2">
                  <details>
                    <summary>查看模板异常</summary>
                    <Box maxHeight="200px" overflow="auto" mt="2">
                      {group.errors.map((message) => <Text as="div" size="2" color="red" key={message}>{message}</Text>)}
                    </Box>
                  </details>
                </Box>
              )}
            </Box>
          ))}
        </Flex>
      </Box>

      <Box>
        <Text as="div" size="2" weight="bold" mb="2">
          资源包
        </Text>
        <DataList.Root>
          <AssetGroupRow label="从者" classifier="骑" value={status.servants} />
          <AssetGroupRow label="概念礼装" classifier="张" value={status.ces} />
        </DataList.Root>
      </Box>
    </>
  );
}

export function SelfCheckDialog({
  open,
  loading,
  status,
  error,
  onOpenChange,
}: SelfCheckDialogProps) {
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Content maxWidth="560px">
        <Dialog.Title size="4">自检结果</Dialog.Title>
        <Flex direction="column" gap="4">
          <SelfCheckContent loading={loading} status={status} error={error} />

          <Dialog.Actions>
            <Dialog.Close>
              <Button type="button" variant="soft" color="gray">
                关闭
              </Button>
            </Dialog.Close>
          </Dialog.Actions>
        </Flex>
      </Dialog.Content>
    </Dialog.Root>
  );
}
