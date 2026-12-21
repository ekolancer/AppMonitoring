#!/usr/bin/env bash
set -euo pipefail

component=$1
image=$2
case "$component" in
    backend)
        command='test -x /usr/local/bin/app-mon-backend && age --version && pg_restore --version && yara --version'
        ;;
    frontend)
        command='nginx -v && test -s /usr/share/nginx/html/index.html'
        ;;
    database)
        command='postgres --version && test -x /usr/local/bin/timescaledb-tune'
        ;;
    agent)
        command='/usr/local/bin/appmon-agent --version'
        ;;
    *)
        echo "Unknown runtime image" >&2
        exit 2
        ;;
esac
docker run --rm --platform linux/amd64 --network none --entrypoint sh "$image" -ec "$command"
