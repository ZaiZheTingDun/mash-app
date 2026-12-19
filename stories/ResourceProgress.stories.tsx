import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, within } from "storybook/test";
import { Button, Text } from "@radix-ui/themes";
import { Cross2Icon, DownloadIcon, UploadIcon } from "@radix-ui/react-icons";
import { ResourceProgress } from "../src/features/settings/ResourceProgress";
import { SettingsResourceAction, SettingsResourceRow } from "../src/features/settings/SettingsResourceRow";
import type { ResourceDownloadProgress } from "../src/types/resourceDownload";

const mb = 1024 * 1024;
const file: ResourceDownloadProgress = {
  kind: "servant-images", phase: "downloading",
  downloadedBytes: 286.5 * mb, totalBytes: 386 * mb, bytesPerSecond: 5 * mb, etaSeconds: 20,
};

interface Example {
  progress: ResourceDownloadProgress;
  setup?: boolean;
  failed?: boolean;
}

const meta = {
  id: "resource-progress",
  title: "业务组件/资源下载进度",
  parameters: { controls: { disable: true } },
  args: { progress: file, setup: false, failed: false },
  render: ({ progress, setup, failed }) => setup ? (
    <div className="setup-panel">
      <div className="setup-requirement missing">
        <Text size="3" weight="bold">CV 运行时</Text>
        <div className="asset-import-block">
          <div className="runtime-actions">
            <Button disabled variant="soft">下载中…</Button>
            <Button disabled variant="soft">从本地导入</Button>
          </div>
          <ResourceProgress label="CV 运行时" progress={progress} />
        </div>
      </div>
    </div>
  ) : (
    <div className="settings-section-panel settings-basic settings-resources">
      <div className="recognition-setting-block">
        <SettingsResourceRow
          label="素材包" description="未安装 · 需要 v25"
          progress={failed ? undefined : progress}
          feedback={failed && <Text role="status" color="red" size="1">下载失败：网络连接已中断</Text>}
        >
          {failed
            ? <SettingsResourceAction variant="soft"><DownloadIcon />在线更新</SettingsResourceAction>
            : <SettingsResourceAction color="gray"><Cross2Icon />取消下载</SettingsResourceAction>}
          <SettingsResourceAction disabled={!failed}><UploadIcon />从本地导入</SettingsResourceAction>
        </SettingsResourceRow>
      </div>
    </div>
  ),
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    if (args.failed) {
      await expect(canvas.queryByRole("progressbar")).toBeNull();
      await expect(canvas.getByText(/下载失败/)).toBeVisible();
      return;
    }
    const bar = canvas.getByRole("progressbar", { name: args.setup ? "CV 运行时下载进度" : "素材包下载进度" });
    await expect(bar).toBeVisible();
    if (args.progress.phase === "downloading" && args.progress.totalBytes) {
      await expect(canvas.getByText("74.2%")).toBeVisible();
      await expect(bar).toHaveAttribute("value", "74.2");
    } else {
      await expect(bar).not.toHaveAttribute("value");
      await expect(canvas.queryByText(/剩余约/)).toBeNull();
    }
  },
} satisfies Meta<Example>;

export default meta;
type Story = StoryObj<typeof meta>;
export const Downloading: Story = { name: "素材包下载" };
export const UnknownSize: Story = {
  name: "初始化 · 未知大小",
  args: { setup: true, progress: { ...file, kind: "runtime", totalBytes: null, etaSeconds: null } },
};
export const LongName: Story = {
  name: "长分包名",
  args: { progress: { ...file, kind: "additional-catalog-illustrations-v24-to-v25-part-00007" } },
};
export const Verifying: Story = {
  name: "校验补丁",
  args: { progress: { ...file, kind: "patch-v24-to-v25", phase: "verifying" } },
};
export const Installing: Story = {
  name: "安装运行时",
  args: { setup: true, progress: { ...file, kind: "runtime", phase: "installing" } },
};
export const Failed: Story = { name: "下载失败", args: { failed: true } };
