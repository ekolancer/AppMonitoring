#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

case "$1" in
  compare) mode=ro; update=none ;;
  update)  mode=rw; update=all ;;
  *) echo 'Expected compare or update' >&2; exit 2 ;;
esac
shift

# Both Apple Silicon and GitHub-hosted Ubuntu runners use the same Chromium build.
image=$(docker build --platform linux/amd64 --quiet -f visual/Dockerfile .)
mkdir -p visual/baseline test-results playwright-report
exec docker run --rm --init --platform linux/amd64 --network none --shm-size=1g \
  -v "$PWD/visual/baseline:/app/visual/baseline:$mode" \
  -v "$PWD/test-results:/app/test-results" \
  -v "$PWD/playwright-report:/app/playwright-report" \
  "$image" "$@" --update-snapshots="$update"
