import fs from "node:fs";

// Keep PR references in the Markdown source only. The updater has no author lookup.
export function formatPullRequestCredits(notes, authorForPullRequest) {
  return notes.replace(/[ \t]*<!--[ \t]*pr:([^<>\r\n]*)-->[ \t]*$/gim, (_, references) => {
    if (!authorForPullRequest) return "";
    const authors = new Set();
    for (const number of references.trim().split(/\s*,\s*/)) {
      if (!/^[1-9]\d*$/.test(number)) continue;
      const login = authorForPullRequest(number);
      if (login) authors.add(`@${login}`);
    }
    return authors.size ? ` - ${[...authors].join("、")}` : "";
  });
}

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
