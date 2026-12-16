# Redcode Actions

| Workflow | When it runs | Purpose |
| --- | --- | --- |
| `quick-checks.yml` | Push to main/develop, PR, merge queue or manual | Check whitespace, manifests and workflow policy in three minutes or less. |
| `quality.yml` | Daily at 04:37 UTC (01:37 São Paulo) or manual | Run lint, types, vault coverage, browser journeys, Linux and Windows contracts, service lifecycle and the Windows harness on enabled platforms. |
| `redcode.yml` | Manual on main | Assemble and verify a candidate. Only `publish=true` versions and publishes it. |
| `npm-release-recovery.yml` | Manual on main | Verify a public installation, inspect staging or explicitly repack a failed release. |
| `models-catalog.yml` | Daily at 05:17 UTC or manual | Refresh the models catalog. |

Quality runs independently of publication. The nightly selection matches
`suite=all`. Full inherited tests, desktop-specific investigations, FS-001
benchmarks and Claude CLI compatibility remain opt-in. The Claude CLI suite
uses a local stub API and accepts `claude_version` (default `latest`).
Run it before raising `ClaudeRuntimeProtocol.minimumVersion`.

## Manual operations

```sh
gh workflow run quality.yml --ref main -f suite=all
gh workflow run quality.yml --ref main -f suite=unit -f upstream_full=true
gh workflow run quality.yml --ref main -f suite=claude-cli
gh workflow run quality.yml --ref main -f suite=fs001 -f contract_only=true
gh workflow run redcode.yml --ref main -f publish=false
gh workflow run npm-release-recovery.yml --ref main -f mode=verify -f version=0.94.3
```

Use `mode=diagnostics` with a version to inspect npm staging. Only
`mode=repack` can publish and requires both `source_run` and `repack`.
A failed public install can be retried without republishing or downloading
all platform artifacts. The optional `run_smoke` checks the built Linux
archive before publication when Linux x64 is enabled.

## Platform switches

Multiplatform workflows declare `ENABLE_*` variables in their top-level `env`.
Values must be `true` or `false`. Repository Actions variables with the same
names override the workflow defaults, so platforms can be changed without a commit.

| Variable | Default |
| --- | --- |
| `ENABLE_LINUX_X64` | `true` |
| `ENABLE_LINUX_ARM64` | `true` |
| `ENABLE_WINDOWS_X64` | `true` |
| `ENABLE_WINDOWS_ARM64` | `false` |
| `ENABLE_MACOS_X64` | `false` |
| `ENABLE_MACOS_ARM64` | `false` |
| `ENABLE_LINUX_ARMV7` | `false` |
| `ENABLE_LINUX_X86` | `false` |

`x64` means x86_64; `ARM64` means aarch64. glibc/musl and baseline variants
follow their OS/architecture switch. A flag only enables targets already supported
by that workflow; it does not add new build targets. Older tags keep their original
workflow configuration.

The lightweight `Select platforms` job filters matrices before platform runners
are allocated. Disabled platforms create no build/test runner. All native
platforms can be disabled; jobs that require their artifacts then skip. Portable
web packages and platform-independent orchestration keep their existing behavior. The
three-minute automatic Quick checks policy and independent nightly and manual quality runs remain.

Example (change only future runs):

```sh
gh variable set ENABLE_MACOS_ARM64 --body true
gh variable set ENABLE_WINDOWS_ARM64 --body false
```

Inspect the `Select platforms` job summary to see the effective selection.

Select `preview_platforms: true` in Run workflow to execute only the lightweight
platform selector. Builds, tests and publication are all skipped in this mode.


## Company workers

Reviewed main workflows use `reddb-public-linux-x64` for Linux-hosted Zig
sidecar cross-compilation, the Design web bundle, lint/typecheck and vault
coverage. Only `reddb-io/redcode` at `refs/heads/main` selects that runner.
After the release group admits `redcode.yml@refs/heads/main`, set
`RELEASE_WORKERS=qualify` to check `redcode-release-linux-x64` with
`workers_only=true,publish=false`. Set `RELEASE_WORKERS=live` to use that
queue for published builds. Ordinary builds and nightly checks keep their
existing routing. Unset the variable to return releases to the public pool.
For a manual `redcode.yml` release, select `linux_runner: ubuntu-latest` when
the company runner is unavailable or its queue is blocking publication. This
uses GitHub-hosted Linux for that run's sidecar and Design jobs; the default
remains `reddb-public-linux-x64`.
The GitHub runner group separately restricts admission to these two workflow
paths on main. Forks, PR refs, tags and other branches are excluded.

Nightly browser journeys also use the public Linux pool. A manual browser
run uses GitHub-hosted Ubuntu for comparison or when the pool is busy.
Up to three public jobs share the CI nodes with the private runner group.
Each public job has 3 CPU, 12 GiB RAM and an 8 GiB workspace, with no
privileged container or Docker socket. Sidecars reuse preinstalled tools
when available.

Native desktop builds/tests, service lifecycle checks, the final
multiplatform assembler, release planning and publishers remain hosted.
The assembler alone uploaded about 3.45 GB of native packages and 3.11 GB of
release archives in a qualified run, before desktop inputs and dependencies;
it needs a separate disk qualification before moving to the 8 GiB workspace.
Platform switches, native target coverage and publication gates are preserved.

Dispatch `redcode.yml` with `workers_only=true,publish=false` to qualify the
sidecars and Design bundle without allocating desktop jobs, assembling archives
or publishing. This has its own concurrency group and does not cancel or join
an active release. Dispatch `quality.yml` with `suite=workers` to run the
lint/typecheck and vault coverage jobs. Normal release dispatches leave
`workers_only=false` and continue to require their existing verification gates.
