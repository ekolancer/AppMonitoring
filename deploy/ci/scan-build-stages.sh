#!/usr/bin/env bash
# Local SEC-11 audit. No push and no changes to deployment tags.
set -euo pipefail

if [[ $# != 1 ]]; then
    echo "Usage: $0 REPORT_DIRECTORY" >&2
    exit 2
fi
mkdir -p "$1"
output=$(cd "$1" && pwd -P)
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export APPMON_TRIVY_CACHE_DIR=${APPMON_TRIVY_CACHE_DIR:-"$work/cache"}

scan_stage() {
    local name=$1 dockerfile=$2 target=$3 context=$4
    docker build --platform linux/amd64 --target "$target" --file "$dockerfile" \
        --iidfile "$work/$name.id" "$context"
    bash deploy/ci/scan-dependencies.sh image "$output/$name" "$(cat "$work/$name.id")"
    head -n 3 "$output/$name/image.md"
}

scan_stage backend-build Dockerfile build .
scan_stage agent-build agent/Dockerfile build .
scan_stage unpack Dockerfile unpack .
scan_stage pgtools Dockerfile pgtools .
scan_stage runtime_tools Dockerfile runtime_tools .
scan_stage extension deploy/production/Dockerfile.db extension .
scan_stage tools deploy/production/Dockerfile.db tools .
scan_stage frontend-build frontend/netwatch-ui/Dockerfile build frontend/netwatch-ui
echo 'Also check the Debian package versions in /usr/share/appmon/packages against the vendor tracker.'
