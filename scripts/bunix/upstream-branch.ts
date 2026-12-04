/**
 * Replays the commits of one bunix feature onto oven-sh/bun `main` as branch `claude/<feature>`, so the feature
 * can be opened as a pull request against upstream Bun. A feature's commits carry the trailer
 * `Bunix-Feature: <feature>` (BUNIX.md).
 *
 *   bun scripts/bunix/upstream-branch.ts <feature> [--push]
 *
 * Works in a temporary worktree, so the current checkout is untouched. `--push` pushes the branch to `origin`.
 */

import { $ } from "bun";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [feature, ...flags] = process.argv.slice(2);
if (!feature || !/^[a-z0-9][a-z0-9-]*$/.test(feature)) {
  console.error("usage: bun scripts/bunix/upstream-branch.ts <feature> [--push]  (feature: lowercase, digits, '-')");
  process.exit(2);
}
const push = flags.includes("--push");
const upstream = "https://github.com/oven-sh/bun.git";

await $`git fetch --quiet ${upstream} main`;
const base = (await $`git rev-parse FETCH_HEAD`.text()).trim();
// Oldest first, merges excluded: the upstream merges of `main` are not part of a feature.
const format = "--format=%H%x00%(trailers:key=Bunix-Feature,valueonly,separator=%x2C)";
const log = await $`git log --reverse --no-merges ${format} ${base}..HEAD`.text();
const commits = log
  .split("\n")
  .filter(Boolean)
  .map(line => line.split("\0"))
  .filter(([, features]) =>
    features
      .split(",")
      .map(it => it.trim())
      .includes(feature),
  )
  .map(([sha]) => sha);
if (commits.length === 0) {
  console.error(`error: no commit between oven-sh/bun main and HEAD has the trailer "Bunix-Feature: ${feature}"`);
  process.exit(1);
}

const branch = `claude/${feature}`;
const dir = mkdtempSync(join(tmpdir(), "bunix-upstream-"));
try {
  await $`git worktree add --quiet -B ${branch} ${dir} ${base}`;
  const picked = await $`git -C ${dir} cherry-pick ${commits}`.nothrow().quiet();
  if (picked.exitCode !== 0) {
    await $`git -C ${dir} cherry-pick --abort`.nothrow();
    console.error(
      `error: ${branch} does not apply cleanly on oven-sh/bun main ${base.slice(0, 11)}:\n${picked.stderr}`,
    );
    process.exit(1);
  }
  if (push) await $`git -C ${dir} push --quiet --force-with-lease origin ${branch}`;
  console.log(
    `${branch}: ${commits.length} commit(s) on oven-sh/bun main ${base.slice(0, 11)}${push ? ", pushed" : ""}`,
  );
} finally {
  await $`git worktree remove --force ${dir}`.nothrow();
  rmSync(dir, { recursive: true, force: true });
}
