/**
 * Replays the commits of a bunix feature onto oven-sh/bun `main` as branch `claude/<feature>`, so the feature can be
 * opened as a pull request against upstream Bun. A feature's commits carry the trailer `Bunix-Feature: <feature>`
 * (BUNIX.md).
 *
 *   bun scripts/bunix/upstream-branch.ts <feature>|--all [--push]
 *
 * `--all` replays every feature, which CI runs to prove each one still applies to upstream on its own. Works in
 * temporary worktrees, so the current checkout is untouched. `--push` pushes the branches to `origin`.
 */

import { $ } from "bun";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const args = process.argv.slice(2);
const push = args.includes("--push");
const all = args.includes("--all");
const named = args.filter(arg => !arg.startsWith("--"));
if (all === (named.length === 1) || named.length > 1 || !named.every(it => /^[a-z0-9][a-z0-9-]*$/.test(it))) {
  console.error(
    "usage: bun scripts/bunix/upstream-branch.ts <feature>|--all [--push]  (feature: lowercase, digits, '-')",
  );
  process.exit(2);
}

await $`git fetch --quiet https://github.com/oven-sh/bun.git main`;
const base = (await $`git rev-parse FETCH_HEAD`.text()).trim();

// Oldest first, merges excluded: the upstream merges of `main` are not part of a feature.
const format = "--format=%H%x00%(trailers:key=Bunix-Feature,valueonly,separator=%x2C)";
const log = await $`git log --reverse --no-merges ${format} ${base}..HEAD`.text();
const commitsByFeature = new Map<string, string[]>();
for (const line of log.split("\n").filter(Boolean)) {
  const [sha, trailers] = line.split("\0");
  const features = trailers.split(",").map(it => it.trim());
  for (const feature of features.filter(Boolean)) {
    commitsByFeature.set(feature, [...(commitsByFeature.get(feature) ?? []), sha]);
  }
}

const features = all ? [...commitsByFeature.keys()] : named;
let failed = false;
for (const feature of features) {
  const commits = commitsByFeature.get(feature);
  if (!commits) {
    console.error(`error: no commit between oven-sh/bun main and HEAD has the trailer "Bunix-Feature: ${feature}"`);
    failed = true;
    continue;
  }
  const branch = `claude/${feature}`;
  const dir = mkdtempSync(join(tmpdir(), "bunix-upstream-"));
  try {
    await $`git worktree add --quiet -B ${branch} ${dir} ${base}`;
    const picked = await $`git -C ${dir} cherry-pick ${commits}`.nothrow().quiet();
    if (picked.exitCode !== 0) {
      await $`git -C ${dir} cherry-pick --abort`.nothrow().quiet();
      console.error(
        `error: ${branch} does not apply cleanly on oven-sh/bun main ${base.slice(0, 11)}:\n${picked.stderr}`,
      );
      failed = true;
      continue;
    }
    if (push) await $`git -C ${dir} push --quiet --force-with-lease origin ${branch}`;
    console.log(
      `${branch}: ${commits.length} commit(s) on oven-sh/bun main ${base.slice(0, 11)}${push ? ", pushed" : ""}`,
    );
  } finally {
    await $`git worktree remove --force ${dir}`.nothrow().quiet();
    rmSync(dir, { recursive: true, force: true });
  }
}
process.exit(failed ? 1 : 0);
