# Redcode CI/CD

Quick checks validate whitespace, workflow policy and manifests on pushes to
main and develop, pull requests and merge groups. Quality runs independently
at 04:37 UTC each day (01:37 São Paulo) and on demand. It covers types, lint,
browser journeys, vault coverage, product contracts and compiled service checks
on the enabled platforms. See the [workflow guide](../.github/workflows/README.md)
for worker routing, platform switches and focused test commands.

## SemVer releases with Changesets

1. Include a `.changeset/*.md` entry for `@reddb-io/redcode` in each user-visible
   change, selecting `patch`, `minor` or `major`.
2. Dispatch `redcode.yml` on `main` with `publish=true`.
3. Changesets consumes the entries, updates the product manifest and changelog,
   and commits the version directly to `main`. No release branch or Version PR.
4. Build sidecars, native path search, Design, Electron and the Windows Rust
   desktop in parallel from the selected commit. Assemble the enabled packages,
   check the archives and validate npm packaging.
5. Select `run_smoke=true` to require an additional smoke test of the Linux x64
   archive before publication when that target is enabled.
6. Publish GitHub archives and npm packages independently. GitHub verifies
   assets and checksums before making the release public. npm publishes the
   platform packages before the main package.
7. A separate read-only job verifies public npm access and the Linux x64 install
   when enabled. The release summary reports both publishers and verification.
   Retry a failed verification alone with `npm-release-recovery.yml` in `verify` mode.

```sh
# Validate and build the candidate without publishing or changing main:
gh workflow run redcode.yml --repo reddb-io/redcode --ref main -f publish=false

# Version, validate, build and publish:
gh workflow run redcode.yml --repo reddb-io/redcode --ref main -f publish=true
```

The optional `version` input asserts the Changesets result; it never overrides
SemVer. With no pending changesets, publication can retry the current version.
Existing tags must point to the selected commit. Failed validation prevents npm
and GitHub publication; a version commit already pushed remains on main.

Manual dry runs compute the planned version without committing it. Candidate
builds receive that version through the build environment. Push/PR validation
uses the current manifest version and never consumes changesets.

Publishing runs are serialized. Dry runs, previews and worker qualification use separate groups. Superseded push/PR
checks can be cancelled. Every release job checks out the version job's exact
SHA, including when `GITHUB_TOKEN` prevents a second push-triggered run.

## Credentials and release artifacts

- `NPM_PUBLISH_MODE`: repository/environment variable, `token` (default) or `oidc`.
- `NPM_TOKEN`: publication credential for `token` mode. Its identity is checked
  before native artifacts are downloaded. npm may prefer a configured trusted
  publisher; this mode permits the existing token fallback.
- `RELEASE_PAT`: optional existing GitHub write identity, with `github.token`
  fallback. No duplicate or upstream credentials are needed.
- `red-release`: existing publication environment.
- Only version preparation and GitHub publication have contents write permission;
  npm publication has `id-token: write` for trusted publishing and provenance.

The npm job pins npm 11.20.0. In `oidc` mode it supplies no `NODE_AUTH_TOKEN`, so a
misconfigured trusted publisher cannot silently fall back to a long-lived token.
Public registry/install checks also run without the publication token. Registry
lookups use `--prefer-online`; only `E404` or `ETARGET` means a version is absent.
Authentication, rate-limit and network errors stop publication with their cause.

Before setting `NPM_PUBLISH_MODE=oidc`, configure a trusted publisher for the main
package and all 12 platform packages on npm (`@reddb-io/redcode-<target>`), with organization `reddb-io`, repository
`redcode`, workflow filename `redcode.yml` and environment `red-release`. Enable
the allowed action for direct `npm publish`; a publisher limited to staging still
requires manual approval. See https://docs.npmjs.com/trusted-publishers.

Updating a token does not release an already staged version. Approve that version
with maintainer 2FA in npm's Staged Packages tab, then rerun the failed npm job.
The publication script skips versions that are already live and identifies a
staged `E409` separately from ordinary registry propagation delays.

The native packages retain all supported targets and RPC sidecars. Design runs
in a separate process using `redcode __design-app`, sharing the CLI executable
and runtime. There is no separate native Design package in new releases. Source
checkouts and `REDCODE_DESIGN_BIN` overrides still support the standalone app.
The release carries the optional whiteboard bundle Design downloads.
Linux and macOS archives are `tar.gz`; Windows
archives are `zip`. Separate `design-vX.Y.Z` releases are no longer published.

The desktop app ships only in the release archives, and so with mise: every
full archive except Linux musl carries the unpacked app under `desktop/` beside
`redcode`, taken by `bun run archive` from `REDCODE_DESKTOP_DIST`. npm carries
the CLI with embedded Design only. At about 0.2 GB per platform the registry
rejects a desktop package (`E413 Payload Too Large`), so there is none, and
`redcode desktop` in an npm install points to mise or the release archives.

`redcode-server-<target>` archives contain Redcode and its RPC sidecar without
Electron. They retain the CLI's terminal, web and Design capabilities and can run
`redcode serve` and worker commands. The full archive names stay unchanged for
existing installers. Both profiles and the whiteboard archive are checksummed.
Release checks exercise the embedded Design child's database, health endpoint
and authenticated assets as well as the installed CLI.

The npm meta package selects the x64 baseline variant instead of installing both
baseline and optimized binaries. Linux native manifests declare `libc` (`glibc`
or `musl`), and the npm smoke requires exactly one installed Linux native package.
All 12 targets still publish for explicit installation and release archives.

The native package artifact uses fast compression and omits temporary npm
tarballs. The publisher packs each directory again. Already compressed release
archives are uploaded without additional compression.

Failed compiled-service lifecycle checks print the original error before the
diagnostic output and upload `service-smoke-linux` or `service-smoke-windows`.
These artifacts contain the failure and each contender's stderr plus the service
log when available; no service registration or credential files are uploaded.

## Optional inherited tests

For an upstream migration investigation, the quality workflow can run the full
inherited workspace unit suite instead of the focused product contracts:

```sh
gh workflow run quality.yml --repo reddb-io/redcode --ref main -f suite=unit -f upstream_full=true
```

This does not enable separate browser, Nix, marketplace or upstream deployment
pipelines. Full lint and type checks still cover workspace integration. See
`migration-parity.md` for remaining feature parity work; CI success alone does not
prove visual parity. Compare completed run durations before claiming a specific
build-time reduction.

## Stop-loss calibration

Use `redcode debug guards --days 7` against the running service to inspect signals,
S1 dismissals, hints followed by progress and stopped turns. `--json` includes
the recorded intervention details. Compare the same usage period after an update;
old trips alone cannot validate a new calibration. These are intervention counts,
not a measured false-positive rate or proof that a hint caused progress.

The spend clock excludes the union of recorded tool-execution intervals after
the last progress. Older history without execution timestamps uses wall time.
The external-job wait budget always uses wall time, including tools, so repeated
status checks still expire even when each command takes a long time.
