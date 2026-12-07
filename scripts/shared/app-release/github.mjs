import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { digest } from "../release-artifacts.mjs";
import { betaVersionPattern } from "../release-state.mjs";
import { runCommand, gitCommand, resolveTagCommit, hashBytes, releaseTag } from "./common.mjs";
import { releaseNotes } from "../release-notes.mjs";

export function publishTags(receipt) {
  const tags = [{ name: releaseTag(receipt.plan), commit: receipt.releaseSha }];
  for (const tag of tags) {
    const existingCommit = resolveTagCommit(tag.name);
    if (existingCommit && existingCommit !== tag.commit) {
      throw new Error(`Refusing to move tag ${tag.name}`);
    }
    if (!existingCommit) {
      gitCommand("tag", tag.name, tag.commit);
    }
    gitCommand("push", "origin", `refs/tags/${tag.name}`);
  }
}

function githubReleases(receipt, directory) {
  const { plan } = receipt;
  const beta = plan.channel === "beta";
  const appFiles = [path.join(directory, "app-release.json")];
  for (const build of receipt.builds) {
    for (const file of build.files) {
      appFiles.push(path.join(directory, build.platform, file.name));
    }
  }
  const releases = [
    {
      tag: releaseTag(plan),
      title: `${plan.productName} v${plan.appVersion}`,
      files: appFiles,
      notes: beta
        ? `Built from main commit \`${plan.sourceSha}\`.`
        : releaseNotes(fs.readFileSync("CHANGELOG.md", "utf8"), plan.appVersion),
      beta,
    },
  ];
  return releases;
}

function findGithubRelease(tag, gh) {
  try {
    return JSON.parse(gh(["release", "view", tag, "--json", "assets,isDraft"]));
  } catch (error) {
    const details = `${error.message}\n${error.stderr ?? ""}`;
    if (/release not found|HTTP 404|Not Found/i.test(details)) {
      return null;
    }
    throw error;
  }
}

function ensureGithubRelease(release, workDirectory, gh) {
  const existing = findGithubRelease(release.tag, gh);
  if (existing) {
    return existing;
  }
  if (!release.notes) {
    throw new Error("Missing release notes");
  }
  const notesFile = path.join(workDirectory, "notes.md");
  fs.writeFileSync(notesFile, release.notes);
  gh([
    "release",
    "create",
    release.tag,
    "--verify-tag",
    "--draft",
    ...(release.beta ? ["--prerelease", "--latest=false"] : []),
    "--title",
    release.title,
    "--notes-file",
    notesFile,
  ]);
  return { assets: [], isDraft: true };
}

function verifyGithubAsset(release, existing, file, workDirectory, gh) {
  // GitHub replaces spaces with periods in uploaded asset names.
  const name = path.basename(file).replaceAll(" ", ".");
  const assetExists = existing.assets.some((asset) => asset.name === name);
  if (!assetExists) {
    if (!existing.isDraft) {
      throw new Error(`Published GitHub release is missing ${name}`);
    }
    gh(["release", "upload", release.tag, file]);
  }
  const downloadDirectory = path.join(workDirectory, hashBytes(`${release.tag}/${name}`));
  fs.mkdirSync(downloadDirectory);
  gh(["release", "download", release.tag, "--pattern", name, "--dir", downloadDirectory]);
  if (digest(path.join(downloadDirectory, name)) !== digest(file)) {
    throw new Error(`GitHub asset differs: ${release.tag}/${name}`);
  }
}

export function publishGithub(receipt, directory, gh = (args) => runCommand("gh", args)) {
  const releases = githubReleases(receipt, directory);
  const workDirectory = fs.mkdtempSync(path.join(os.tmpdir(), "mash-github-release-"));
  try {
    for (const release of releases) {
      const existing = ensureGithubRelease(release, workDirectory, gh);
      for (const file of release.files) {
        verifyGithubAsset(release, existing, file, workDirectory, gh);
      }
    }
    // Verify every attachment before publishing.
    for (const release of releases) {
      const releaseFlags = release.beta ? ["--prerelease", "--latest=false"] : ["--latest"];
      gh(["release", "edit", release.tag, "--draft=false", ...releaseFlags]);
    }
  } finally {
    fs.rmSync(workDirectory, { recursive: true, force: true });
  }
}

export function pruneGithubBetaReleases(gh = (args) => runCommand("gh", args)) {
  const endpoint = "repos/{owner}/{repo}/releases";
  const listing = gh([
    "api", "--paginate", `${endpoint}?per_page=100`,
    "--jq", ".[] | {id, tag_name, draft, prerelease, published_at}",
  ]);
  const tagPrefix = "beta/v";
  const betaReleases = listing.split("\n").filter(Boolean).map((line) => JSON.parse(line))
    .filter(({ tag_name: tag, draft, prerelease, published_at: publishedAt }) =>
      !draft && prerelease && publishedAt && tag.startsWith(tagPrefix) &&
      betaVersionPattern.test(tag.slice(tagPrefix.length)),
    )
    .sort((a, b) => b.published_at.localeCompare(a.published_at) || b.id - a.id);

  for (const release of betaReleases.slice(3)) {
    gh(["api", "--method", "DELETE", `${endpoint}/${release.id}`]);
    console.log(`Deleted GitHub Beta release ${release.tag_name}`);
  }
}
