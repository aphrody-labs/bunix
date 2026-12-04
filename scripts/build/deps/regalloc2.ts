/**
 * regalloc2 — Cranelift's register allocator, which Wasmtime compiles components with (`src/wasi_host`).
 * A cargo path dep like `rust-argon2` (see that file), vendored for one patch: Bun turns on
 * `allocator-api2/nightly`; the patch turns it on in regalloc2 too, so `cargo check -p` sees the same `Allocator`,
 * and implements `core::alloc::AllocatorNightly`
 * for `Vec::{drain, splice}` to accept it.
 */

import type { Dependency } from "../source.ts";

const REGALLOC2_COMMIT = "1d49a549294b242255e3fac949d410b1612f72a2"; // 0.15.4

export const regalloc2: Dependency = {
  name: "regalloc2",

  source: () => ({
    kind: "github-archive",
    repo: "bytecodealliance/regalloc2",
    commit: REGALLOC2_COMMIT,
  }),

  patches: ["patches/regalloc2/allocator-nightly.patch"],

  build: () => ({ kind: "none" }),

  provides: () => ({
    libs: [],
    includes: [],
  }),
};
