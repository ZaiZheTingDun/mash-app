import { execFileSync } from "node:child_process";
import { appendFileSync } from "node:fs";

const checks = ["frontend", "rust", "cv", "cv_build", "scripts", "workflows", "beta"];
const commitSha = /^(?!0{40}$)[a-f0-9]{40}$/;
const utf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });

const docs = /^(?:(?:docs|openspec)\/|[^/]+\.mdx?$|(?:src(?:-tauri)?|sidecar\/cv-(?:code|runtime))\/AGENTS\.md$|(?:src-tauri\/resources|sidecar\/cv-(?:code|runtime))\/README\.md$)/;
// Only code and actions used for post-publish cleanup belong on this list.
const postPublish = /^(?:scripts\/shared\/app-release\/post-publish\/|\.github\/actions\/app-release-post-publish\/|scripts\/__tests__\/app-release-post-publish\.test\.mjs$)/;
const fullCheck = new Set([
  ".github/workflows/app-release.yml",
  ".github/workflows/changes.yml",
  "scripts/shared/ci-changes.mjs",
  "scripts/__tests__/ci-changes.test.mjs",
]);

// Rules overlap for shared inputs. The union determines which jobs run.
const buildRules = [
  [/^(?:src\/|public\/|index\.html$|(?:vite|vitest|eslint)\.config\.[^/]+$|tsconfig[^/]*\.json$)/, ["frontend"]],
  [/^(?:package\.json|pnpm-lock\.yaml|pnpm-workspace\.yaml|\.npmrc)$/, ["frontend", "scripts"]],
  [/^src-tauri\//, ["rust", "scripts"]],
  [/^src\/types\//, ["rust", "cv"]],
  [/^src-tauri\/src\/(?:(?:commands|screen)\/|(?:screen|lib)\.rs$)/, ["frontend", "cv"]],
  [/^(?:sidecar\/cv-code\/|src-tauri\/(?:build(?:_support)?\.rs$|resources\/(?:scrcpy\/|servers\/|runtime-manifest\.json$)))/, ["cv"]],
  [/^(?:sidecar\/cv-runtime\/|scripts\/(?:macos\/build-cv\.sh|windows\/(?:build-cv|common)\.ps1)$)/, ["cv", "cv_build"]],
  [/^scripts\/windows\/prepare-windows-adb\.ps1$/, ["rust", "cv", "cv_build"]],
  [/^(?:scripts\/|\.codex\/skills\/|tsconfig\.scripts\.json$)/, ["scripts"]],
  [/^\.github\/workflows\/frontend\.yml$/, ["frontend", "workflows"]],
  [/^\.github\/workflows\/rust\.yml$/, ["rust", "scripts", "workflows"]],
  [/^\.github\/workflows\/cv\.yml$/, ["cv", "cv_build", "workflows"]],
];

function checksForPath(file) {
  if (docs.test(file)) return [];
  if (postPublish.test(file)) return ["scripts", "workflows"];
  if (fullCheck.has(file)) return checks;

  const affected = buildRules.flatMap(([pattern, jobs]) => pattern.test(file) ? jobs : []);
  return affected.length ? [...affected, "beta"] : checks;
}

function git(...args) {
  return utf8.decode(execFileSync("git", args, { stdio: ["ignore", "pipe", "pipe"] }));
}

function changedPaths(event, before, after) {
  if (!commitSha.test(before) || !commitSha.test(after)) {
    throw new Error("event is missing a comparison commit");
  }
  let base = before;
  if (event === "pull_request") {
    if (git("rev-parse", "--is-shallow-repository").trim() !== "false") {
      throw new Error("PR comparison requires complete history");
    }
    const mergeBase = git("merge-base", "--all", before, after).trim();
    if (!commitSha.test(mergeBase)) {
      throw new Error("PR comparison has no unique merge base");
    }
    base = mergeBase;
  }
  // Keep both paths of a rename so a source moved into docs still triggers builds.
  return git("diff", "--name-only", "--no-renames", "--ignore-submodules=none", "-z", base, after, "--")
    .split("\0").filter(Boolean);
}

const { EVENT_NAME, BEFORE_SHA, AFTER_SHA, GITHUB_OUTPUT, GITHUB_STEP_SUMMARY } = process.env;
let selected = new Set(checks);
if (EVENT_NAME === "push" || EVENT_NAME === "pull_request") {
  try {
    selected = new Set(changedPaths(EVENT_NAME, BEFORE_SHA, AFTER_SHA).flatMap(checksForPath));
  } catch (error) {
    console.warn(`::warning::Could not reliably compare changes (${error.status ?? error.message}). Running all checks.`);
  }
}

appendFileSync(GITHUB_OUTPUT, checks.map(check => `${check}=${selected.has(check)}\n`).join(""));
if (EVENT_NAME === "push" && !selected.has("beta") && GITHUB_STEP_SUMMARY) {
  const reason = selected.has("scripts") ? "only release checks are needed" : "only documentation changed or the diff is empty";
  appendFileSync(GITHUB_STEP_SUMMARY, `Beta build skipped because ${reason}.\n`);
}
