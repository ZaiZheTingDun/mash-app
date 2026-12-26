import mash from "./assets/preview/pickers/s1.webp";
import altria from "./assets/preview/pickers/s2.webp";
import type { PinnedSupport, SupportCapture } from "./types/pinnedSupport";

const samples = [
  { masterName: "星空下的迦勒底御主", servantName: "玛修·基列莱特", image: mash },
  { masterName: "未识别", servantName: "阿尔托莉雅", image: altria },
];

// Browser previews use local picker art with fictitious player names.
async function imageFor(index: number, avatar: boolean) {
  const { image, masterName, servantName } = samples[index];
  const face = new Image();
  face.src = image;
  await face.decode();
  const canvas = document.createElement("canvas");
  canvas.width = avatar ? 112 : 780;
  canvas.height = 112;
  const context = canvas.getContext("2d")!;
  context.fillStyle = "#234c85";
  context.fillRect(0, 0, canvas.width, canvas.height);
  context.drawImage(face, 0, 0, 112, 112);
  if (!avatar) {
    context.fillStyle = "#ffffff";
    context.font = "22px sans-serif";
    context.fillText(masterName, 140, 38);
    context.fillText(servantName, 140, 82);
    context.fillStyle = "#fcda94";
    context.fillText(index ? "Lv. 100" : "Lv. 90", 638, 82);
  }
  return canvas.toDataURL().split(",")[1];
}

export function createPinPreview() {
  const saved = new Map<string, { target: PinnedSupport; previewPng: string }>();
  const previews = new Map<string, string>();
  return {
    saved,
    preview(projectId: string) {
      const savedRow = saved.get(projectId);
      if (!savedRow) throw new Error("当前队伍没有固定助战");
      return savedRow.previewPng;
    },
    async capture(): Promise<SupportCapture> {
      const rows = await Promise.all(samples.map(async ({ masterName, servantName }, index) => ({
        masterName, servantName, previewPng: await imageFor(index, false),
        candidateId: String(index), selectable: true,
      })));
      for (const row of rows) previews.set(row.candidateId, row.previewPng);
      return { captureId: "preview", rows };
    },
    async select(projectId: string, candidateId: string, warning?: string | null) {
      const index = Number(candidateId);
      const { masterName, servantName } = samples[index];
      const target: PinnedSupport = {
        masterName, servantName, avatarPng: await imageFor(index, true),
        servantId: index ? null : 1, variantKey: index ? null : "1:1",
        warning: warning === undefined ? (index ? "无法确认是否与配置一致，请检查技能和出卡" : null) : warning,
      };
      saved.set(projectId, { target, previewPng: previews.get(candidateId) ?? await imageFor(index, false) });
      return target;
    },
  };
}
