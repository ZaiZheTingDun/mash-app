import fs from "node:fs";
import { fileURLToPath } from "node:url";
import { changelogSections, formatPullRequestCredits, readChangelog, releaseNotes } from "./release-notes.mjs";

function parts(version) {
  const match = /^v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$/.exec(version);
  if (!match) throw new Error(`Invalid release version: ${version}`);
  return { core: match.slice(1, 4).map(Number), pre: match[4]?.split(".") };
}

export function compareVersions(left, right) {
  const a = parts(left);
  const b = parts(right);
  for (let i = 0; i < 3; i++) {
    if (a.core[i] !== b.core[i]) return Math.sign(a.core[i] - b.core[i]);
  }
  if (!a.pre && !b.pre) return 0;
  if (!a.pre) return 1;
  if (!b.pre) return -1;
  for (let i = 0; i < Math.max(a.pre.length, b.pre.length); i++) {
    if (a.pre[i] === b.pre[i]) continue;
    if (a.pre[i] === undefined) return -1;
    if (b.pre[i] === undefined) return 1;
    const numericA = /^\d+$/.test(a.pre[i]);
    const numericB = /^\d+$/.test(b.pre[i]);
    if (numericA && numericB) return Math.sign(Number(a.pre[i]) - Number(b.pre[i]));
    if (numericA !== numericB) return numericA ? -1 : 1;
    return a.pre[i] < b.pre[i] ? -1 : 1;
  }
  return 0;
}

export function updaterReleaseNotes(version) {
  const changelog = formatPullRequestCredits(readChangelog());
  const releaseHistory = {};
  for (const { heading, notes } of changelogSections(changelog)) {
    const match = /^v(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?) - /.exec(heading);
    if (match && notes && compareVersions(match[1], version) < 0) {
      releaseHistory[match[1]] = notes;
    }
  }
  return { notes: releaseNotes(changelog, version), releaseHistory };
}

export function mergeUpdaterManifest(release, previous = null, channel = null) {
  const { version, pubDate, target, url, signature, notes, releaseHistory } = release;
  parts(version);
  if (!/^(darwin|windows|linux)-(x86_64|aarch64|i686|armv7)$/.test(target)) {
    throw new Error(`Invalid updater target: ${target}`);
  }
  if (!url.startsWith("https://") || !signature.trim()) {
    throw new Error("Updater URL and signature must be complete");
  }
  for (const doc of [previous, channel]) {
    if (doc && compareVersions(doc.version, version) > 0) {
      throw new Error(`Refusing to replace newer release ${doc.version} with ${version}`);
    }
  }
  const platforms = {};
  // Every artifact in one manifest must belong to the same app version.
  for (const doc of [channel, previous]) {
    if (doc && compareVersions(doc.version, version) === 0) Object.assign(platforms, doc.platforms);
  }
  const existing = platforms[target];
  if (existing && (existing.url !== url || existing.signature !== signature.trim())) {
    throw new Error(`Immutable artifact already registered for ${version}/${target}`);
  }
  platforms[target] = { signature: signature.trim(), url };
  for (const [key, artifact] of Object.entries(platforms)) {
    if (!artifact.url?.startsWith("https://") || !artifact.signature?.trim()) {
      throw new Error(`Incomplete updater artifact: ${key}`);
    }
  }
  const sameVersion = [previous, channel].find(doc => doc && compareVersions(doc.version, version) === 0);
  const history = sameVersion?.releaseHistory ?? releaseHistory;
  return {
    version,
    notes: sameVersion?.notes ?? (notes || `mash ${version}`),
    ...(history && { releaseHistory: history }),
    pub_date: sameVersion?.pub_date ?? pubDate,
    platforms,
  };
}

if (process.argv[1] && fs.realpathSync.native(fileURLToPath(import.meta.url)) === fs.realpathSync.native(process.argv[1])) {
  const [out, version, pubDate, target, url, signature, previousPath, channelPath] = process.argv.slice(2);
  const read = path => path && fs.existsSync(path) ? JSON.parse(fs.readFileSync(path, "utf8")) : null;
  const release = { version, pubDate, target, url, signature, ...updaterReleaseNotes(version) };
  const doc = mergeUpdaterManifest(release, read(previousPath), read(channelPath));
  fs.writeFileSync(out, `${JSON.stringify(doc, null, 2)}\n`);
}
