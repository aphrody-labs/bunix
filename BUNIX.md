# bunix

bunix is oven-sh/bun plus what Bun does not ship yet: WASI 0.2 components on Wasmtime, WebGPU on wgpu, uutils in `Bun.$`, and Cloudflare Workers bindings run locally. JavaScriptCore stays the JavaScript engine. Bun's own `AGENTS.md`, `CLAUDE.md`, `REVIEW.md` and `.claude/docs/` apply to every line here; this file only adds what is specific to the fork.

## Rules

- **Survive every merge.** `main` merges oven-sh/bun `main` weekly (`.github/workflows/bunix-upstream-sync.yml`). New code goes in new files: a crate under `src/<name>`, a test next to the closest existing test, a `scripts/build/deps/<name>.ts` with `patches/<name>/` for a patched crate. An upstream file gets only the smallest hook (one `match` arm, one dependency line). Files that only bunix needs start with `bunix` (`BUNIX.md`, `.github/workflows/bunix-*.yml`), so an upstream change can never conflict with them.
- **Every feature is an upstream pull request in waiting.** Each commit does one thing, follows `REVIEW.md`, carries its test (it fails on upstream Bun, passes on bunix) and its docs, and has a trailer `Bunix-Feature: <name>`. `scripts/bunix/upstream-branch.ts <name>` replays the commits of one feature onto `oven-sh/bun` `main` as branch `claude/<name>`, ready for a pull request or an issue.
- **Nothing that does not run.** No constant, table, device, ABI or option without a caller and a test that exercises it. `#![allow(dead_code)]` is not allowed in bunix code.

## What the earlier forks taught

The patches in `ay/third_party/bun/patches` (2026-11) were written against Bun but never ran in it:

- `os_abi.rs` declared a `/dev/bun_accel` device and an ioctl that do not exist;
- `uutils_builtins.rs` listed 67 applets that no code dispatched to;
- `tailwind_theme.rs` and `manganis_assets.rs` were hardcoded strings behind `#![allow(dead_code)]`;
- none had a test, and as patch files on a gitlink they drifted from upstream at every bump.

bunix answers each of these: real upstream crates (wasmtime, wgpu, uutils), a test per feature that runs the built binary, and commits on a branch that merges upstream instead of patch files.

## Build and test

- `bun bd` builds `build/debug/bun-debug`; `bun bd test <file>` builds, then runs the test.
- `cargo clippy -p <crate>` checks one bunix crate without the full build.
- Release: `bun run build:release`.
- Shared C/C++ cache: Bun's build compiles through ccache. With `ccache-storage-https` on `PATH` (`github:ccache/ccache-storage-http-go`, installed under that name) and `CCACHE_REMOTE_STORAGE="https://ccache.aphrody.app @bearer-token-file=<file>"`, every machine and CI job shares objects through `packages/bunix-ccache` (R2 bucket `bunix-ccache`, 30-day expiry).

## Cloudflare

Each Worker lives in `packages/bunix-<name>/` with its own `wrangler.jsonc`, and Workers Builds deploys it from this repository: root directory `packages/bunix-<name>`, build command `bun run check`, deploy command `bunx wrangler deploy`, watch path `packages/bunix-<name>/*`, branch `main`. Secrets are Worker secrets (`wrangler secret put`), declared under `secrets.required`.

| Worker         | Domain               | Bindings                                 |
| -------------- | -------------------- | ---------------------------------------- |
| `bunix-ccache` | `ccache.aphrody.app` | R2 `bunix-ccache`, secret `CCACHE_TOKEN` |

## GitHub repository settings

Upstream workflows that only make sense on oven-sh/bun and have no `github.repository` guard are disabled in the repository settings, so the files stay identical to upstream:

```sh
for w in stale.yaml close-stale-robobun-prs.yml auto-assign-types.yml auto-label-claude-prs.yml \
  cancel-buildkite-on-pr-close.yml vscode-release.yml; do gh workflow disable "$w" -R aphrody-labs/bunix; done
```

Re-run it when an upstream merge adds such a workflow.
