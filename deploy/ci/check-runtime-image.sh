#!/usr/bin/env bash
set -euo pipefail

component=$1
image=$2
case "$component" in
    backend)
        command='
            test -x /usr/local/bin/app-mon-backend
            age --version
            pg_dump --version | grep "PostgreSQL) 16[.]"
            pg_restore --version | grep "PostgreSQL) 16[.]"
            yara --version
        '
        ;;
    frontend)
        command='nginx -v && test -s /usr/share/nginx/html/index.html'
        ;;
    database)
        command='
            postgres --version | grep "PostgreSQL) 16[.]"
            timescaledb-tune --version
            test -s /usr/local/lib/postgresql/timescaledb-2.17.2.so
            test -s /usr/local/lib/postgresql/timescaledb-tsl-2.17.2.so
            command -v su-exec
        '
        ;;
    agent)
        exec docker run --rm -i --platform linux/amd64 --network none --entrypoint sh "$image" -ec '
            test "$(id -u)" = 65532
            appmon-agent --version
            cat > /tmp/smoke.yar
            appmon-agent compile-rules --rules /tmp/smoke.yar
        ' < "$(dirname "$0")/../../agent/rules/default.yar"
        ;;
    *)
        echo "Unknown runtime image" >&2
        exit 2
        ;;
esac
docker run --rm --platform linux/amd64 --network none --entrypoint sh "$image" -ec "$command"
