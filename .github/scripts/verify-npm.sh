#!/usr/bin/env bash
set -euo pipefail
[[ "$REDCODE_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
# The install below also resolves the native package, which can reach the registry after the main one.
packages=("@reddb-io/redcode")
if [[ "$ENABLE_LINUX_X64" == true ]]; then packages+=("@reddb-io/redcode-linux-x64-baseline"); fi
published() {
  local tarball
  tarball=$(npm view "$1@$REDCODE_VERSION" dist.tarball --prefer-online --fetch-retries=0 --fetch-timeout=15000 2>/dev/null) &&
    [ -n "$tarball" ] && curl --fail --silent --show-error --head --location --max-time 30 "$tarball" >/dev/null
}
for attempt in {1..30}; do
  missing=()
  for package in "${packages[@]}"; do
    published "$package" || missing+=("$package")
  done
  if (( ${#missing[@]} == 0 )); then break; fi
  echo "Waiting for npm metadata and tarballs for $REDCODE_VERSION: ${missing[*]}"
  if (( attempt == 30 )); then exit 1; fi
  sleep 30
done
if [[ "$ENABLE_LINUX_X64" == true ]]; then
  npm install --prefer-online --prefix "$root/install" --ignore-scripts --no-audit --no-fund "@reddb-io/redcode@$REDCODE_VERSION"
  test "$("$root/install/node_modules/.bin/redcode" --version)" = "redcode v$REDCODE_VERSION"
  test -x "$root/install/node_modules/@reddb-io/redcode-linux-x64-baseline/bin/redcode-rpc-sidecar"
  test "$(find "$root/install/node_modules/@reddb-io" -mindepth 1 -maxdepth 1 -type d -name 'redcode-linux-*' | wc -l)" -eq 1
  test "$("$root/install/node_modules/.bin/redcode" __design-app --version)" = "$REDCODE_VERSION"
  # The desktop app ships only in the release archives; npm points to them.
  if REDCODE_TEST_HOME="$root/home" "$root/install/node_modules/.bin/redcode" desktop --path > "$root/desktop.txt" 2>&1; then
    echo 'redcode desktop must fail in an npm install' >&2
    exit 1
  fi
  grep -F 'not included in the npm package' "$root/desktop.txt"
  test "$(npm view "@reddb-io/redcode@$REDCODE_VERSION" version --prefer-online)" = "$REDCODE_VERSION"
fi
