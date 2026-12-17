import { betaVersionPattern } from "../../release-state.mjs";
import { runCommand } from "../common.mjs";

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
