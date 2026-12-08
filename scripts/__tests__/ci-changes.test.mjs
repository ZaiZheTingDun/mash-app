import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const script = fileURLToPath(new URL("../shared/ci-changes.mjs", import.meta.url));
const all = ["beta", "cv", "cv_build", "frontend", "rust", "scripts", "workflows"];

function fixture(t) {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), "mash-ci-diff-"));
  t.after(() => fs.rmSync(cwd, { force: true, recursive: true }));
  const git = (...args) => execFileSync("git", args, { cwd, encoding: "utf8", stdio: "pipe" }).trim();
  const write = (file, value = "changed\n") => {
    const destination = path.join(cwd, file);
    fs.mkdirSync(path.dirname(destination), { recursive: true });
    fs.writeFileSync(destination, value);
  };
  const commit = () => {
    git("add", "--all");
    git("-c", "user.name=Mash CI test", "-c", "user.email=mash-ci-test@example.invalid",
      "commit", "--no-gpg-sign", "--quiet", "-m", "Test changes");
    return git("rev-parse", "HEAD");
  };
  git("init", "--quiet", "--initial-branch=main");
  write("src/App.tsx", "unchanged\n");
  const base = commit();

  function compare(event, before, after) {
    const output = path.join(cwd, ".git", "check-output");
    const summary = path.join(cwd, ".git", "check-summary");
    fs.writeFileSync(output, "");
    fs.writeFileSync(summary, "");
    const result = spawnSync(process.execPath, [script], {
      cwd,
      env: {
        ...process.env,
        EVENT_NAME: event,
        BEFORE_SHA: before,
        AFTER_SHA: after,
        GITHUB_OUTPUT: output,
        GITHUB_STEP_SUMMARY: summary,
      },
      encoding: "utf8",
    });
    assert.ifError(result.error);
    assert.equal(result.status, 0, result.stderr);
    const lines = fs.readFileSync(output, "utf8").trim().split("\n");
    assert.equal(lines.length, all.length, "Each job has an explicit output");
    return {
      checks: lines.filter(line => line.endsWith("=true")).map(line => line.split("=")[0]).sort(),
      warning: result.stderr,
      summary: fs.readFileSync(summary, "utf8"),
    };
  }

  return { base, write, git, commit, compare };
}

const matrix = [
  {
    name: "documentation",
    files: ["docs/diagram.png", "openspec/changes/example/.openspec.yaml", "README.mdx", "src/AGENTS.md"],
    expected: [],
    pushSummary: /only documentation/,
  },
  {
    name: "release cleanup like PR #208 under the dedicated paths",
    files: [
      "scripts/shared/app-release/post-publish/github.mjs",
      "scripts/shared/app-release/post-publish/cleanup.mjs",
      ".github/actions/app-release-post-publish/action.yml",
      "scripts/__tests__/app-release-post-publish.test.mjs",
      "docs/distribution.md",
    ],
    expected: ["scripts", "workflows"],
    pushSummary: /only release checks/,
  },
  {
    name: "packaged Markdown in the public directory",
    files: ["public/installer-help.md"],
    expected: ["beta", "frontend"],
  },
  {
    name: "installer packaging and signing config",
    files: ["src-tauri/tauri.conf.json", "scripts/windows/release-installer.ps1"],
    expected: ["beta", "rust", "scripts"],
  },
  {
    name: "signature verification during promotion",
    files: ["scripts/shared/app-release/publish.mjs"],
    expected: ["beta", "scripts"],
  },
  {
    name: "native CV runtime",
    files: ["sidecar/cv-runtime/poetry.lock"],
    expected: ["beta", "cv", "cv_build"],
  },
  {
    name: "shared release workflow",
    files: [".github/workflows/app-release.yml"],
    expected: all,
  },
  {
    name: "mixed application and release cleanup",
    files: ["src/App.tsx", "scripts/shared/app-release/post-publish/retention.ts"],
    expected: ["beta", "frontend", "scripts", "workflows"],
  },
];

for (const { name, files, expected, pushSummary } of matrix) {
  test(`PR and main push select the jobs for ${name}`, (t) => {
    const repo = fixture(t);
    for (const file of files) repo.write(file);
    const head = repo.commit();
    const pr = repo.compare("pull_request", repo.base, head);
    const push = repo.compare("push", repo.base, head);
    assert.deepEqual(pr.checks, expected);
    assert.deepEqual(push.checks, expected);
    assert.equal(pr.summary, "");
    if (pushSummary) {
      assert.match(push.summary, pushSummary);
    } else {
      assert.equal(push.summary, "");
    }
  });
}

test("renaming a source file into docs still selects the original build input", (t) => {
  const repo = fixture(t);
  repo.write("docs/index.md");
  repo.git("mv", "src/App.tsx", "docs/example.md");
  const head = repo.commit();
  for (const event of ["pull_request", "push"]) {
    assert.deepEqual(repo.compare(event, repo.base, head).checks, ["beta", "frontend"]);
  }
});

test("a main push compares the entire range of commits", (t) => {
  const repo = fixture(t);
  repo.write("src/App.tsx");
  repo.commit();
  repo.write("docs/guide.md");
  const head = repo.commit();
  assert.deepEqual(repo.compare("push", repo.base, head).checks, ["beta", "frontend"]);
});

test("a diverged PR compares only changes made since its merge base", (t) => {
  const repo = fixture(t);
  repo.write("src/App.tsx");
  const main = repo.commit();
  repo.git("checkout", "--detach", repo.base);
  repo.write("docs/guide.md");
  const head = repo.commit();
  assert.deepEqual(repo.compare("pull_request", main, head).checks, []);
});

test("unknown paths select all checks alongside otherwise known changes", (t) => {
  const repo = fixture(t);
  repo.write("new-bundle-input.toml");
  repo.write("docs/guide.md");
  const head = repo.commit();
  for (const event of ["pull_request", "push"]) {
    assert.deepEqual(repo.compare(event, repo.base, head).checks, all);
  }
});

test("unavailable comparisons fall back to all checks and report a warning", (t) => {
  const repo = fixture(t);
  for (const event of ["pull_request", "push"]) {
    for (const before of ["", "0".repeat(40), "a".repeat(40)]) {
      const { checks, warning } = repo.compare(event, before, repo.base);
      assert.deepEqual(checks, all);
      assert.match(warning, /Could not reliably compare changes/);
    }
  }
});
