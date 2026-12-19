import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";

const workflow = fs.readFileSync(new URL("../../.github/workflows/changes.yml", import.meta.url), "utf8")
  .replaceAll("\r\n", "\n");
const step = workflow.split("        id: range\n")[1]?.split("\n      - ")[0];
const command = step?.split("        run: |\n")[1];

test("Storybook paths select frontend checks and are excluded from unknown paths", () => {
  function globs(filter) {
    const rules = workflow.split(`            ${filter}:\n`)[1]?.split(/\n {0,12}\S/)[0];
    assert.ok(rules, `Missing ${filter} rules in changes.yml`);
    return Array.from(rules.matchAll(/- '([^']+)'/g), match => match[1]);
  }
  const frontend = globs("frontend").filter(rule => !rule.startsWith("!"));
  const excluded = globs("unknown").filter(rule => rule.startsWith("!")).map(rule => rule.slice(1));
  for (const file of [".storybook/main.ts", ".storybook/snapshots/darwin/example.png",
    "stories/Example.stories.tsx", "stories/components/Example.stories.tsx"]) {
    assert.ok(frontend.some(pattern => path.posix.matchesGlob(file, pattern)), `frontend should include ${file}`);
    assert.ok(excluded.some(pattern => path.posix.matchesGlob(file, pattern)), `unknown should exclude ${file}`);
  }
});

function gitFixture(t) {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), "mash-ci-range-"));
  t.after(() => fs.rmSync(cwd, { force: true, recursive: true }));
  const git = (...args) => execFileSync("git", args, { cwd, encoding: "utf8", stdio: "pipe" }).trim();
  const commit = (file) => {
    fs.writeFileSync(path.join(cwd, file), `${file}\n`);
    git("add", "--all");
    git("-c", "user.name=Mash CI test", "-c", "user.email=mash-ci-test@example.invalid",
      "commit", "--no-gpg-sign", "-qm", "Test changes");
    return git("rev-parse", "HEAD");
  };
  git("init", "--quiet", "--initial-branch=main");
  const base = commit("initial");
  const output = path.join(cwd, ".git", "range-output");

  function range(event, before, after) {
    assert.ok(command, "The workflow's comparison step has a Bash command");
    fs.writeFileSync(output, "");
    const result = spawnSync("bash", ["-e", "-o", "pipefail", "-c", command], {
      cwd,
      env: { ...process.env, EVENT_NAME: event, BEFORE_SHA: before, AFTER_SHA: after, GITHUB_OUTPUT: output },
      encoding: "utf8",
    });
    assert.ifError(result.error);
    return { status: result.status, output: fs.readFileSync(output, "utf8") };
  }

  return { base, git, commit, range };
}

test("push comparison starts at the event's before commit across a multi-commit push", {
  skip: process.platform === "win32",
}, (t) => {
  const repo = gitFixture(t);
  repo.commit("application");
  const head = repo.commit("docs");
  assert.deepEqual(repo.range("push", repo.base, head), { status: 0, output: `base=${repo.base}\n` });
});

test("PR comparison starts at the shared ancestor when the base branch has advanced", {
  skip: process.platform === "win32",
}, (t) => {
  const repo = gitFixture(t);
  const updatedBase = repo.commit("main-change");
  repo.git("checkout", "--detach", repo.base);
  const head = repo.commit("pr-change");
  assert.deepEqual(repo.range("pull_request", updatedBase, head), { status: 0, output: `base=${repo.base}\n` });
});

test("unavailable input or a checkout on the wrong commit cannot produce a filter range", {
  skip: process.platform === "win32",
}, (t) => {
  const repo = gitFixture(t);
  const head = repo.commit("head");
  for (const event of ["push", "pull_request"]) {
    for (const [before, after] of [["", head], ["0".repeat(40), head], ["a".repeat(40), head], [repo.base, repo.base]]) {
      const result = repo.range(event, before, after);
      assert.notEqual(result.status, 0);
      assert.equal(result.output, "");
    }
  }
});
