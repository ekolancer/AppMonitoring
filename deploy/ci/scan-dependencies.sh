#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 2 || $# -gt 3 ]]; then
    echo "Usage: $0 rust|npm|image OUTPUT_DIRECTORY [LOCAL_IMAGE]" >&2
    exit 2
fi

component=$1
output=$2
working=$(mktemp -d)
trap 'rm -rf -- "$working"' EXIT
cache=${APPMON_TRIVY_CACHE_DIR:-"$working/cache"}
mkdir -p "$cache" "$output" "$working/input"
cache=$(cd "$cache" && pwd -P)

scanner='ghcr.io/aquasecurity/trivy:0.77.0@sha256:6c905f47039ccead7e05e9c452b9a880e02d5a410d7eb6b70fa71fd9f7f54a36'
case "$component" in
    rust)
        [[ $# == 2 ]]
        mkdir -p "$working/input/backend/migration-bundle" "$working/input/agent"
        cp Cargo.toml Cargo.lock "$working/input/"
        cp backend/migration-bundle/Cargo.toml "$working/input/backend/migration-bundle/"
        cp backend/Cargo.toml "$working/input/backend/"
        cp agent/Cargo.toml "$working/input/agent/"
        scan=(filesystem --include-dev-deps /input)
        ;;
    npm)
        [[ $# == 2 ]]
        cp frontend/package.json frontend/package-lock.json "$working/input/"
        scan=(filesystem --include-dev-deps /input)
        ;;
    image)
        [[ $# == 3 ]]
        docker save --output "$working/input/image.tar" "$3"
        scan=(image --input /input/image.tar)
        ;;
    *)
        echo "Unknown dependency scan component" >&2
        exit 2
        ;;
esac

# Findings are triaged from artifacts. Tool failures still fail the CI step.
scan_options=(--cache-dir /cache --scanners vuln --list-all-pkgs --format json --exit-code 0 --no-progress)
# Match the owner of the runner's private input and cache directories.
docker run --rm --user "$(id -u):$(id -g)" --env HOME=/tmp \
    --cap-drop ALL --security-opt no-new-privileges \
    --mount "type=bind,src=$working/input,dst=/input,readonly" \
    --mount "type=bind,src=$cache,dst=/cache" \
    "$scanner" "${scan[0]}" "${scan_options[@]}" "${scan[@]:1}" > "$working/report.json"

python3 deploy/ci/dependency-summary.py "$component" "$working/report.json" > "$working/summary.md"
mv "$working/report.json" "$output/$component.json"
mv "$working/summary.md" "$output/$component.md"
if [[ -n ${GITHUB_STEP_SUMMARY:-} ]]; then
    cat "$output/$component.md" >> "$GITHUB_STEP_SUMMARY"
fi
