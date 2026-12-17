import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { readJson } from "../common.mjs";
import { pruneGithubBetaReleases } from "./github.mjs";
import { pruneBetaR2Releases } from "./retention.ts";

export function runCleanup(command, directory) {
  switch (command) {
    case "prune-r2-beta":
      pruneBetaR2Releases(readJson(path.join(directory, "app-release.json")).plan);
      break;
    case "prune-github-beta":
      pruneGithubBetaReleases();
      break;
    default:
      throw new Error(`Unknown release cleanup command: ${command}`);
  }
}

if (process.argv[1] && fs.realpathSync.native(process.argv[1]) === fileURLToPath(import.meta.url)) {
  runCleanup(...process.argv.slice(2));
}
