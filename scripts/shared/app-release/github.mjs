import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { digest } from "../release-artifacts.mjs";
import { runCommand, gitCommand, resolveTagCommit, hashBytes, releaseTag } from "./common.mjs";
import { formatPullRequestCredits, releaseNotes } from "../release-notes.mjs";

const maintainerId = 27152144; // @ZaiZheTingDun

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

function githubReleaseNotes(notes, gh) {
  const authors = new Map();
  return formatPullRequestCredits(notes, (number) => {
    if (authors.has(number)) return authors.get(number);
    let login;
    try {
      const response = gh(
        ["api", `repos/{owner}/{repo}/pulls/${number}`, "--jq", "{merged, user}"],
        { timeout: 10_000 },
      );
      const { merged, user } = JSON.parse(response);
      if (merged && user?.type === "User" && user.id !== maintainerId) {
        login = user.login;
      }
    } catch (error) {
      console.warn(`Could not look up the author of PR #${number}: ${error.message}`);
    }
    authors.set(number, login);
    return login;
  });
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
  fs.writeFileSync(notesFile, release.beta ? release.notes : githubReleaseNotes(release.notes, gh));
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

export function publishGithub(receipt, directory, gh = runCommand.bind(null, "gh")) {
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
