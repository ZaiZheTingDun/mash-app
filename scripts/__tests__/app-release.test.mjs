import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { execFileSync, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { createHash } from "node:crypto";
import test from "node:test";
import {
  assemble,
  codeDigest,
  createPlan,
  planDigest,
  prepareSource,
  promoteRelease,
  publishGithub,
  publishTags,
  recordPlatform,
  releaseNotes,
  summary,
  syncMetadata,
  uploadRelease,
  validatePlan,
} from "../shared/app-release.mjs";
import { digest, platforms } from "../shared/release-artifacts.mjs";
import { pruneGithubBetaReleases } from "../shared/app-release/github.mjs";
import { pruneBetaR2Releases } from "../shared/app-release/publish.mjs";


function createReleaseFixture(t) {
  const previous = process.cwd();
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), "mash app release 中文 "));
  const root = path.join(directory, "repo");
  fs.mkdirSync(root);
  process.chdir(root);
  t.after(() => {
    process.chdir(previous);
    fs.rmSync(directory, { recursive: true, force: true });
  });
  const write = (file, value) => {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, value);
  };
  const git = (...args) =>
    execFileSync("git", args, {
      encoding: "utf8",
      stdio: "pipe",
      windowsHide: true,
    }).trim();
  git("init", "--quiet");
  git("config", "user.name", "Release Test");
  git("config", "user.email", "test@example.invalid");
  git("config", "commit.gpgsign", "false");
  git("config", "tag.gpgsign", "false");
  const candidate = path.join(directory, "candidate");
  fs.mkdirSync(candidate);
  const manifest = {
    platforms: Object.fromEntries(
      platforms.map((platform) => [
        platform,
        {
          runtimeVersion: "1.0.0",
          runtimeUrl: `https://example.invalid/mash/runtime/${platform}.zip`,
          runtimeSha256: createHash("sha256").update(`runtime ${platform}`).digest("hex"),
        },
      ]),
    ),
  };
  write(".gitattributes", fs.readFileSync(new URL("../../.gitattributes", import.meta.url), "utf8"));
  write(".gitignore", "src-tauri/target/\nsidecar/cv-code/dist/\nsidecar/cv-runtime/dist/\n");
  write(
    "versions.toml",
    '[app]\nversion = "1.0.0"\n[mash_cv.runtime]\nwindows-x86_64 = "1.0.0"\ndarwin-aarch64 = "1.0.0"\n',
  );
  write("src-tauri/resources/runtime-manifest.json", JSON.stringify(manifest));
  write(
    "src-tauri/tauri.conf.json",
    JSON.stringify({
      version: "1.0.0",
      productName: "Mash",
      identifier: "com.xiaotongx.mash",
      plugins: { updater: { pubkey: "mac-public-key" } },
    }),
  );
  write(
    "src-tauri/tauri.windows.conf.json",
    JSON.stringify({ plugins: { updater: { pubkey: "windows-public-key" } } }),
  );
  write("src-tauri/Cargo.toml", '[package]\nname = "mash"\nversion = "1.0.0"\n');
  write("src-tauri/Cargo.lock", '[[package]]\nname = "mash"\nversion = "1.0.0"\n');
  write("sidecar/cv-code/mash_cv/cv.py", "# original\n");
  write("sidecar/cv-runtime/runtime_launcher.py", "# launcher\n");
  write("sidecar/cv-code/tests/test_cv.py", "# tests\n");
  write("CHANGELOG.md", "# Changelog\n\n## 未发布\n\n- Feature\n\n## v1.0.0 - 2026-10-15\n\n- Previous release\n");
  const commit = () => {
    git("add", ".");
    git("commit", "--quiet", "-m", "fixture");
    git("update-ref", "refs/remotes/origin/main", "HEAD");
  };
  commit();
  git("tag", "v1.0.0");
  for (const platform of platforms) {
    git("tag", `cv-runtime/${platform}/1.0.0`);
  }
  write("app.txt", "feature\n");
  commit();
  const source = git("rev-parse", "HEAD");
  const options = {
    ref: "HEAD",
    appVersion: "1.1.0",
    branch: "main",
    baseUrl: "https://example.invalid",
    prefix: "mash",
    toolingSha: source,
    createdAt: "2026-10-16T10:00:00.000Z",
  };
  const env = { RELEASE_BASE_URL: options.baseUrl, R2_PREFIX: options.prefix };
  const plan = (extra) => createPlan({ ...options, ...extra });
  const prepare = (selected) => {
    const selectedPlan = selected || plan();
    if (!fs.existsSync(path.join(candidate, selectedPlan.code.artifact))) {
      write(path.join(candidate, selectedPlan.code.artifact), "bundled code ZIP");
    }
    fs.writeFileSync(path.join(candidate, "release-plan.json"), JSON.stringify(selectedPlan));
    return prepareSource(selectedPlan, candidate);
  };
  const build = (prepared) => {
    const builds = path.join(directory, "builds");
    const { productName, appVersion } = prepared.plan;
    for (const platform of platforms) {
      const bundle = "src-tauri/target/release/bundle";
      const updater =
        platform === "windows-x86_64"
          ? `${bundle}/nsis/${productName}_${appVersion}_x64-setup.exe`
          : `${bundle}/macos/${productName}.app.tar.gz`;
      write(updater, `tested updater ${platform}`);
      write(`${updater}.sig`, `signature ${platform}`);
      if (platform === "darwin-aarch64") {
        write(`${bundle}/dmg/${productName}_${appVersion}_aarch64.dmg`, "tested DMG");
      }
      const report = {
        platform,
        status: "passed",
        sourceSha: prepared.plan.sourceSha,
        codeSha256: prepared.code.sha256,
        runtimeSha256: prepared.plan.runtimes[platform].runtimeSha256,
      };
      const reportFile = path.join(directory, `${platform}.json`);
      write(reportFile, JSON.stringify(report));
      recordPlatform(prepared, platform, path.join(builds, platform), reportFile);
    }
    return builds;
  };
  const assembled = (plan) => {
    const prepared = prepare(plan);
    const builds = build(prepared);
    return assemble(prepared, builds, candidate, () => {});
  };
  return {
    directory,
    root,
    candidate,
    git,
    write,
    commit,
    source,
    manifest,
    options,
    env,
    plan,
    prepare,
    build,
    assembled,
  };
}

test("release notes select the target section before unreleased entries and reject an empty section", () => {
  assert.equal(releaseNotes("## 未发布\n\n## v1.0.0 - 2026-10-15\n\n- Old", "1.1.0"), "");
  assert.equal(
    releaseNotes(
      "## 未发布\n\n- Future\n\n## v1.1.0 - 2026-10-16\n\n- Release\n\n## v1.0.0 - 2026-10-15\n\n- Old",
      "1.1.0",
    ),
    "- Release",
  );
});

test("planning is read-only, pins the chosen ref, and ignores a newer unrelated CV release", (t) => {
  const release = createReleaseFixture(t);
  const before = release.git("status", "--porcelain");
  release.git("tag", "cv-code/9.0.0");
  const plan = release.plan();
  assert.equal(plan.ready, true, plan.blockers.join("; "));
  assert.equal(plan.sourceSha, release.source);
  assert.equal(release.git("status", "--porcelain"), before);
  assert.match(summary(plan), /READY/);
  release.write("app.txt", "newer main\n");
  release.commit();
  assert.deepEqual(release.plan({ ref: release.source }), plan);
  assert.doesNotThrow(() => validatePlan(plan, release.env));
});

test("code changes follow the app without requiring a CV release or code tag", t => {
  const release = createReleaseFixture(t);
  const previous = codeDigest("HEAD");
  release.write("sidecar/cv-code/mash_cv/cv.py", "# changed code\n");
  release.commit();
  const plan = release.plan();
  assert.equal(plan.ready, true, plan.blockers.join("; "));
  assert.notEqual(plan.code.sourceDigest, previous);
  assert.equal(plan.code.artifact, "mash-cv-code-v1.1.0.zip");
});

test("runtime source and build edits reuse the pinned artifacts pending compatibility checks", (t) => {
  const release = createReleaseFixture(t);
  for (const file of [
    "sidecar/cv-runtime/runtime_launcher.py",
    "sidecar/cv-runtime/models/model.onnx",
    "sidecar/cv-runtime/build_runtime.py",
    "sidecar/cv-runtime/poetry.lock",
    "sidecar/cv-runtime/pyproject.toml",
    "scripts/windows/build-cv.ps1",
    "scripts/macos/build-cv.sh",
  ]) {
    release.write(file, "changed runtime source input");
  }
  release.commit();
  const plan = release.plan();
  assert.equal(plan.ready, true, plan.blockers.join("; "));
  assert.deepEqual(plan.runtimes, release.manifest.platforms);
  assert.doesNotThrow(() => validatePlan(plan, release.env));
});

test("runtime directory moves and missing historical tags do not block an app release", (t) => {
  const release = createReleaseFixture(t);
  fs.renameSync("sidecar/cv-runtime", "sidecar/old-runtime-location");
  release.commit();
  for (const platform of platforms) {
    release.git("tag", "-d", `cv-runtime/${platform}/1.0.0`);
  }
  const plan = release.plan();
  assert.equal(plan.ready, true, plan.blockers.join("; "));
  assert.deepEqual(plan.runtimes, release.manifest.platforms);
});

test("bad runtime metadata, conflicting tags, versions and outside refs fail closed", (t) => {
  const release = createReleaseFixture(t);
  assert.equal(release.plan({ appVersion: "1.0.0" }).ready, false);
  const manifest = structuredClone(release.manifest);
  manifest.platforms["windows-x86_64"].runtimeSha256 = "0".repeat(64);
  release.write("src-tauri/resources/runtime-manifest.json", JSON.stringify(manifest));
  release.commit();
  assert.equal(release.plan().ready, false);
  release.git("tag", "v1.1.0");
  assert.match(release.plan().blockers.join(";"), /already exists/);
  release.write("unreviewed.txt", "unreviewed");
  release.git("add", ".");
  release.git("commit", "--quiet", "-m", "unreviewed");
  assert.throws(() => release.plan(), /merge-base/);
});

test("execution rejects edited plans, destination changes and newer releases but permits main advancing", (t) => {
  const release = createReleaseFixture(t);
  const plan = release.plan();
  assert.throws(() => validatePlan({ ...plan, ready: false }, release.env), /blocked/);
  assert.throws(() => validatePlan({ ...plan, sourceSha: "0".repeat(40) }, release.env));
  assert.throws(() => validatePlan({ ...plan, publicKeys: {} }, release.env), /plan changed/);
  assert.throws(() => validatePlan(plan, { ...release.env, R2_PREFIX: "other" }), /destination/);
  release.git("tag", "v2.0.0");
  assert.throws(() => validatePlan(plan, release.env), /Newer app tag/);
});

test("stable release planning emits pinned job outputs and fails immediately for a blocked plan", (t) => {
  const release = createReleaseFixture(t);
  const planFile = path.join(release.directory, "plan.json");
  const outputs = path.join(release.directory, "outputs.txt");
  const summaryFile = path.join(release.directory, "summary.md");
  const env = {
    ...process.env,
    ...release.env,
    RELEASE_CHANNEL: "stable",
    SOURCE_REF: release.source,
    APP_VERSION: "1.1.0",
    DEFAULT_BRANCH: "main",
    GITHUB_SHA: release.source,
    GITHUB_OUTPUT: outputs,
    GITHUB_STEP_SUMMARY: summaryFile,
  };
  const command = [fileURLToPath(new URL("../shared/app-release.mjs", import.meta.url)), "plan", planFile];
  execFileSync(process.execPath, command, { env, stdio: "pipe", windowsHide: true });
  const plan = JSON.parse(fs.readFileSync(planFile, "utf8"));
  assert.equal(plan.ready, true);
  assert.equal(plan.sourceSha, release.source);
  assert.equal(fs.readFileSync(outputs, "utf8"),
    `ready=true\nsource_sha=${release.source}\ntooling_sha=${release.source}\napp_version=1.1.0\n`);
  assert.match(fs.readFileSync(summaryFile, "utf8"), /validate bundled code against each pinned native runtime/);
  assert.equal(release.git("status", "--porcelain"), "");

  release.write("CHANGELOG.md", "# Changelog\n\n## v1.0.0 - 2026-10-15\n\n- Old release\n");
  release.commit();
  const blocked = spawnSync(process.execPath, command, {
    env: { ...env, SOURCE_REF: release.git("rev-parse", "HEAD") },
    encoding: "utf8",
    windowsHide: true,
  });
  assert.ifError(blocked.error);
  assert.equal(blocked.status, 1);
  assert.match(blocked.stderr, /Release plan is blocked:.*CHANGELOG.md/);
  assert.equal(JSON.parse(fs.readFileSync(planFile, "utf8")).ready, false);
  assert.match(fs.readFileSync(summaryFile, "utf8"), /BLOCKED/);
});

test("Beta skips documentation-only pushes and keeps mixed or unverified pushes eligible", {
  skip: process.platform === "win32",
}, t => {
  const release = createReleaseFixture(t);
  const workflow = fs.readFileSync(new URL("../../.github/workflows/app-release.yml", import.meta.url), "utf8");
  const step = workflow.split("        id: beta_changes\n")[1].split("\n      - ")[0];
  const command = step.split("        run: |\n")[1];
  const output = path.join(release.directory, "github-output");
  const summaryFile = path.join(release.directory, "github-summary");
  const checkPush = before => {
    fs.writeFileSync(output, "");
    const result = spawnSync("/bin/bash", ["-e", "-c", command], {
      env: {
        ...process.env,
        BEFORE_SHA: before,
        AFTER_SHA: release.git("rev-parse", "HEAD"),
        GITHUB_OUTPUT: output,
        GITHUB_STEP_SUMMARY: summaryFile,
      },
      encoding: "utf8",
    });
    assert.ifError(result.error);
    assert.equal(result.status, 0, result.stderr);
    return { output: fs.readFileSync(output, "utf8"), stdout: result.stdout };
  };

  const before = release.git("rev-parse", "HEAD");
  release.write("CHANGELOG.md", "Updated notes\n");
  release.write("src/AGENTS.md", "Updated instructions\n");
  release.write("docs/diagram.png", "documentation image");
  release.write("README.mdx", "New guide\n");
  release.commit();
  assert.equal(checkPush(before).output, "docs_only=true\n");

  release.write("src/feature.ts", "export const feature = true;\n");
  release.commit();
  assert.equal(checkPush(before).output, "");

  const beforeMove = release.git("rev-parse", "HEAD");
  fs.renameSync("src/feature.ts", "docs/example.ts");
  release.commit();
  assert.equal(checkPush(beforeMove).output, "");

  const unverified = checkPush("0".repeat(40));
  assert.equal(unverified.output, "");
  assert.match(unverified.stdout, /::warning::Could not compare the push commits/);
});

test("a Beta run uses its source and build number, with a separate app identity and update feed", (t) => {
  const release = createReleaseFixture(t);
  const changelog = "# Changelog\n\n## 未发布\n\n## v1.0.0 - 2026-10-15\n\n- Old release\n";
  release.write("CHANGELOG.md", changelog);
  release.commit();
  release.git("tag", "v2.0.0");
  const sourceSha = release.git("rev-parse", "HEAD");
  const planFile = path.join(release.directory, "beta-plan.json");
  const env = { ...release.env, RELEASE_CHANNEL: "beta" };
  execFileSync(process.execPath, [fileURLToPath(new URL("../shared/app-release.mjs", import.meta.url)), "plan", planFile], {
    env: { ...env, SOURCE_REF: sourceSha, GITHUB_SHA: sourceSha, DEFAULT_BRANCH: "main", GITHUB_RUN_NUMBER: "12" },
    stdio: "pipe",
  });
  const plan = JSON.parse(fs.readFileSync(planFile, "utf8"));
  assert.equal(plan.sourceSha, sourceSha);
  assert.equal(plan.appVersion, "1.0.0-beta.12");
  assert.equal(plan.channel, "beta");
  assert.doesNotThrow(() => validatePlan(plan, env));
  assert.throws(() => validatePlan(plan, release.env), /destination changed/);

  const receipt = release.assembled(plan);
  const betaConfig = JSON.parse(fs.readFileSync("src-tauri/tauri.beta.conf.json", "utf8"));
  assert.deepEqual(betaConfig, {
    identifier: "com.xiaotongx.mash.beta",
    productName: "Mash Beta",
    mainBinaryName: "mash-beta",
    bundle: {
      icon: [
        "icons/beta/32x32.png",
        "icons/beta/128x128.png",
        "icons/beta/128x128@2x.png",
        "icons/beta/icon.icns",
        "icons/beta/icon.ico",
      ],
      windows: { nsis: { installerIcon: "icons/beta/icon.ico", uninstallerIcon: "icons/beta/icon.ico" } },
    },
    plugins: { updater: { endpoints: ["https://example.invalid/mash/releases/beta/latest.json"] } },
  });
  for (const icon of betaConfig.bundle.icon) {
    assert.ok(fs.statSync(new URL(`../../src-tauri/${icon}`, import.meta.url)).size > 0, icon);
  }
  assert.match(fs.readFileSync("src-tauri/Cargo.lock", "utf8"), /version = "1\.0\.0-beta\.12"/);
  assert.equal(fs.readFileSync("CHANGELOG.md", "utf8"), changelog);
  assert.throws(() => syncMetadata(receipt), /release snapshot/);

  const remote = path.join(release.directory, "remote.git");
  release.git("init", "--bare", "--quiet", remote);
  release.git("remote", "add", "origin", remote);
  publishTags(receipt);
  assert.equal(release.git("rev-parse", "beta/v1.0.0-beta.12"), receipt.releaseSha);
  assert.equal(release.git("tag", "--list", "v1.0.0-beta.12"), "");
  release.git("checkout", "--detach", sourceSha);
  const retry = release.plan({ ref: sourceSha, toolingSha: sourceSha, betaBuildNumber: "12", createdAt: undefined });
  assert.deepEqual(retry, plan);
  assert.equal(release.prepare(retry).releaseSha, receipt.releaseSha);
});

test("joint preparation embeds the tested CV bytes and makes a deterministic, fetchable release commit", (t) => {
  const release = createReleaseFixture(t);
  release.write("sidecar/cv-code/mash_cv/cv.py", "# changed CV\n");
  release.commit();
  const plan = release.plan();
  assert.equal(plan.ready, true);
  const prepared = release.prepare(plan);
  assert.equal(prepared.planSha256, planDigest(plan));
  assert.equal(prepared.manifest.mashCvCodeVersion, undefined);
  assert.equal(prepared.code.sha256, digest(path.join(release.candidate, plan.code.artifact)));
  for (const platform of platforms) {
    assert.equal(prepared.manifest.platforms[platform].codeSha256, undefined);
  }
  assert.equal(release.git("rev-parse", "HEAD"), prepared.releaseSha);
  assert.equal(release.git("rev-parse", "HEAD^"), plan.sourceSha);
  assert.match(fs.readFileSync("CHANGELOG.md", "utf8"), /v1.1.0 - 2026-10-16/);
  assert.equal(release.git("status", "--porcelain"), "");
  release.git(
    "fetch",
    path.join(release.candidate, "source.bundle"),
    "refs/heads/release-candidate",
  );
  assert.equal(release.git("rev-parse", "FETCH_HEAD"), prepared.releaseSha);
  release.git("branch", "planned-source", plan.sourceSha);
  const consumer = path.join(release.directory, "shallow consumer");
  release.git(
    "clone",
    "--quiet",
    "--no-local",
    "--depth",
    "1",
    "--branch",
    "planned-source",
    release.root,
    consumer,
  );
  release.git(
    "-C",
    consumer,
    "fetch",
    path.join(release.candidate, "source.bundle"),
    "refs/heads/release-candidate",
  );
  assert.equal(release.git("-C", consumer, "rev-parse", "FETCH_HEAD"), prepared.releaseSha);
  release.git("checkout", "--detach", plan.sourceSha);
  assert.equal(release.prepare(plan).releaseSha, prepared.releaseSha);
});

test("macOS packaging selects system xattr ahead of Poetry's Python command", {
  skip: process.platform !== "darwin" || process.arch !== "arm64",
}, t => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "mash-xattr-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const tools = path.join(root, "tools");
  const bundle = path.join(root, "Test.app");
  fs.mkdirSync(tools);
  fs.mkdirSync(bundle);
  fs.writeFileSync(path.join(tools, "xattr"), "#!/bin/bash\necho 'Python xattr selected' >&2\nexit 64\n", { mode: 0o755 });
  fs.writeFileSync(path.join(tools, "pnpm"), '#!/bin/bash\nexec xattr -crs "$XATTR_TEST_BUNDLE"\n', { mode: 0o755 });
  const workflow = fs.readFileSync(new URL("../../.github/workflows/app-release.yml", import.meta.url), "utf8");
  const step = workflow.split("      - name: Build signed macOS updater and DMG\n")[1]
    .split("\n      - name: ")[0];
  const command = step.split("        run: |\n")[1].split("\n")
    .map(line => line.slice(10)).join("\n");
  const result = spawnSync("/bin/bash", ["-e", "-c", command], {
    env: { ...process.env, PATH: `${tools}:${process.env.PATH}`, XATTR_TEST_BUNDLE: bundle },
    encoding: "utf8",
  });
  assert.ifError(result.error);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /\/usr\/bin\/xattr/);
});

test("Windows checkout preserves the exact prepared runtime manifest bytes", t => {
  const release = createReleaseFixture(t);
  const manifest = "src-tauri/resources/runtime-manifest.json";
  release.write(manifest, `${JSON.stringify(release.manifest, null, 2)}\n`);
  release.commit();
  const prepared = release.prepare();
  release.git("config", "core.autocrlf", "true");
  fs.unlinkSync(manifest);
  release.git("checkout-index", "--force", "--", manifest);
  assert.equal(digest(manifest), prepared.manifestSha256);
  assert.doesNotThrow(() => release.build(prepared));
});

test("assembly rejects tampered internal bundled-code candidates", t => {
  const release = createReleaseFixture(t);
  const prepared = release.prepare();
  const builds = release.build(prepared);
  fs.writeFileSync(path.join(release.candidate, prepared.code.artifact), "tampered");
  assert.throws(() => assemble(prepared, builds, release.candidate, () => {}), /Candidate file changed/);
});

test("assembly requires both matching native builds, embedded manifest, files and signatures", (t) => {
  const release = createReleaseFixture(t);
  const prepared = release.prepare();
  const builds = release.build(prepared);
  const keys = [];
  const receipt = assemble(prepared, builds, release.candidate, (_file, _sig, key) =>
    keys.push(key),
  );
  assert.deepEqual(keys, ["windows-public-key", "mac-public-key"]);
  assert.equal(receipt.builds.length, 2);
  // The assembled candidate is self-contained, so publish can verify it again without rebuilding.
  assert.deepEqual(
    assemble(prepared, release.candidate, release.candidate, () => {}),
    receipt,
  );
  assert.throws(
    () =>
      assemble(prepared, builds, release.candidate, () => {
        throw new Error("invalid signature");
      }),
    /invalid signature/,
  );
  fs.writeFileSync(path.join(builds, "windows-x86_64", "Mash_1.1.0_x64-setup.exe"), "tampered");
  assert.throws(
    () => assemble(prepared, builds, release.candidate, () => {}),
    /Candidate file changed/,
  );
  fs.rmSync(path.join(builds, "darwin-aarch64"), { recursive: true });
  assert.throws(() => assemble(prepared, builds, release.candidate, () => {}));
});

test("compatibility reports and build checkout cannot be substituted", (t) => {
  const release = createReleaseFixture(t);
  const prepared = release.prepare();
  const builds = release.build(prepared);
  const file = path.join(builds, "darwin-aarch64", "platform.json");
  const receipt = JSON.parse(fs.readFileSync(file));
  for (const mismatch of [
    { status: "failed" },
    { codeSha256: "0".repeat(64) },
    { runtimeSha256: "0".repeat(64) },
  ]) {
    fs.writeFileSync(file, JSON.stringify({
      ...receipt,
      compatibility: { ...receipt.compatibility, ...mismatch },
    }));
    assert.throws(() => assemble(prepared, builds, release.candidate, () => {}), /compatibility/);
  }
  release.git("checkout", "--detach", prepared.plan.sourceSha);
  assert.throws(() => release.build(prepared), /Build source/);
});

function fakeStore() {
  const objects = new Map();
  const calls = [];
  let serial = 0;
  const seed = (key, bytes, metadata = {}) =>
    objects.set(key, {
      bytes: Buffer.from(bytes),
      etag: `"${++serial}"`,
      metadata,
    });
  const aws = (args) => {
    const key = args[args.indexOf("--key") + 1];
    calls.push({ operation: args[1], key, args });
    if (args[1] === "list-objects-v2") {
      const prefix = args[args.indexOf("--prefix") + 1];
      return JSON.stringify({ Contents: [...objects.keys()].filter(key => key.startsWith(prefix)).map(Key => ({ Key })) });
    }
    if (args[1] === "delete-object") {
      objects.delete(key);
      return "";
    }
    const object = objects.get(key);
    if (args[1] === "head-object") {
      if (!object) {
        throw new Error("NoSuchKey (404)");
      }
      return JSON.stringify({ ETag: object.etag, Metadata: object.metadata });
    }
    if (args[1] === "get-object") {
      if (!object) {
        throw new Error("NoSuchKey (404)");
      }
      fs.writeFileSync(args.at(-1), object.bytes);
      return JSON.stringify({ ETag: object.etag });
    }
    if (args.includes("--if-none-match") && object) {
      throw new Error("PreconditionFailed (412)");
    }
    if (args.includes("--if-match") && args[args.indexOf("--if-match") + 1] !== object?.etag) {
      throw new Error("PreconditionFailed (412)");
    }
    seed(
      key,
      fs.readFileSync(args[args.indexOf("--body") + 1]),
      args.includes("--metadata") ? JSON.parse(args[args.indexOf("--metadata") + 1]) : {},
    );
    return "{}";
  };
  return { objects, calls, aws, seed };
}

test("Beta publication retains the three newest complete R2 versions after the feed switches", async (t) => {
  const release = createReleaseFixture(t);
  const receipt = release.assembled(release.plan({ betaBuildNumber: "12" }));
  const store = fakeStore();
  for (const [platform, runtime] of Object.entries(receipt.plan.runtimes)) {
    store.seed(new URL(runtime.runtimeUrl).pathname.slice(1), `runtime ${platform}`);
  }
  const feed = "mash/releases/beta/latest.json";
  const versions = "mash/releases/beta/versions/";
  const stable = "mash/releases/stable/latest.json";
  const downloads = "mash/downloads/latest/Mash_x64-setup.exe";
  store.seed(stable, "stable manifest");
  store.seed(downloads, "stable installer");
  const previous = JSON.stringify({ version: "1.0.0-beta.10", platforms: {} });
  store.seed(feed, previous);
  const seedVersion = (version, complete) => {
    store.seed(`${versions}v${version}/windows-x86_64/installer.exe`, "old installer");
    if (complete) store.seed(`${versions}v${version}/latest.json`, JSON.stringify({ version }));
  };
  seedVersion("1.0.0-beta.10", true);
  seedVersion("1.0.0-beta.9", true);
  seedVersion("1.0.0-beta.8", true);
  seedVersion("1.0.0-beta.11", false);
  seedVersion("1.0.0", true);

  await uploadRelease(receipt, release.candidate, store.aws);
  await assert.rejects(promoteRelease(receipt, release.candidate, (args) => {
    const key = args[args.indexOf("--key") + 1];
    if (args[1] === "put-object" && key === feed) throw new Error("feed write failed");
    return store.aws(args);
  }, () => {}), /feed write failed/);
  assert.equal(store.objects.get(feed).bytes.toString(), previous);
  assert.ok(!store.calls.some(({ operation }) => operation === "delete-object"));

  const promote = () => promoteRelease(receipt, release.candidate, store.aws, () => {});
  const prune = (aws = store.aws) => pruneBetaR2Releases(receipt.plan, aws);
  await promote();
  assert.equal(JSON.parse(store.objects.get(feed).bytes).version, "1.0.0-beta.12");
  assert.ok(!store.calls.some(({ operation }) => operation === "delete-object"));

  const expiredInstaller = `${versions}v1.0.0-beta.8/windows-x86_64/installer.exe`;
  assert.throws(() => prune((args) => {
    if (args[1] === "delete-object" && args.at(-1) === expiredInstaller) throw new Error("R2 delete interrupted");
    return store.aws(args);
  }), /R2 delete interrupted/);
  assert.equal(JSON.parse(store.objects.get(feed).bytes).version, "1.0.0-beta.12");
  assert.ok(!store.objects.has(`${versions}v1.0.0-beta.8/latest.json`));

  prune();
  prune();
  const changed = store.calls.filter(({ operation }) => ["put-object", "delete-object"].includes(operation));
  assert.ok(changed.every(({ key }) => key === feed || key.startsWith(versions)));
  const published = JSON.parse(store.objects.get(feed).bytes);
  assert.deepEqual(Object.keys(published.platforms), platforms);
  for (const { url } of Object.values(published.platforms)) {
    assert.match(url, /Mash%20Beta/);
    assert.ok(store.objects.has(decodeURIComponent(new URL(url).pathname.slice(1))));
  }
  assert.deepEqual(new Set([...store.objects.keys()].filter(key => key.startsWith(versions))
    .map(key => key.slice(versions.length).split("/")[0])), new Set([
    "v1.0.0-beta.9", "v1.0.0-beta.10", "v1.0.0-beta.12", "v1.0.0",
  ]));

  store.seed(feed, JSON.stringify({ version: "1.0.0-beta.13", platforms: {} }));
  await assert.rejects(uploadRelease(receipt, release.candidate, store.aws), /superseded/);
  await assert.rejects(promote(), /newer release/);
  assert.equal(JSON.parse(store.objects.get(feed).bytes).version, "1.0.0-beta.13");
});

test("uploads verify runtime and immutable artifact bytes through R2 without public downloads", async (t) => {
  const release = createReleaseFixture(t);
  const receipt = release.assembled();
  const store = fakeStore();
  for (const [platform, runtime] of Object.entries(receipt.plan.runtimes)) {
    store.seed(new URL(runtime.runtimeUrl).pathname.slice(1), `runtime ${platform}`);
  }
  t.mock.method(globalThis, "fetch", async () => assert.fail("Publishing must use the R2 API"));
  await uploadRelease(receipt, release.candidate, store.aws);
  await uploadRelease(receipt, release.candidate, store.aws);
  assert.equal(
    store.calls.some((call) => /releases\/(stable|windows-stable)\//.test(call.key)),
    false,
  );
  for (const build of receipt.builds) {
    for (const file of build.files) {
      const key = `mash/releases/versions/v1.1.0/${build.platform}/${file.name}`;
      assert.ok(store.calls.some(call => call.operation === "get-object" && call.key === key));
    }
  }
  const runtime = receipt.plan.runtimes["windows-x86_64"];
  store.seed(new URL(runtime.runtimeUrl).pathname.slice(1), "wrong runtime bytes");
  await assert.rejects(
    uploadRelease(receipt, release.candidate, store.aws),
    /R2 object SHA-256 mismatch/,
  );
});

test("stable promotion retains ten R2 versions across updater files and direct installers", async t => {
  const release = createReleaseFixture(t);
  const receipt = release.assembled(release.plan({ prefix: "custom/mash" }));
  const { prefix } = receipt.plan;
  const store = fakeStore();
  const versionPrefix = `${prefix}/releases/versions/`;
  const installerPrefix = `${prefix}/downloads/versions/`;
  const versions = Array.from({ length: 11 }, (_, i) => `1.0.${i + 1}`);
  const history = new Map(versions.map(version => {
    const keys = [
      `${installerPrefix}Mash_${version}_aarch64.dmg`,
      `${installerPrefix}Mash_${version}_x64-setup.exe`,
    ];
    // Historical standalone installer uploads can lack an updater manifest.
    if (version !== "1.0.7") keys.push(
      `${versionPrefix}v${version}/latest.json`,
      `${versionPrefix}v${version}/release.json`,
      `${versionPrefix}v${version}/darwin-aarch64/Mash.app.tar.gz`,
      `${versionPrefix}v${version}/darwin-aarch64/Mash.app.tar.gz.sig`,
    );
    for (const key of keys) store.seed(key, "historical file");
    return [version, keys];
  }));
  const expiredArmInstaller = `${installerPrefix}Mash_1.0.2_arm64-setup.exe`;
  const abandoned = `${versionPrefix}v1.0.12/windows-x86_64/partial.exe`;
  store.seed(expiredArmInstaller, "old Arm installer");
  store.seed(abandoned, "unpublished file");
  const protectedKeys = [
    `${prefix}/releases/beta/versions/v1.0.1-beta.1/latest.json`,
    `${prefix}/runtime/mash-cv/runtime/old.zip`,
    `${prefix}/downloads/latest/Mash_x64.dmg`,
    `${installerPrefix}Other_1.0.1_x64-setup.exe`,
    `${installerPrefix}Mash_1.0.1-beta.1_aarch64.dmg`,
    `${versionPrefix}v1.2.0/release.json`,
    `mash/releases/versions/v1.0.1/latest.json`,
  ];
  for (const key of protectedKeys) store.seed(key, "protected file");
  for (const [platform, runtime] of Object.entries(receipt.plan.runtimes)) {
    store.seed(new URL(runtime.runtimeUrl).pathname.slice(1), `runtime ${platform}`);
  }
  await uploadRelease(receipt, release.candidate, store.aws);
  const promote = (aws = store.aws) => promoteRelease(receipt, release.candidate, aws, () => {});
  await assert.rejects(promote(args => {
    if (args[1] === "get-object" && args.includes(`${prefix}/downloads/latest/Mash_aarch64.dmg`)) {
      throw new Error("installer verification failed");
    }
    return store.aws(args);
  }), /installer verification failed/);
  assert.ok(!store.calls.some(({ operation }) => operation === "delete-object"));

  const warn = t.mock.method(console, "warn", () => {});
  await promote(args => {
    if (args[1] === "delete-object" && args.includes(expiredArmInstaller)) throw new Error("delete interrupted");
    return store.aws(args);
  });
  assert.ok(warn.mock.calls.length > 0);
  assert.match(warn.mock.calls[0].arguments[0], /Stable R2 retention did not finish/);
  assert.ok(store.objects.has(expiredArmInstaller));
  assert.ok(!store.objects.has(`${versionPrefix}v1.0.2/latest.json`));
  await promote();

  for (const [version, keys] of history) {
    for (const key of keys) assert.equal(store.objects.has(key), versions.slice(-9).includes(version), key);
  }
  for (const key of [expiredArmInstaller, abandoned]) assert.ok(!store.objects.has(key), key);
  for (const key of protectedKeys) assert.equal(store.objects.get(key).bytes.toString(), "protected file", key);
  const current = receipt.plan.appVersion;
  for (const path of ["releases/stable/latest.json", "releases/windows-stable/latest.json", `releases/versions/v${current}/latest.json`]) {
    const manifest = JSON.parse(store.objects.get(`${prefix}/${path}`).bytes);
    assert.equal(manifest.version, current);
    for (const { url } of Object.values(manifest.platforms)) {
      assert.ok(store.objects.has(decodeURIComponent(new URL(url).pathname.slice(1))));
    }
  }
  for (const name of ["aarch64.dmg", "x64-setup.exe"]) {
    assert.ok(store.objects.has(`${installerPrefix}Mash_${current}_${name}`));
    assert.ok(store.objects.has(`${prefix}/downloads/latest/Mash_${name}`));
  }
});

test("both channels are validated before writes, and successful promotion can resume", async (t) => {
  t.mock.method(globalThis, "fetch", async () => assert.fail("Promotion must use the R2 API"));
  const release = createReleaseFixture(t);
  const receipt = release.assembled();
  const store = fakeStore();
  store.seed(
    "mash/releases/stable/latest.json",
    JSON.stringify({ version: "1.0.0", platforms: {} }),
  );
  store.seed(
    "mash/releases/windows-stable/latest.json",
    JSON.stringify({ version: "2.0.0", platforms: {} }),
  );
  await assert.rejects(
    promoteRelease(receipt, release.candidate, store.aws, () => {}),
    /newer release/,
  );
  assert.equal(
    store.calls.some(
      (call) =>
        call.operation === "put-object" && /releases\/(stable|windows-stable)\//.test(call.key),
    ),
    false,
  );
  store.seed(
    "mash/releases/windows-stable/latest.json",
    JSON.stringify({ version: "1.0.0", platforms: {} }),
  );
  await assert.rejects(
    promoteRelease(
      receipt,
      release.candidate,
      (args) => {
        if (
          args[1] === "put-object" &&
          args[args.indexOf("--key") + 1] === "mash/releases/windows-stable/latest.json"
        ) {
          throw new Error("temporary interruption");
        }
        return store.aws(args);
      },
      () => {},
    ),
    /temporary interruption/,
  );
  assert.equal(
    JSON.parse(store.objects.get("mash/releases/stable/latest.json").bytes).version,
    "1.1.0",
  );
  assert.equal(
    JSON.parse(store.objects.get("mash/releases/windows-stable/latest.json").bytes).version,
    "1.0.0",
  );
  await promoteRelease(receipt, release.candidate, store.aws, () => {});
  await promoteRelease(receipt, release.candidate, store.aws, () => {});
  for (const channel of ["stable", "windows-stable"]) {
    const manifest = JSON.parse(store.objects.get(`mash/releases/${channel}/latest.json`).bytes);
    assert.equal(manifest.version, "1.1.0");
    assert.equal(manifest.notes, "- Feature");
    assert.deepEqual(manifest.releaseHistory, { "1.0.0": "- Previous release" });
    assert.deepEqual(Object.keys(manifest.platforms), platforms);
  }
  assert.ok(store.calls.some((call) => call.args.includes("--if-match")));
  store.seed("mash/downloads/latest/Mash_x64-setup.exe", "future installer", {
    "app-version": "2.0.0",
  });
  const writes = store.calls.filter(
    (call) =>
      call.operation === "put-object" && /releases\/(stable|windows-stable)\//.test(call.key),
  ).length;
  await assert.rejects(
    promoteRelease(receipt, release.candidate, store.aws, () => {}),
    /newer direct installer/,
  );
  assert.equal(
    store.calls.filter(
      (call) =>
        call.operation === "put-object" && /releases\/(stable|windows-stable)\//.test(call.key),
    ).length,
    writes,
  );
});

test("promotion verifies the direct installer bytes through R2", async t => {
  const release = createReleaseFixture(t);
  const receipt = release.assembled();
  const store = fakeStore();
  await assert.rejects(promoteRelease(receipt, release.candidate, args => {
    const result = store.aws(args);
    const key = args[args.indexOf("--key") + 1];
    if (args[1] === "get-object" && key.startsWith("mash/downloads/latest/")) {
      fs.writeFileSync(args.at(-1), "corrupt installer bytes");
    }
    return result;
  }, () => {}), /R2 object SHA-256 mismatch: mash\/downloads\/latest\//);
});

test("a racing publisher fails conditional promotion without overwriting its channel", async (t) => {
  const release = createReleaseFixture(t);
  const receipt = release.assembled();
  const store = fakeStore();
  const key = "mash/releases/stable/latest.json";
  store.seed(key, JSON.stringify({ version: "1.0.0", platforms: {} }));
  const raced = JSON.stringify({ version: "2.0.0", platforms: {} });
  await assert.rejects(
    promoteRelease(
      receipt,
      release.candidate,
      (args) => {
        if (args[1] === "put-object" && args[args.indexOf("--key") + 1] === key) {
          store.seed(key, raced);
        }
        return store.aws(args);
      },
      () => {},
    ),
    /412/,
  );
  assert.equal(store.objects.get(key).bytes.toString(), raced);
  const installers = fakeStore();
  const latest = "mash/downloads/latest/Mash_x64-setup.exe";
  installers.seed(latest, "previous installer", { "app-version": "1.0.0" });
  await assert.rejects(
    promoteRelease(
      receipt,
      release.candidate,
      (args) => {
        if (args[1] === "put-object" && args[args.indexOf("--key") + 1] === latest) {
          installers.seed(latest, "racing installer", {
            "app-version": "2.0.0",
          });
        }
        return installers.aws(args);
      },
      () => {},
    ),
    /412/,
  );
  assert.equal(installers.objects.get(latest).bytes.toString(), "racing installer");
});

test("GitHub draft verification reuses matching assets and never clobbers conflicts", (t) => {
  const release = createReleaseFixture(t);
  release.write("sidecar/cv-code/mash_cv/cv.py", "# joint release\n");
  release.commit();
  const prepared = release.prepare(release.plan());
  const receipt = assemble(prepared, release.build(prepared), release.candidate, () => {});
  const releases = new Map();
  const calls = [];
  const gh = (args) => {
    calls.push(args);
    const tag = args[2];
    const release = releases.get(tag);
    switch (args[1]) {
      case "view":
        if (!release) {
          throw new Error("release not found");
        }
        return JSON.stringify({
          isDraft: release.isDraft,
          assets: [...release.assets.keys()].map((name) => ({ name })),
        });
      case "create":
        releases.set(tag, { isDraft: true, assets: new Map() });
        break;
      case "upload": {
        const name = path.basename(args[3]).replaceAll(" ", ".");
        assert.ok(!release.assets.has(name), `GitHub already has ${name}`);
        release.assets.set(name, fs.readFileSync(args[3]));
        break;
      }
      case "download": {
        const name = args[args.indexOf("--pattern") + 1];
        const directory = args[args.indexOf("--dir") + 1];
        assert.ok(release.assets.has(name), "no assets match the file pattern");
        fs.writeFileSync(path.join(directory, name), release.assets.get(name));
        break;
      }
      case "edit":
        release.isDraft = false;
        break;
      default:
        throw new Error("Unexpected gh call");
    }
    return "";
  };
  publishGithub(receipt, release.candidate, gh);
  assert.equal(releases.size, 1);
  assert.ok(
    calls.findIndex((args) => args[1] === "edit") >
      calls.findLastIndex((args) => args[1] === "download"),
  );
  const uploads = calls.filter((args) => args[1] === "upload").length;
  publishGithub(receipt, release.candidate, gh);
  assert.equal(calls.filter((args) => args[1] === "upload").length, uploads);
  releases.get("v1.1.0").assets.set("app-release.json", Buffer.from("conflict"));
  const edits = calls.filter((args) => args[1] === "edit").length;
  assert.throws(() => publishGithub(receipt, release.candidate, gh), /GitHub asset differs/);
  assert.equal(calls.filter((args) => args[1] === "edit").length, edits);
  assert.equal(
    calls.some((args) => args.includes("--clobber")),
    false,
  );

  release.git("checkout", "--detach", prepared.plan.sourceSha);
  const beta = release.assembled(release.plan({ betaBuildNumber: "7" }));
  const betaTag = "beta/v1.0.0-beta.7";
  const installer = "Mash Beta_1.0.0-beta.7_x64-setup.exe";
  const githubInstaller = "Mash.Beta_1.0.0-beta.7_x64-setup.exe";
  const installerBytes = fs.readFileSync(path.join(release.candidate, "windows-x86_64", installer));
  releases.set(betaTag, { isDraft: true, assets: new Map([[githubInstaller, installerBytes]]) });
  const betaCallsStart = calls.length;
  publishGithub(beta, release.candidate, gh);
  assert.equal(releases.get(betaTag).isDraft, false);
  const betaCalls = calls.slice(betaCallsStart);
  assert.ok(betaCalls.some((args) => args[1] === "download" && args.includes(githubInstaller)));
  assert.ok(!betaCalls.some((args) => args[1] === "upload" && path.basename(args[3]) === installer));
  assert.ok(releases.get(betaTag).assets.has("Mash.Beta.app.tar.gz"));
  const edit = betaCalls.find((args) => args[1] === "edit");
  assert.ok(edit.includes("--prerelease"));
  assert.ok(edit.includes("--latest=false"));

  releases.delete(betaTag);
  publishGithub(beta, release.candidate, gh);
  const create = calls.find((args) => args[1] === "create" && args[2] === betaTag);
  assert.ok(create.includes("--prerelease"));
  assert.ok(create.includes("--latest=false"));
});

test("GitHub retention deletes only Beta releases outside the three most recently published", () => {
  const release = (id, tag, publishedAt, fields) => ({
    id,
    tag_name: tag,
    draft: false,
    prerelease: true,
    published_at: publishedAt,
    ...fields,
  });
  const releases = [
    release(1, "beta/v1.0.0-beta.10", "2026-11-02T00:00:00Z"),
    release(2, "beta/v1.0.0-beta.8", "2026-11-03T00:00:00Z"),
    release(3, "beta/v1.0.0-beta.9", "2026-11-04T00:00:00Z"),
    release(4, "beta/v1.0.0-beta.11", "2026-11-05T00:00:00Z"),
    release(5, "beta/v1.0.0-beta.7", "2026-11-01T00:00:00Z"),
    release(6, "beta/v1.0.0-beta.6", "2026-11-01T00:00:00Z", { draft: true }),
    release(7, "v1.0.0", "2026-11-01T00:00:00Z", { prerelease: false }),
    release(8, "v1.0.0-rc.1", "2026-11-01T00:00:00Z"),
    release(9, "beta/v1.0.0-beta.5", "2026-11-01T00:00:00Z", { prerelease: false }),
    release(10, "beta/vpreview", "2026-11-01T00:00:00Z"),
  ];
  const deleted = [];
  let interrupted = false;
  const gh = (args) => {
    if (args.includes("--paginate")) {
      return releases.filter(({ id }) => !deleted.includes(id)).map((item) => JSON.stringify(item)).join("\n");
    }
    const id = Number(args.at(-1).split("/").at(-1));
    assert.deepEqual(args, ["api", "--method", "DELETE", `repos/{owner}/{repo}/releases/${id}`]);
    if (id === 5 && !interrupted) {
      interrupted = true;
      throw new Error("GitHub delete interrupted");
    }
    deleted.push(id);
    return "";
  };

  assert.throws(() => pruneGithubBetaReleases(gh), /GitHub delete interrupted/);
  assert.deepEqual(deleted, [1]);
  pruneGithubBetaReleases(gh);
  assert.deepEqual(deleted, [1, 5]);
  pruneGithubBetaReleases(gh);
  assert.deepEqual(deleted, [1, 5]);
});

test("release tags never move; the generated metadata commit can be synchronized once", (t) => {
  const release = createReleaseFixture(t);
  const receipt = release.assembled();
  const remote = path.join(release.directory, "remote.git");
  release.git("init", "--bare", "--quiet", remote);
  release.git("remote", "add", "origin", remote);
  publishTags(receipt);
  publishTags(receipt);
  assert.equal(release.git("rev-parse", "v1.1.0"), receipt.releaseSha);
  assert.throws(() => publishTags({ ...receipt, releaseSha: release.source }), /Refusing to move/);
  release.git("checkout", "--detach", release.source);
  assert.equal(syncMetadata(receipt), true);
  assert.equal(syncMetadata(receipt), false);
});
