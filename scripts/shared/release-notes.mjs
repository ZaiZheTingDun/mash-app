import fs from "node:fs";

export function changelogSections(changelog) {
  return changelog.split(/^## /m).slice(1).map((section) => {
    const [heading, ...lines] = section.split(/\r?\n/);
    return { heading, notes: lines.join("\n").trim() };
  });
}

export function releaseNotes(changelog, version) {
  const sections = changelogSections(changelog);
  const target = sections.find(({ heading }) => heading.startsWith(`v${version} - `));
  return target?.notes ?? sections.find(({ heading }) => heading === "未发布")?.notes ?? "";
}

export function readChangelog() {
  try {
    return fs.readFileSync("CHANGELOG.md", "utf8");
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
    return "";
  }
}
