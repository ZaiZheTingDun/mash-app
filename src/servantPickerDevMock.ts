import type { ServantPickerSettings } from "./types/appUiSettings";
import type { Servant } from "./types/servant";

// Small, explicit examples for preview catalogs. The native command owns
// transliteration, fuzzy matching and ranking.
const searchExamples: Record<number, string[]> = {
  1: ["学妹", "马修", "maxiu", "mx"],
  2: ["aertuoliya", "aetly", "阿托雅"],
  16: ["大英雄", "大雄", "alashi", "als"],
  37: ["kongming", "km"],
  150: ["meilin", "ml", "梅琳", "meiln", "まーりん", "maarin"],
  215: ["斯卡薩哈", "sikaha", "sikasaha"],
  284: ["c呆", "术呆", "aertuoliya", "aetly", "阿托雅"],
  316: ["奧伯隆", "奥宝", "aobolong", "abl", "おべろん", "oberon"],
  386: ["狂呆", "aertuoliya", "aetly", "阿托雅"],
};

export function searchPreviewServants(servants: Servant[], query: string) {
  const normalize = (text: string) => text.normalize("NFKC").toLowerCase().replace(/\s/g, "");
  const q = normalize(query);
  return servants.filter(s => String(s.id) === q || [
    s.name_cn, s.name_cn_server, s.nameTW, s.name_jp, s.name_en, s.name_other, s.noblePhantasmName,
    ...(s.searchNames ?? []),
    ...(s.overWriteServantNames ?? []).flatMap(alias => [alias.nameCn, alias.nameJp, alias.nameTw]),
    ...(searchExamples[s.id] ?? []),
  ].some(name => name && normalize(name).includes(q))).map(s => s.variantKey);
}

export function createServantPickerMock() {
  const settings: ServantPickerSettings = { layout: "list", gridSize: "medium" };
  return {
    read: () => ({ ...settings }),
    update(action: unknown) {
      if (action === "toggleLayout") {
        settings.layout = settings.layout === "list" ? "grid" : "list";
      } else if (action === "cycleGridSize") {
        const next = { small: "medium", medium: "large", large: "small" } as const;
        settings.gridSize = next[settings.gridSize];
      } else {
        throw new Error("无效的显示设置操作");
      }
      return { ...settings };
    },
  };
}
