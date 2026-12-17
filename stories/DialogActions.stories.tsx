import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { fn, userEvent, within } from "storybook/test";
import { previewDiagnostic, previewNative } from "../.storybook/tauri";
import { GrandOutputSettings } from "../src/features/advanced/AdvancedGrandOutputSettings";
import { CommandCodeSelect } from "../src/features/battle/CommandCodeSelect";
import { FormationShareFeedback } from "../src/features/projects/FormationShareFeedback";
import { useFormationShare } from "../src/features/projects/useFormationShare";
import { DeviceSelector } from "../src/features/status/DeviceSelector";
import { EmulatorSelector } from "../src/features/status/EmulatorSelector";
import { RecognitionDiagnosticActions } from "../src/features/status/RecognitionDiagnosticActions";
import { toPartyMembers } from "../src/features/team/partyServants";

const meta = { id: "dialog-actions", title: "业务组件/弹窗操作" } satisfies Meta;
export default meta;
type Story = StoryObj<typeof meta>;

function openDialog(title: string, ...actions: (string | RegExp)[]): Story["play"] {
  return async ({ canvasElement }) => {
    const body = within(canvasElement.ownerDocument.body);
    for (const name of actions) {
      await userEvent.click(await body.findByRole("button", { name }));
    }
    await body.findByRole("dialog", { name: title });
  };
}

export const CommandCode: Story = {
  name: "选择纹章",
  render: () => <CommandCodeSelect onChange={fn()} />,
  play: openDialog("选择纹章", "选择纹章"),
};

function SharePreview() {
  const share = useFormationShare("sample");
  return <>
    <button onClick={share.share}>分享编队</button>
    <FormationShareFeedback {...share} />
  </>;
}

export const Share: Story = {
  name: "分享编队",
  render: () => <SharePreview />,
  play: openDialog("分享编队", "分享编队"),
};

export const Grand: Story = {
  name: "冠位从者设置",
  render: () => <GrandOutputSettings
    faces={{}}
    partyMembers={toPartyMembers([
      { id: 2, variantKey: "2:1", name_cn: "阿尔托莉雅", name_jp: "", name_en: "", class: "Saber", rarity: 5, noblePhantasmCard: "buster" },
      { id: 3, variantKey: "3:1", name_cn: "阿尔托莉雅〔Alter〕", name_jp: "", name_en: "", class: "Saber", rarity: 4, noblePhantasmCard: "buster" },
    ])}
    grandServants={[{ slotIndex: 0 }, { slotIndex: 1 }]}
  />,
  play: openDialog("冠位从者设置", /^副冠位/),
};

export const Diagnostic: Story = {
  name: "识别失败诊断",
  beforeEach: previewDiagnostic,
  render: () => <RecognitionDiagnosticActions />,
  play: openDialog("识别失败诊断", "识别失败诊断"),
};

export const Native: Story = {
  name: "选择 MuMu 实例",
  beforeEach: previewNative,
  render: () => <DeviceSelector runnerRunning={false} />,
  play: openDialog("选择 MuMu 实例", /MuMu · 实例 #0/, "选择设备"),
};

export const Adb: Story = {
  name: "选择 ADB 设备",
  render: () => <DeviceSelector runnerRunning={false} />,
  play: openDialog("选择 ADB 设备", "游戏未连接", "选择设备"),
};

const reportSupport = fn();
function EmulatorPreview() {
  const [open, setOpen] = useState(true);
  return <EmulatorSelector open={open} onOpenChange={setOpen} disabled={false} onSupportChange={reportSupport} />;
}

export const Emulator: Story = {
  name: "选择模拟器",
  render: () => <EmulatorPreview />,
  play: async ({ canvasElement }) => {
    await within(canvasElement.ownerDocument.body).findByRole("button", { name: "本次跳过 MuMu 检查" });
  },
};
