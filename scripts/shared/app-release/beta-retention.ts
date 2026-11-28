import { betaVersionPattern } from "../release-state.mjs";
import { compareVersions } from "../updater-manifest.mjs";

type R2Client = (args: string[]) => string;
type ListedObjects = { Contents?: { Key: string }[] };
const maxBetaVersions = 3;

export function pruneBetaReleases(aws: R2Client, prefix: string, currentVersion: string) {
  const listing: ListedObjects = JSON.parse(aws([
    "s3api", "list-objects-v2", "--prefix", prefix, "--output", "json",
  ]));
  const versions = new Map<string, string[]>();
  for (const { Key: key } of listing.Contents ?? []) {
    if (!key.startsWith(prefix)) continue;
    const version = key.slice(prefix.length).match(/^v([^/]+)\//)?.[1];
    if (!version || !betaVersionPattern.test(version)) continue;
    const keys = versions.get(version) ?? [];
    keys.push(key);
    versions.set(version, keys);
  }

  const manifestKey = (version: string) => `${prefix}v${version}/latest.json`;
  const previous = [...versions]
    .filter(([version, keys]) => compareVersions(version, currentVersion) < 0 && keys.includes(manifestKey(version)))
    .map(([version]) => version)
    .sort((a, b) => compareVersions(b, a));
  const keep = new Set([currentVersion, ...previous.slice(0, maxBetaVersions - 1)]);

  for (const [version, keys] of versions) {
    if (keep.has(version)) continue;
    const manifest = manifestKey(version);
    // A failed deletion must leave no manifest advertising a partial version.
    if (keys.includes(manifest)) aws(["s3api", "delete-object", "--key", manifest]);
    for (const key of keys) {
      if (key !== manifest) aws(["s3api", "delete-object", "--key", key]);
    }
  }
}
