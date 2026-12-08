import assert from "node:assert/strict";
import test from "node:test";
import { pruneGithubBetaReleases } from "../../shared/app-release/post-publish/github.mjs";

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
