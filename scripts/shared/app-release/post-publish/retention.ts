import { betaVersionPattern } from "../../release-state.mjs";
import { compareVersions } from "../../updater-manifest.mjs";
import { createR2Client, releaseVersionsPrefix } from "../common.mjs";

type R2Client = (args: string[]) => string;
type ListedObjects = { Contents?: { Key: string }[] };
type ReleasePlan = { channel?: "beta"; appVersion: string; prefix: string };
type VersionedObject = { key: string; version: string; isManifest: boolean };
const maxVersions = { beta: 3, stable: 10 };
const stableVersionPattern = /^\d+\.\d+\.\d+$/;

function listKeys(aws: R2Client, prefix: string): string[] {
  const listing: ListedObjects = JSON.parse(aws([
    "s3api", "list-objects-v2", "--prefix", prefix, "--output", "json",
  ]));
  return (listing.Contents ?? []).map(({ Key }) => Key).filter(key => key.startsWith(prefix));
}

export function pruneReleases(aws: R2Client, plan: ReleasePlan) {
  const { channel = "stable", appVersion } = plan;
  const prefix = releaseVersionsPrefix(plan);
  const versionPattern = channel === "beta" ? betaVersionPattern : stableVersionPattern;
  const objects: VersionedObject[] = [];
  for (const key of listKeys(aws, prefix)) {
    const [, version, file] = /^v([^/]+)\/(.*)$/.exec(key.slice(prefix.length)) ?? [];
    if (version && versionPattern.test(version)) {
      objects.push({ key, version, isManifest: file === "latest.json" });
    }
  }

  const previous = [...new Set(objects
    .filter(({ version, isManifest }) => isManifest && compareVersions(version, appVersion) < 0)
    .map(({ version }) => version))]
    .sort((a, b) => compareVersions(b, a));
  const keep = new Set([appVersion, ...previous.slice(0, maxVersions[channel] - 1)]);
  const expired = objects.filter(({ version }) => !keep.has(version)
    // A newer stable candidate may already have immutable uploads from an interrupted release.
    && (channel === "beta" || compareVersions(version, appVersion) < 0));

  // Delete manifests first so interrupted cleanup cannot advertise a partial release.
  const manifests = expired.filter(({ isManifest }) => isManifest);
  const artifacts = expired.filter(({ isManifest }) => !isManifest);
  for (const { key } of [...manifests, ...artifacts]) {
    aws(["s3api", "delete-object", "--key", key]);
  }
}

export function pruneBetaR2Releases(plan: ReleasePlan, aws: R2Client = createR2Client()) {
  if (plan.channel !== "beta") {
    throw new Error("R2 Beta retention requires a Beta release plan");
  }
  pruneReleases(aws, plan);
}
