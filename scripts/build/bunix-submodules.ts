/**
 * The `vendor/` submodules that the workspace `Cargo.toml` names by path. cargo cannot plan the crate graph
 * without them, so each has an edge that fetches it where a clone left it empty. The edge has no input: a
 * submodule that is checked out is never moved by a build, whatever is in progress in it.
 */

import { resolve } from "node:path";
import type { Config } from "./config.ts";
import type { Ninja } from "./ninja.ts";

const cargoSubmodules = ["vendor/regalloc2", "vendor/wasmtime", "vendor/wgpu"];

/** Returns each submodule's `Cargo.toml`, which the Rust plan waits for. */
export function emitCargoSubmodules(n: Ninja, cfg: Config): string[] {
  const manifests: string[] = [];
  for (const path of cargoSubmodules) {
    const manifest = resolve(cfg.cwd, path, "Cargo.toml");
    n.build({
      outputs: [manifest],
      rule: "dep_gen",
      inputs: [],
      // One at a time: `git submodule update --init` writes `.git/config`.
      orderOnlyInputs: manifests.slice(-1),
      vars: {
        name: path,
        desc: `submodule ${path}`,
        opts: `--cwd=${cfg.cwd}`,
        cmd: `git submodule update --init --depth 1 ${path}`,
      },
    });
    manifests.push(manifest);
  }
  // What a job that runs cargo without building Bun asks for, beside `clone-lolhtml`.
  n.phony("cargo-submodules", manifests);
  return manifests;
}
