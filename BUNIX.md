# bunix

bunix is oven-sh/bun plus what Bun does not ship yet: WASI 0.2 components on Wasmtime, WebGPU on wgpu, uutils in `Bun.$`, and Cloudflare Workers bindings run locally. JavaScriptCore stays the JavaScript engine. Bun's own `AGENTS.md`, `CLAUDE.md`, `REVIEW.md` and `.claude/docs/` apply to every line here; this file only adds what is specific to the fork.

## Rules

- **Survive every merge.** `main` merges oven-sh/bun `main` weekly (`.github/workflows/bunix-upstream-sync.yml`). New code goes in new files: a crate under `src/<name>`, a test next to the closest existing test. A project bunix builds on is a fork `aphrody-labs/<name>`, mounted as the git submodule `vendor/<name>` on its branch `bunix`; a patch to it is a commit on that branch, never a patch file here (`git submodule update --init --depth 1 vendor/<name>` fetches one). An upstream file gets only the smallest hook (one `match` arm, one dependency line). Files that only bunix needs start with `bunix` (`BUNIX.md`, `.github/workflows/bunix-*.yml`), so an upstream change can never conflict with them.
- **Every feature is an upstream pull request in waiting.** Each commit does one thing, follows `REVIEW.md`, carries its test (it fails on upstream Bun, passes on bunix) and its docs, and has a trailer `Bunix-Feature: <name>`. `scripts/bunix/upstream-branch.ts <name>` replays the commits of one feature onto `oven-sh/bun` `main` as branch `claude/<name>`, ready for a pull request or an issue; CI runs it with `--all` on every push. A commit that mounts a submodule or moves a dependency onto one has no trailer: oven-sh/bun has no such fork, so the replayed branch keeps the crates.io dependency.
- **Nothing that does not run.** No constant, table, device, ABI or option without a caller and a test that exercises it. `#![allow(dead_code)]` is not allowed in bunix code.

## What the earlier forks taught

The patches in `ay/third_party/bun/patches` (2026-11) were written against Bun but never ran in it:

- `os_abi.rs` declared a `/dev/bun_accel` device and an ioctl that do not exist;
- `uutils_builtins.rs` listed 67 applets that no code dispatched to;
- `tailwind_theme.rs` and `manganis_assets.rs` were hardcoded strings behind `#![allow(dead_code)]`;
- none had a test, and as patch files on a gitlink they drifted from upstream at every bump.

bunix answers each of these: real upstream crates (wasmtime, wgpu, uutils), a test per feature that runs the built binary, and commits on a branch that merges upstream instead of patch files.

## Submodules (`vendor/`)

Every upstream fork bunix builds on lives as a shallow git submodule under `vendor/` on branch `bunix`:

| Submodule | Upstream fork | Role |
| --- | --- | --- |
| `vendor/wasmtime` | `aphrody-labs/wasmtime` | WASI 0.2 component runtime (`src/wasi_host`) |
| `vendor/regalloc2` | `aphrody-labs/regalloc2` | Cranelift register allocator for Wasmtime |
| `vendor/wgpu` | `aphrody-labs/wgpu` | WebGPU (`wgpu-core`, `wgpu-types`) for `src/webgpu` |
| `vendor/kitesurf` | `aphrody-labs/kitesurf` | Browser/web-view stack owned by bunix |
| `vendor/nsh` | `aphrody-labs/nsh` | Shell + `host-js` host integration |
| `vendor/craft-libs` | `aphrody-labs/craft-libs` | File sniffing, ZIP, PNG crates (`packages/bunix-craft`) |
| `vendor/gpui-pre-windows` | `aphrody-labs/gpui-pre-windows` | GPUI fork reference (headless GPUI FFI in `packages/bunix-gpui`) |
| `vendor/rustyfiles` | `aphrody-labs/rustyfiles` | Rust file tooling |

## Build and test

- `bun bd` builds `build/debug/bun-debug`; `bun bd test <file>` builds, then runs the test.
- `cargo clippy -p <crate>` checks one bunix crate without the full build.
- Release: `bun run build:release`.
- One build at a time on the PC (12 GiB): `flock -o /tmp/bunix-build.lock bun bd -j6 …`; CI's PC job takes the same lock.
- Shared C/C++ cache: Bun's build compiles through ccache. With `ccache-storage-https` on `PATH` (`github:ccache/ccache-storage-http-go`, installed under that name by the global mise toolchain) and `CCACHE_REMOTE_STORAGE="https://ccache.aphrody.app @bearer-token-env=BUNIX_CCACHE_TOKEN"`, every machine and CI job shares objects through `packages/bunix-ccache`.

## Cluster

bunix runs on three places, and nothing else. They are one pool with one exception: a job that fits in a microVM asks for the labels every runner has (`self-hosted`, `linux`, `x64`), and GitHub gives it to whichever runner is free; the Bun build needs more memory than a microVM has, so it asks for the PC's runner `pc`.

| Where      | Runs                                                                                                                             | How                                                                                                                                                                                            |
| ---------- | -------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| n3         | pooled jobs (`bunix-ci.yml` `features` and `workers`), `bunix-upstream-sync.yml`, and everything a pull request from a fork runs | the org's Firecracker runners (`fireactions-n3`); every job starts in a fresh microVM                                                                                                          |
| this PC    | pooled jobs, and Bun builds with bunix's tests (runner `pc`), on pushes and same-repository pull requests only                   | two org runners in runner group `trusted`, set up by `just runner-pc` and `just runner-pc "bunix yoyo" pool` in aphrody-labs/yoyo: one job each, so a build does not hold the pooled jobs back |
| Cloudflare | Build caches, shared by every runner, and Workers                                                                                | R2 bucket `aphrody-sccache` (sccache under `rust/`, ccache under `ccache/`, 30-day expiry); Workers deployed by `bunix-ci.yml` from `main`                                                     |

Each Worker lives in `packages/bunix-<name>/` with a `wrangler.jsonc`, `bun run check` (generated types, `tsc`) and `bun run deploy`. Non-Worker `packages/bunix-*` directories (such as `packages/bunix-craft` and `packages/bunix-gpui`) are standalone Rust `bun:ffi` packages without `wrangler.jsonc`. Secrets are Worker secrets, declared under `secrets.required`.

| Worker         | Domain               | Bindings                                                |
| -------------- | -------------------- | ------------------------------------------------------- |
| `bunix-ccache` | `ccache.aphrody.app` | R2 `aphrody-sccache` (`ccache/`), secret `CCACHE_TOKEN` |

Secrets come from GCP Secret Manager (project `aphrody`), mirrored in `~/.config/aphrody/secrets/`; the repository holds copies as Actions secrets: `BUNIX_CCACHE_TOKEN`, `CLOUDFLARE_ACCOUNT_ID`, `CLOUDFLARE_API_TOKEN`, and the org's `APHRODY_APP_KEY` with the variable `APHRODY_APP_CLIENT_ID` for the upstream merge, which needs the `workflows` permission that `GITHUB_TOKEN` lacks.

## GitHub repository settings

Upstream workflows that only make sense on oven-sh/bun and have no `github.repository` guard are disabled in the repository settings, so the files stay identical to upstream. Workflow runs from forks wait for approval, so no fork code reaches a self-hosted runner unreviewed:

```sh
for w in stale.yaml close-stale-robobun-prs.yml auto-assign-types.yml auto-label-claude-prs.yml \
  cancel-buildkite-on-pr-close.yml vscode-release.yml; do gh workflow disable "$w" -R aphrody-labs/bunix; done
gh api -X PUT repos/aphrody-labs/bunix/actions/permissions/fork-pr-contributor-approval -f approval_policy=all_external_contributors
```

Re-run it when an upstream merge adds such a workflow.
